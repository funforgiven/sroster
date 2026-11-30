use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::{auth, db::App, router, tests::fixture};

const PATH: &str = "/api/preferences/next-steps";
const DISMISS: &str = "/api/preferences/next-steps/dismiss";

async fn request(
    api: &Router,
    method: &str,
    path: &str,
    token: Option<&str>,
    csrf: &str,
    body: Value,
) -> (StatusCode, Value) {
    let mut req = Request::builder()
        .method(method)
        .uri(path)
        .header("origin", "http://localhost:8000")
        .header("content-type", "application/json")
        .header("x-csrf-token", csrf);
    if let Some(token) = token {
        req = req.header("cookie", format!("sroster_session={token}"));
    }
    let body = if body.is_null() { Body::empty() } else { Body::from(body.to_string()) };
    let reply = api.clone().oneshot(req.body(body).unwrap()).await.unwrap();
    let status = reply.status();
    let body = to_bytes(reply.into_body(), 65_536).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

#[tokio::test]
async fn next_steps_dismissal_is_private_retry_safe_and_independent_of_tours() {
    let (_temp, app, first) = fixture().await;
    let second = auth::random();
    let owner = auth::random();
    let second_hash = auth::digest(&second);
    let owner_hash = auth::digest(&owner);
    app.db(move |db| {
        for (hash, player) in [(second_hash, 2), (owner_hash, 1)] {
            db.execute(
                "INSERT INTO web_sessions VALUES(?1,?2,'fixture-csrf',unixepoch()+600)",
                rusqlite::params![hash, player],
            )?;
        }
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let active = (StatusCode::OK, json!({"dismissed":false}));
    let dismissed = (StatusCode::OK, json!({"dismissed":true}));
    assert_eq!(request(&api, "GET", PATH, None, "", Value::Null).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(request(&api, "POST", DISMISS, None, "", json!({})).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(request(&api, "GET", PATH, Some(&first), "", Value::Null).await, active);
    assert_eq!(request(&api, "POST", DISMISS, Some(&first), "", json!({})).await.0, StatusCode::FORBIDDEN);
    assert_eq!(request(&api, "GET", PATH, Some(&second), "", Value::Null).await, active);

    let csrf = "fixture-csrf";
    let (one, two) = tokio::join!(
        request(&api, "POST", DISMISS, Some(&first), csrf, json!({})),
        request(&api, "POST", DISMISS, Some(&second), csrf, json!({})),
    );
    assert_eq!(one, dismissed);
    assert_eq!(two, dismissed);
    let reset = request(&api, "POST", "/api/preferences/tours/reset", Some(&first), csrf,
        json!({"generation":0})).await;
    assert_eq!(reset.0, StatusCode::OK);
    assert_eq!(request(&api, "GET", PATH, Some(&owner), "", Value::Null).await, active);

    let reopened = App::new(app.path.as_ref().clone(), app.origin.to_string()).await.unwrap();
    let api = router(reopened);
    assert_eq!(request(&api, "GET", PATH, Some(&second), "", Value::Null).await, dismissed);
    let export = "/api/account/export";
    let export_viewer = request(&api, "GET", export, Some(&first), "", Value::Null).await;
    assert_eq!(export_viewer.0, StatusCode::OK);
    let rows = export_viewer.1["roster_next_steps"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert!(rows[0]["dismissed_at"].as_i64().unwrap() > 0);
    let export_owner = request(&api, "GET", export, Some(&owner), "", Value::Null).await;
    assert_eq!(export_owner.1["roster_next_steps"], json!([]));

    app.db(|db| {
        db.execute("INSERT INTO dashboard_pins(player,encoded) VALUES(1,'fixture')", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(request(&api, "POST", DISMISS, Some(&owner), csrf, json!({})).await.0, StatusCode::LOCKED);
    assert_eq!(request(&api, "GET", PATH, Some(&owner), "", Value::Null).await, active);
}
