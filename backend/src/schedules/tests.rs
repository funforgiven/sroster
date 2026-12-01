use super::{next_time, tick};
use crate::{auth, router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use chrono::DateTime;
use rusqlite::params;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

fn secs(iso: &str) -> i64 {
    DateTime::parse_from_rfc3339(iso).unwrap().timestamp()
}

#[test]
fn recurrence_handles_weekends_and_clock_changes() {
    let zone = "America/New_York".parse().unwrap();
    let sunday = 1 << 6;
    assert_eq!(
        next_time(secs("2026-03-07T13:00:00Z"), 150, sunday, zone).unwrap(),
        secs("2026-03-15T06:30:00Z")
    ); // 02:30 is missing on March 8.
    let first = secs("2026-11-01T05:30:00Z");
    assert_eq!(next_time(first - 1, 90, sunday, zone).unwrap(), first);
    assert_eq!(
        next_time(first, 90, sunday, zone).unwrap(),
        secs("2026-11-08T06:30:00Z")
    );
    assert_eq!(
        next_time(
            secs("2026-11-27T10:00:00Z"),
            9 * 60,
            31,
            "Europe/Istanbul".parse().unwrap()
        )
        .unwrap(),
        secs("2026-11-30T06:00:00Z")
    );
}

#[tokio::test]
async fn selected_schedule_requires_run_bot_through_claim_and_receipt_reads() {
    let (_temp, app, friend) = fixture().await;
    let api = router(app.clone());
    let schedule = Uuid::new_v4();
    let owner = auth::random();
    let publisher = format!("sroster_{}", auth::random());
    let session_hash = auth::digest(&owner);
    let publisher_hash = auth::digest(&publisher);
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [session_hash])?;
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [publisher_hash])?;
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.bot_controls',json('true'))", [])?;
        db.execute(r#"UPDATE sroster_friendgrant SET permissions='["training_area"]'"#, [])?;
        Ok(())
    }).await.unwrap();
    let path = format!("/api/schedules/{schedule}");
    let request = async |method: &str, path: &str, session: &str, body: Value| {
        let response = api.clone().oneshot(Request::builder().method(method).uri(path)
            .header("cookie", format!("sroster_session={session}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 8192).await.unwrap();
        (status, serde_json::from_slice::<Value>(&bytes).unwrap_or_default())
    };
    let draft = json!({"revision":0,"scope":"character","character":1,"action":"stop_bot",
        "days":[1,2,3,4,5,6,7],"time":"08:00","timezone":"UTC","enabled":true});
    let list = "/api/schedules";
    let receipts = format!("{path}/receipts");
    assert_eq!(request("GET", list, &friend, Value::Null).await.1["characters"], json!([]));
    assert_eq!(request("PUT", &path, &friend, draft.clone()).await.0, 404);
    app.db(|db| {
        db.execute(r#"UPDATE sroster_friendgrant SET permissions='["run_bot","training_area"]'"#, [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(request("GET", list, &friend, Value::Null).await.1["characters"][0]["id"], 1);
    assert_eq!(request("PUT", &path, &friend, draft).await.0, 200);
    let now = chrono::Utc::now().timestamp();
    app.db(move |db| {
        db.execute("UPDATE schedules SET next_at=?1", [now])?;
        tick(db, now)?;
        tick(db, now)
    }).await.unwrap();
    let result = request("GET", &receipts, &friend, Value::Null).await.1;
    assert_eq!(result["commands"].as_array().unwrap().len(), 1);
    assert_eq!(result["commands"][0]["status"], "queued");
    assert_eq!(request("GET", &receipts, &owner, Value::Null).await.0, 404);
    app.db(move |db| {
        db.execute(r#"UPDATE sroster_friendgrant SET permissions='["training_area"]'"#, [])?;
        db.execute("UPDATE schedules SET next_at=?1", [now + 1])?;
        Ok(())
    }).await.unwrap();
    let gone = request("GET", list, &friend, Value::Null).await.1;
    assert_eq!(gone["characters"], json!([]));
    assert_eq!(gone["schedules"][0]["available"], false);
    assert!(gone["schedules"][0]["character"].is_null());
    assert_eq!(request("GET", &receipts, &friend, Value::Null).await.1["commands"], json!([]));
    let reply = api.clone().oneshot(Request::post("/v1/commands/next")
        .header("authorization", format!("Bearer {publisher}"))
        .header("content-type", "application/json")
        .body(Body::from(json!({"server":"Legion","name":"Blade"}).to_string())).unwrap()).await.unwrap();
    assert_eq!(reply.status(), 200);
    let body: Value = serde_json::from_slice(&to_bytes(reply.into_body(), 8192).await.unwrap()).unwrap();
    assert_eq!(body["command"], Value::Null);
    app.db(move |db| {
        tick(db, now + 1)?;
        assert_eq!(db.query_row("SELECT status FROM gameplay_commands", [], |row| row.get::<_, String>(0))?, "cancelled");
        assert_eq!(db.query_row("SELECT last_count FROM schedules", [], |row| row.get::<_, i64>(0))?, 0);
        db.execute(r#"UPDATE sroster_friendgrant SET permissions='["run_bot"]'"#, [])?;
        db.execute("UPDATE schedules SET next_at=?1", [now + 2])?;
        tick(db, now + 2)?;
        db.execute("UPDATE sroster_friendgrant SET permissions='[]'", [])?;
        Ok(())
    }).await.unwrap();
    let pause = json!({"revision":1,"enabled":false});
    assert_eq!(request("PATCH", &path, &owner, pause.clone()).await.0, 404);
    assert_eq!(request("PATCH", &path, &friend, pause.clone()).await, (StatusCode::OK, json!({"revision":2})));
    assert_eq!(request("PATCH", &path, &friend, pause).await.0, 409);
    let resume = json!({"revision":2,"enabled":true});
    assert_eq!(request("PATCH", &path, &friend, resume.clone()).await.0, 404);
    app.db(move |db| {
        assert_eq!(db.query_row("SELECT count(*) FROM gameplay_commands WHERE status='cancelled'", [], |r| r.get::<_, i64>(0))?, 2);
        db.execute(r#"UPDATE sroster_friendgrant SET permissions='["run_bot"]'"#, [])?;
        db.execute("UPDATE schedules SET next_at=?1", [now + 3])?;
        tick(db, now + 3)?;
        assert_eq!(db.query_row("SELECT count(*) FROM gameplay_commands", [], |r| r.get::<_, i64>(0))?, 2);
        Ok(())
    }).await.unwrap();
    assert_eq!(request("PATCH", &path, &friend, resume).await, (StatusCode::OK, json!({"revision":3})));
}

#[tokio::test]
async fn schedule_api_and_clock_check_scope_once_per_occurrence() {
    let (_temp, app, friend) = fixture().await;
    let id = Uuid::new_v4();
    let api = router(app.clone());
    let owner = auth::random();
    let hash = auth::digest(&owner);
    let now = chrono::Utc::now().timestamp();
    app.db(move |db| {
        db.execute(
            "INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)",
            [hash],
        )?;
        db.execute(
            "UPDATE sroster_character SET latest=json_set(latest,'$.bot_controls',1)",
            [],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    let save = |session: &str, body: Value| {
        Request::put(format!("/api/schedules/{id}"))
            .header("cookie", format!("sroster_session={session}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    };
    let mut body = json!({"revision":0,"scope":"character","character":1,"action":"stop_bot","days":[1,2,3,4,5],"time":"08:00","timezone":"Europe/Istanbul","enabled":true});
    assert_eq!(
        api.clone()
            .oneshot(save(&friend, body.clone()))
            .await
            .unwrap()
            .status(),
        404
    );
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play'", [])?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(
        api.clone()
            .oneshot(save(&friend, body.clone()))
            .await
            .unwrap()
            .status(),
        200
    );
    assert_eq!(
        api.clone()
            .oneshot(save(&friend, body.clone()))
            .await
            .unwrap()
            .status(),
        409
    );
    assert_eq!(
        api.clone()
            .oneshot(save(&owner, body.clone()))
            .await
            .unwrap()
            .status(),
        404
    );
    let key = id.to_string();
    let key2 = key.clone();
    app.db(move |db| {
        db.execute(
            "UPDATE schedules SET next_at=?1 WHERE id=?2",
            params![now, key],
        )?;
        tick(db, now)?;
        tick(db, now)?;
        let count: i64 = db.query_row(
            "SELECT count(*) FROM gameplay_commands WHERE status='queued'",
            [],
            |r| r.get(0),
        )?;
        assert_eq!(count, 1);
        Ok(())
    })
    .await
    .unwrap();
    body["revision"] = json!(1);
    body["enabled"] = json!(false);
    assert_eq!(
        api.clone()
            .oneshot(save(&friend, body.clone()))
            .await
            .unwrap()
            .status(),
        200
    );
    body["revision"] = json!(2);
    body["enabled"] = json!(true);
    assert_eq!(
        api.clone()
            .oneshot(save(&friend, body.clone()))
            .await
            .unwrap()
            .status(),
        200
    );
    app.db(move |db| {
        assert_eq!(
            db.query_row("SELECT status FROM gameplay_commands", [], |r| r
                .get::<_, String>(0))?,
            "cancelled"
        );
        // Restart after the minute expires never catches up old gameplay actions.
        db.execute("UPDATE schedules SET next_at=?1", [now - 60])?;
        tick(db, now)?;
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        db.execute("UPDATE schedules SET next_at=?1", [now + 1])?;
        tick(db, now + 1)?;
        assert_eq!(
            db.query_row(
                "SELECT last_count FROM schedules WHERE id=?1",
                [key2],
                |r| r.get::<_, i64>(0)
            )?,
            0
        );
        assert_eq!(
            db.query_row("SELECT count(*) FROM gameplay_commands", [], |r| r
                .get::<_, i64>(0))?,
            1
        );
        Ok(())
    })
    .await
    .unwrap();
    let get = Request::get("/api/schedules")
        .header("cookie", format!("sroster_session={friend}"))
        .body(Body::empty())
        .unwrap();
    let reply = api.clone().oneshot(get).await.unwrap();
    let data: Value =
        serde_json::from_slice(&to_bytes(reply.into_body(), 8192).await.unwrap()).unwrap();
    assert!(data["schedules"][0]["character"].is_null());
    assert_eq!(data["schedules"][0]["available"], false);
    body["revision"] = json!(3);
    body["character"] = Value::Null;
    assert_eq!(
        api.clone()
            .oneshot(save(&friend, body.clone()))
            .await
            .unwrap()
            .status(),
        400
    );
    body["scope"] = json!("all_owned");
    assert_eq!(
        api.clone()
            .oneshot(save(&friend, body))
            .await
            .unwrap()
            .status(),
        200
    );
    app.db(move |db| {
        db.execute("UPDATE sroster_character SET owner_id=1", [])?;
        db.execute(
            "INSERT INTO sroster_friendgrant(access,character_id,grantee_id) VALUES('play',1,2)",
            [],
        )?;
        db.execute("UPDATE schedules SET next_at=?1", [now + 2])?;
        tick(db, now + 2)?;
        assert_eq!(
            db.query_row("SELECT count(*) FROM gameplay_commands", [], |r| r
                .get::<_, i64>(0))?,
            1
        );
        Ok(())
    })
    .await
    .unwrap();
    let delete = Request::delete(format!("/api/schedules/{id}?revision=4"))
        .header("cookie", format!("sroster_session={friend}"))
        .header("x-csrf-token", "fixture-csrf")
        .body(Body::empty())
        .unwrap();
    assert_eq!(api.oneshot(delete).await.unwrap().status(), 204);
}

#[tokio::test]
async fn travel_schedules_dispatch_only_for_the_matching_action_and_current_grant() {
    let (_tmp, app, _friend) = fixture().await;
    app.db(|db|{
        let now=chrono::Utc::now().timestamp();
        db.execute_batch("UPDATE sroster_friendgrant SET access='play';
            UPDATE sroster_character SET latest=json_object('bot_controls',json('true'),'return_controls',json('true'));")?;
        for (id,action) in [("return","return_to_town"),("leave","disconnect")] {
            db.execute("INSERT INTO schedules VALUES(?1,2,1,?2,0,127,'UTC',1,1,?3,NULL,NULL)",params![id,action,now])?;
        }
        tick(db,now)?;
        assert_eq!(db.query_row("SELECT count(*) FROM gameplay_commands WHERE action='return_to_town'",[],|r|r.get::<_,i64>(0))?,1);
        assert_eq!(db.query_row("SELECT last_count FROM schedules WHERE id='leave'",[],|r|r.get::<_,i64>(0))?,0);
        db.execute_batch("UPDATE sroster_character SET latest=json_object('bot_controls',json('true'),'disconnect_controls',json('true'));")?;
        db.execute("UPDATE schedules SET next_at=?1",[now+1])?;
        tick(db,now+1)?;
        assert_eq!(db.query_row("SELECT count(*) FROM gameplay_commands WHERE action='disconnect'",[],|r|r.get::<_,i64>(0))?,1);
        db.execute("UPDATE schedules SET next_at=?1",[now+2])?;
        db.execute("DELETE FROM sroster_friendgrant",[])?;
        tick(db,now+2)?;
        assert_eq!(db.query_row("SELECT count(*) FROM gameplay_commands",[],|r|r.get::<_,i64>(0))?,2);
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn receipts_follow_the_last_run_and_current_target_access() {
    let (_temp, app, friend) = fixture().await;
    let service = router(app.clone());
    let selected = Uuid::new_v4();
    let all_owned = Uuid::new_v4();
    let owner = auth::random();
    let owner_hash = auth::digest(&owner);
    let now = chrono::Utc::now().timestamp();
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [owner_hash])?;
        db.execute_batch("UPDATE sroster_friendgrant SET access='play';
            INSERT INTO sroster_gameaccount VALUES(1,'Legion',101,1);
            UPDATE sroster_character SET account_id=1,latest=json_object('bot_controls',1);
            INSERT INTO sroster_installation VALUES(2,'Other PC','other',CURRENT_TIMESTAMP,NULL,2);")?;
        for (schedule,target) in [(selected,Some(1)),(all_owned,None)] {
            db.execute("INSERT INTO schedules(id,actor,character,action,minute,weekdays,timezone,enabled,revision,next_at)
                VALUES(?1,2,?2,'start_bot',0,127,'UTC',1,1,?3)",params![schedule.to_string(),target,now])?;
        }
        Ok(())
    }).await.unwrap();
    let read = |id: Uuid, session: &str| {
        let request = Request::get(format!("/api/schedules/{id}/receipts"))
            .header("cookie", format!("sroster_session={session}"))
            .body(Body::empty())
            .unwrap();
        service.clone().oneshot(request)
    };
    let results = |id: Uuid| {
        let reply = read(id, &friend);
        async move {
            let reply = reply.await.unwrap();
            assert_eq!(reply.status(), 200);
            serde_json::from_slice::<Value>(&to_bytes(reply.into_body(), 8192).await.unwrap())
                .unwrap()
        }
    };
    assert_eq!(results(selected).await, json!({"at":null,"commands":[]}));
    assert_eq!(read(selected, &owner).await.unwrap().status(), 404);
    app.db(move |db| {
        // Both characters joined after the all-owned schedule was created.
        for (name, enabled) in [("New arrival",true),("Disabled",false)] {
            db.execute("INSERT INTO sroster_character(server,name,reported_at,received_at,latest,xp_samples,owner_id,installation_id)
                VALUES('Legion',?1,?2,CURRENT_TIMESTAMP,json_object('bot_controls',?3),'[]',2,2)",
                params![name,now,enabled])?;
        }
        tick(db,now)?;
        Ok(())
    }).await.unwrap();
    let first = results(selected).await;
    assert_eq!(first["commands"].as_array().unwrap().len(), 1);
    assert_eq!(first["commands"][0]["name"], "Blade");
    assert_eq!(first["commands"][0]["status"], "queued");
    let owned = results(all_owned).await;
    assert_eq!(owned["commands"].as_array().unwrap().len(), 1);
    assert_eq!(owned["commands"][0]["name"], "New arrival");
    app.db(move |db| {
        db.execute(
            "UPDATE gameplay_commands SET status='done',completed=?1",
            [now],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(results(selected).await["commands"][0]["completed"], now);
    app.db(move |db| {
        db.execute("UPDATE schedules SET next_at=?1", [now + 1])?;
        tick(db, now + 1)?;
        Ok(())
    })
    .await
    .unwrap();
    let second = results(selected).await;
    assert_eq!(second["at"], now + 1);
    assert_eq!(second["commands"].as_array().unwrap().len(), 1);
    assert_ne!(second["commands"][0]["id"], first["commands"][0]["id"]);
    app.db(|db| {
        db.execute(
            "UPDATE sroster_character SET account_id=NULL WHERE id=1",
            [],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(results(selected).await["commands"], json!([]));
    app.db(|db| {
        db.execute("UPDATE sroster_character SET account_id=1 WHERE id=1", [])?;
        db.execute("UPDATE sroster_friendgrant SET access='read'", [])?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(results(selected).await["commands"], json!([]));
}
