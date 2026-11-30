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
    let set = |session: &str, csrf: &str, revision: i64, page: &str, style: Option<&str>| {
        let mut value = json!({"revision":revision,"character_page":page});
        if let Some(style) = style {
            value["icon_style"] = json!(style);
        }
        send("PUT", Some(session), csrf, value)
    };
    let initial = json!({"revision":0,"character_page":"full","icon_style":"standard"});
    let soft = json!({"revision":1,"character_page":"simple","icon_style":"soft_color"});
    let badge = json!({"revision":3,"character_page":"full","icon_style":"color_badge"});
    assert_eq!(get(None).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(get(Some(&friend)).await.1, initial);
    assert_eq!(set(&friend, "wrong", 0, "simple", Some("soft_color")).await.0, StatusCode::FORBIDDEN);
    assert_eq!(set(&friend, "fixture-csrf", 0, "unsupported", None).await.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(set(&friend, "fixture-csrf", 0, "simple", Some("rainbow")).await.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(set(&friend, "fixture-csrf", 0, "simple", Some("soft_color")).await.1, soft);
    assert_eq!(get(Some(&second)).await.1, soft);
    assert_eq!(set(&second, "fixture-csrf", 0, "full", Some("color_badge")).await.0, StatusCode::CONFLICT);
    let older_client = set(&second, "fixture-csrf", 1, "full", None).await;
    assert_eq!(older_client.1, json!({"revision":2,"character_page":"full","icon_style":"soft_color"}));
    assert_eq!(set(&second, "fixture-csrf", 2, "full", Some("color_badge")).await.1, badge);
    assert_eq!(get(Some(&friend)).await.1, badge);
    assert_eq!(get(Some(&owner)).await.1, initial);
    app.db(|db| {
        db.execute("INSERT INTO dashboard_pins(player,encoded) VALUES(2,'fixture')", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(get(Some(&second)).await.1, badge);
    assert_eq!(set(&second, "fixture-csrf", 3, "full", Some("standard")).await.0, StatusCode::LOCKED);
}
