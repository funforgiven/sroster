use super::*;
use crate::{router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::Request};
use serde_json::{Value, json};
use tower::ServiceExt;

#[tokio::test]
async fn warning_choices_are_private_revisioned_and_available_across_sessions() {
    let (_temp, app, friend) = fixture().await;
    let second = auth::random();
    let owner = auth::random();
    let second_digest = auth::digest(&second);
    let owner_digest = auth::digest(&owner);
    app.db(move |db| {
        for (digest, player) in [(second_digest, 2), (owner_digest, 1)] {
            db.execute("INSERT INTO web_sessions VALUES(?1,?2,'fixture-csrf',unixepoch()+600)", params![digest, player])?;
        }
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |session: Option<&str>, csrf: &str, body: Option<Value>| {
        let mut request = Request::builder().method(if body.is_some() { "PUT" } else { "GET" })
            .uri("/api/preferences/expiry-warnings").header("x-csrf-token", csrf)
            .header("content-type", "application/json");
        if let Some(session) = session {
            request = request.header("cookie", format!("sroster_session={session}"));
        }
        let request = request.body(body.map_or_else(Body::empty, |body| Body::from(body.to_string()))).unwrap();
        let response = api.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 4096).await.unwrap();
        (status, serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null))
    };
    let defaults = json!({"settings":{"revision":0,"days":1,"style":"color"},
        "days":[1,3,7],"styles":["color","pulsing"]});
    assert_eq!(send(None, "", None).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(send(Some(&friend), "", None).await, (StatusCode::OK, defaults.clone()));
    let settings = |revision, days, style| Some(json!({"revision":revision,"days":days,"style":style}));
    assert_eq!(send(Some(&friend), "bad", settings(0, 3, "color")).await.0, StatusCode::FORBIDDEN);
    assert_eq!(send(Some(&friend), "fixture-csrf", settings(0, 2, "color")).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(send(Some(&friend), "fixture-csrf", settings(0, 3, "fast")).await.0, StatusCode::UNPROCESSABLE_ENTITY);

    let (status, first) = send(Some(&friend), "fixture-csrf", settings(0, 3, "color")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(first["settings"], json!({"revision":1,"days":3,"style":"color"}));
    assert_eq!(send(Some(&second), "", None).await.1, first);
    assert_eq!(send(Some(&second), "fixture-csrf", settings(0, 7, "pulsing")).await.0, StatusCode::CONFLICT);
    let (status, pulsing) = send(Some(&second), "fixture-csrf", settings(1, 3, "pulsing")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(pulsing["settings"], json!({"revision":2,"days":3,"style":"pulsing"}));
    let (status, week) = send(Some(&friend), "fixture-csrf", settings(2, 7, "pulsing")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(week["settings"], json!({"revision":3,"days":7,"style":"pulsing"}));
    assert_eq!(send(Some(&owner), "", None).await.1, defaults);

    app.db(|db| {
        db.execute("INSERT INTO dashboard_pins(player,encoded) VALUES(2,'fixture')", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(send(Some(&second), "", None).await.1, week);
    assert_eq!(send(Some(&second), "fixture-csrf", settings(3, 1, "color")).await.0, StatusCode::LOCKED);
}
