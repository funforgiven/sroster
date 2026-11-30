use super::{next_time, tick};
use crate::{auth, router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::Request,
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
