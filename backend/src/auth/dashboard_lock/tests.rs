use crate::{auth, router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use serde_json::{Value, json};
use tower::ServiceExt;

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
    assert_eq!(
        post(&first, setup, "invalid", json!({"pin":pin})).await,
        403
    );
    assert_eq!(post(&first, setup, csrf, json!({"pin":"abc"})).await, 400);
    assert_eq!(post(&first, setup, csrf, json!({"pin":pin})).await, 204);
    assert_eq!(get(&first, "/api/session").await["user"]["locked"], true);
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
