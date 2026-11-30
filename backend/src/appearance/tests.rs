use super::*;
use crate::{router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::Request};
use serde_json::{Value, json};
use tower::ServiceExt;

#[tokio::test]
async fn appearance_is_shared_across_own_sessions_and_isolated_from_other_players() {
    let (_temp, app, friend) = fixture().await;
    let second = auth::random();
    let owner = auth::random();
    let second_hash = auth::digest(&second);
    let owner_hash = auth::digest(&owner);
    app.db(move |db| {
        for (hash, player) in [(second_hash, 2), (owner_hash, 1)] {
            db.execute("INSERT INTO web_sessions VALUES(?1,?2,'fixture-csrf',unixepoch()+600)", params![hash, player])?;
        }
        Ok(())
    }).await.unwrap();

    let api = router(app.clone());
    let send = |method: &str, session: Option<&str>, csrf: &str, value: Value| {
        let mut req = Request::builder().method(method).uri("/api/preferences/appearance")
            .header("x-csrf-token", csrf)
            .header("origin", "http://localhost:8000")
            .header("content-type", "application/json");
        if let Some(session) = session {
            req = req.header("cookie", format!("sroster_session={session}"));
        }
        let body = if value.is_null() { Body::empty() } else { Body::from(value.to_string()) };
        let api = api.clone();
        async move {
            let reply = api.oneshot(req.body(body).unwrap()).await.unwrap();
            let status = reply.status();
            let body = to_bytes(reply.into_body(), 4096).await.unwrap();
            (status, serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null))
        }
    };
    let get = |session: Option<&str>| send("GET", session, "", Value::Null);
    let style = |session: &str, csrf: &str, revision: i64, page: &str| send(
        "PUT", Some(session), csrf, json!({"revision":revision,"character_page":page}),
    );
    let full = json!({"revision":0,"character_page":"full"});
    let simple = json!({"revision":1,"character_page":"simple"});
    assert_eq!(get(None).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(get(Some(&friend)).await.1, full);
    assert_eq!(style(&friend, "wrong", 0, "simple").await.0, StatusCode::FORBIDDEN);
    assert_eq!(style(&friend, "fixture-csrf", 0, "unsupported").await.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(style(&friend, "fixture-csrf", 0, "simple").await.1, simple);
    assert_eq!(get(Some(&second)).await.1, simple);
    assert_eq!(get(Some(&owner)).await.1, full);
    assert_eq!(style(&second, "fixture-csrf", 0, "full").await.0, StatusCode::CONFLICT);
    app.db(|db| {
        db.execute("INSERT INTO dashboard_pins(player,encoded) VALUES(2,'fixture')", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(get(Some(&second)).await.1, simple);
    assert_eq!(style(&second, "fixture-csrf", 1, "full").await.0, StatusCode::LOCKED);
}
