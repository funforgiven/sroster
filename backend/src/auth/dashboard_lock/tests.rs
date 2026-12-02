use crate::{auth, router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

#[tokio::test]
async fn locked_sessions_keep_reads_and_require_the_pin_for_writes() {
    let (_tmp, app, first) = fixture().await;
    let independent = auth::random();
    let fresh = auth::random();
    let add_session = async |session: &str| {
        let hash = auth::digest(session);
        app.db(move |db| {
            db.execute(
                "INSERT INTO web_sessions VALUES(?1,2,'fixture-csrf',unixepoch()+600)",
                [hash],
            )?;
            Ok(())
        })
        .await
        .unwrap();
    };
    add_session(&independent).await;
    let api = router(app.clone());
    let post = async |session: &str, path: &str, csrf: &str, payload: Value| {
        let req = Request::post(path)
            .header("cookie", format!("sroster_session={session}"))
            .header("content-type", "application/json")
            .header("x-csrf-token", csrf)
            .body(Body::from(payload.to_string()))
            .unwrap();
        api.clone().oneshot(req).await.unwrap().status()
    };
    let get = async |session: &str, path: &str| {
        let req = Request::get(path)
            .header("cookie", format!("sroster_session={session}"))
            .body(Body::empty())
            .unwrap();
        let res = api.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(res.into_body(), 32000).await.unwrap()).unwrap()
    };
    let csrf = "fixture-csrf";
    let pin = format!("{:08}", rand::random::<u32>() % 100_000_000);
    let setup = "/api/session/lock/setup";
    let unlock = "/api/session/unlock";
    let normal_write = "/api/alerts/test";
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE grantee_id=2", [])?;
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.bot_controls',json('true')) WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(post(&first, "/api/characters/1/commands", csrf,
        json!({"action":"stop_bot","request_id":Uuid::new_v4()})).await, 202);
    assert_eq!(
        post(&first, setup, "invalid", json!({"pin":pin})).await,
        403
    );
    assert_eq!(post(&first, setup, csrf, json!({"pin":"abc"})).await, 400);
    assert_eq!(post(&first, setup, csrf, json!({"pin":pin})).await, 204);
    assert_eq!(get(&first, "/api/session").await["user"]["locked"], true);
    assert_eq!(get(&independent, "/api/characters/1/commands").await["commands"][0]["status"], "cancelled");
    assert_eq!(
        get(&first, "/api/party").await["members"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(post(&first, normal_write, csrf, json!({})).await, 423);
    for (path, payload) in [
        (
            "/api/characters/1/commands",
            json!({"action":"stop_bot","request_id":uuid::Uuid::new_v4()}),
        ),
        (
            "/api/characters/1/commands",
            json!({"action":"set_training_radius","request_id":uuid::Uuid::new_v4(),"parameters":{}}),
        ),
        ("/api/installations", json!({"name":"Fixture PC"})),
    ] {
        assert_eq!(post(&first, path, csrf, payload).await, 423);
    }
    assert_eq!(post(&independent, normal_write, csrf, json!({})).await, 201);
    add_session(&fresh).await;
    assert_eq!(get(&fresh, "/api/session").await["user"]["locked"], true);
    for _ in 0..5 {
        assert_eq!(post(&first, unlock, csrf, json!({"pin":"0000"})).await, 403);
    }
    assert_eq!(post(&fresh, unlock, csrf, json!({"pin":pin})).await, 429);
    app.db(|db| {
        db.execute("UPDATE dashboard_pins SET next_try=unixepoch()-1", [])?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(post(&first, unlock, csrf, json!({"pin":pin})).await, 204);
    assert_eq!(post(&first, normal_write, csrf, json!({})).await, 201);
    assert_eq!(
        post(&first, "/api/session/lock", csrf, json!({})).await,
        204
    );
    assert_eq!(post(&first, normal_write, csrf, json!({})).await, 423);
    assert_eq!(post(&first, "/auth/logout", csrf, json!({})).await, 204);
    assert_eq!(
        post(
            &independent,
            "/api/session/lock/remove",
            csrf,
            json!({"pin":pin})
        )
        .await,
        204
    );
    assert!(get(&fresh, "/api/session").await["user"].is_null());
    assert_eq!(
        get(&independent, "/api/session").await["user"]["pin_configured"],
        false
    );
}

#[tokio::test]
async fn browser_withdrawal_cancels_pending_gameplay_without_interrupting_an_authorized_action() {
    let (_tmp, app, initiating) = fixture().await;
    let independent = auth::random();
    let independent_digest = auth::digest(&independent);
    let initiating_digest = auth::digest(&initiating);
    let expired_digest = initiating_digest.clone();
    let token = format!("sroster_{}", auth::random());
    let credential = auth::digest(&token);
    let login = "a".repeat(32);
    let accepted_login = login.clone();
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,2,'fixture-csrf',unixepoch()+600)", [&independent_digest])?;
        db.execute("INSERT INTO dashboard_pins(player,encoded) VALUES(2,'fixture')", [])?;
        for digest in [&initiating_digest, &independent_digest] {
            db.execute("INSERT INTO dashboard_unlocks(session) VALUES(?1)", [digest])?;
        }
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE grantee_id=2", [])?;
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [credential])?;
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.bot_controls',json('true')) WHERE id=1", [])?;
        crate::social::bind_report(db, 1, 1, None, None, Some(&accepted_login))?;
        Ok(())
    }).await.unwrap();

    let api = router(app.clone());
    let browser = async |session: &str, method: &str, path: &str, body: Value| {
        let request = Request::builder().method(method).uri(path)
            .header("cookie", format!("sroster_session={session}"))
            .header("content-type", "application/json").header("x-csrf-token", "fixture-csrf")
            .body(Body::from(body.to_string())).unwrap();
        api.clone().oneshot(request).await.unwrap()
    };
    let publisher = async |path: &str, body: Value| {
        let request = Request::post(path).header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json").body(Body::from(body.to_string())).unwrap();
        api.clone().oneshot(request).await.unwrap()
    };
    async fn read(response: axum::response::Response) -> Value {
        assert!(response.status().is_success());
        serde_json::from_slice(&to_bytes(response.into_body(), 32000).await.unwrap()).unwrap()
    }
    let path = "/api/characters/1/commands";
    let dispatch = json!({"server":"Legion","name":"Blade","game_session":login});
    let mut claim = dispatch.clone();
    claim["authorize_dispatch"] = json!(true);
    let next = "/v1/commands/next";
    let stop = |request_id: Uuid| json!({"action":"stop_bot","request_id":request_id});
    let receipt = |id: &str| format!("{path}?id={id}");
    let authorize = |id: &str| format!("/v1/commands/{id}/authorize");

    let request = Uuid::new_v4();
    let first = read(browser(&initiating, "POST", path, stop(request)).await).await;
    let first_id = first["id"].as_str().unwrap();
    assert_eq!(read(publisher(next, claim.clone()).await).await["command"]["id"], first_id);
    let batch = read(browser(&initiating, "POST", "/api/commands/batch", json!({
        "action":"stop_bot","targets":[{"character":1,"request_id":Uuid::new_v4()}],
    })).await).await;
    let batch_id = batch["commands"][0]["id"].as_str().unwrap();
    let other = read(browser(&independent, "POST", path, stop(Uuid::new_v4())).await).await;
    let other_id = other["id"].as_str().unwrap();

    assert_eq!(browser(&initiating, "POST", "/api/session/lock", Value::Null).await.status(), 204);
    assert_eq!(publisher(&authorize(first_id), dispatch.clone()).await.status(), 404);
    for id in [first_id, batch_id] {
        let status = read(browser(&independent, "GET", &receipt(id), Value::Null).await).await;
        assert_eq!(status["commands"][0]["status"], "cancelled");
    }
    // A retry from a different, still-unlocked browser cannot replace the origin.
    assert_eq!(read(browser(&independent, "POST", path, stop(request)).await).await, first);
    assert_eq!(read(publisher(next, claim.clone()).await).await["command"]["id"], other_id);
    assert_eq!(publisher(&authorize(other_id), dispatch.clone()).await.status(), 204);

    let before_logout = read(browser(&independent, "POST", path, stop(Uuid::new_v4())).await).await;
    let before_logout_id = before_logout["id"].as_str().unwrap();
    assert_eq!(browser(&independent, "POST", "/auth/logout", Value::Null).await.status(), 204);
    assert_eq!(read(browser(&initiating, "GET", &receipt(before_logout_id), Value::Null).await).await["commands"][0]["status"], "cancelled");
    let ack = format!("/v1/commands/{other_id}/ack");
    let result = json!({"server":"Legion","name":"Blade","success":true});
    assert_eq!(publisher(&ack, result).await.status(), 204);
    assert_eq!(read(browser(&initiating, "GET", &receipt(other_id), Value::Null).await).await["commands"][0]["status"], "done");

    // Restore the first browser's unlock, queue new work, then simulate natural expiry.
    let digest = expired_digest.clone();
    app.db(move |db| {
        db.execute("INSERT INTO dashboard_unlocks(session) VALUES(?1)", [digest])?;
        Ok(())
    }).await.unwrap();
    let expired = read(browser(&initiating, "POST", path, stop(Uuid::new_v4())).await).await;
    let expired_id = expired["id"].as_str().unwrap().to_owned();
    app.db(move |db| {
        db.execute("UPDATE web_sessions SET expires=unixepoch() WHERE digest=?1", [expired_digest])?;
        Ok(())
    }).await.unwrap();
    assert!(read(publisher(next, claim.clone()).await).await["command"].is_null());
    let due = app.db(move |db| {
        let state: String = db.query_row("SELECT status FROM gameplay_commands WHERE id=?1", [expired_id], |row| row.get(0))?;
        assert_eq!(state, "cancelled");
        let schedule = Uuid::new_v4().to_string();
        let now = chrono::Utc::now().timestamp();
        db.execute("INSERT INTO schedules(id,actor,character,action,minute,weekdays,timezone,enabled,revision,next_at)
            VALUES(?1,2,1,'stop_bot',60,127,'UTC',1,1,?2)", rusqlite::params![schedule, now])?;
        crate::schedules::tick(db, now)?;
        Ok(db.query_row("SELECT command FROM schedule_commands WHERE schedule=?1", [schedule], |row| row.get::<_, String>(0))?)
    }).await.unwrap();
    assert_eq!(read(publisher(next, claim).await).await["command"]["id"], due);
    assert_eq!(publisher(&authorize(&due), dispatch).await.status(), 204);
}
