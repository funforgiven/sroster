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
    let theme = |session: &str, revision: i64, selection: &str| {
        send("PUT", Some(session), "fixture-csrf", json!({"revision":revision,"theme":selection}))
    };
    let initial = json!({"revision":0,"character_page":"full","icon_style":"standard","theme":"system"});
    let soft = json!({"revision":1,"character_page":"simple","icon_style":"soft_color","theme":"system"});
    let badge = json!({"revision":3,"character_page":"full","icon_style":"color_badge","theme":"system"});
    assert_eq!(get(None).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(get(Some(&friend)).await.1, initial);
    assert_eq!(set(&friend, "wrong", 0, "simple", Some("soft_color")).await.0, StatusCode::FORBIDDEN);
    assert_eq!(set(&friend, "fixture-csrf", 0, "unsupported", None).await.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(set(&friend, "fixture-csrf", 0, "simple", Some("rainbow")).await.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(set(&friend, "fixture-csrf", 0, "simple", Some("soft_color")).await.1, soft);
    assert_eq!(get(Some(&second)).await.1, soft);
    assert_eq!(set(&second, "fixture-csrf", 0, "full", Some("color_badge")).await.0, StatusCode::CONFLICT);
    let older_client = set(&second, "fixture-csrf", 1, "full", None).await;
    assert_eq!(older_client.1, json!({"revision":2,"character_page":"full","icon_style":"soft_color","theme":"system"}));
    assert_eq!(set(&second, "fixture-csrf", 2, "full", Some("color_badge")).await.1, badge);
    assert_eq!(get(Some(&friend)).await.1, badge);
    assert_eq!(theme(&second, 3, "auto").await.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(send("PUT", Some(&friend), "fixture-csrf", json!({"revision":3})).await.0, StatusCode::BAD_REQUEST);
    let light = json!({"revision":4,"character_page":"full","icon_style":"color_badge","theme":"light"});
    assert_eq!(theme(&second, 3, "light").await.1, light);
    assert_eq!(get(Some(&friend)).await.1, light);
    assert_eq!(theme(&friend, 3, "dark").await.0, StatusCode::CONFLICT);
    let dark = theme(&friend, 4, "dark").await.1;
    assert_eq!(dark["theme"], "dark");
    let saved = set(&second, "fixture-csrf", 5, "simple", None).await.1;
    assert_eq!(saved, json!({"revision":6,"character_page":"simple","icon_style":"color_badge","theme":"dark"}));
    let system = theme(&second, 6, "system").await.1;
    assert_eq!(system["theme"], "system");
    assert_eq!(system["revision"], 7);
    assert_eq!(get(Some(&owner)).await.1, initial);

    let language = |session: &str, revision: i64, value: &str| {
        send("PUT", Some(session), "fixture-csrf", json!({"revision":revision,"locale":value}))
    };
    assert_eq!(language(&friend, 7, "pt").await.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(send("PUT", Some(&friend), "bad", json!({"revision":7,"locale":"de"})).await.0, StatusCode::FORBIDDEN);
    let german = json!({"revision":8,"character_page":"simple","icon_style":"color_badge","theme":"system","locale":"de"});
    assert_eq!(language(&friend, 7, "de").await, (StatusCode::OK, german.clone()));
    assert_eq!(get(Some(&second)).await.1, german);
    assert_eq!(language(&second, 7, "tr").await.0, StatusCode::CONFLICT);
    assert_eq!(get(Some(&owner)).await.1, initial);
    let saved_dark = theme(&second, 8, "dark").await.1;
    assert_eq!(saved_dark["locale"], "de");
    assert_eq!(saved_dark["theme"], "dark");
    for (revision, locale) in [(9, "tr"), (10, "es"), (11, "pt-BR"), (12, "en")] {
        let result = language(&friend, revision, locale).await;
        assert_eq!(result.0, StatusCode::OK);
        assert_eq!(result.1["locale"], locale);
    }
    let alchemy_scope = |session: &str, csrf: &str, revision: i64, show_all: bool| {
        send("PUT", Some(session), csrf, json!({"revision":revision,"alchemy_show_all_items":show_all}))
    };
    assert_eq!(alchemy_scope(&friend, "bad", 13, true).await.0, StatusCode::FORBIDDEN);
    let shown = alchemy_scope(&friend, "fixture-csrf", 13, true).await;
    assert_eq!(shown.0, StatusCode::OK);
    assert_eq!(shown.1["alchemy_show_all_items"], true);
    assert_eq!(get(Some(&second)).await.1, shown.1);
    assert_eq!(get(Some(&owner)).await.1, initial);
    assert_eq!(alchemy_scope(&second, "fixture-csrf", 13, false).await.0, StatusCode::CONFLICT);
    let older = set(&second, "fixture-csrf", 14, "full", None).await;
    assert_eq!(older.0, StatusCode::OK);
    assert_eq!(older.1["alchemy_show_all_items"], true);
    let hidden = alchemy_scope(&friend, "fixture-csrf", 15, false).await;
    assert_eq!(hidden.0, StatusCode::OK);
    assert!(hidden.1.get("alchemy_show_all_items").is_none());
    assert_eq!(get(Some(&second)).await.1, hidden.1);
    app.db(|db| {
        db.execute("INSERT INTO dashboard_pins(player,encoded) VALUES(2,'fixture')", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(get(Some(&second)).await.1["locale"], "en");
    assert_eq!(theme(&second, 16, "light").await.0, StatusCode::LOCKED);
    assert_eq!(language(&second, 16, "tr").await.0, StatusCode::LOCKED);
    assert_eq!(alchemy_scope(&second, "fixture-csrf", 16, true).await.0, StatusCode::LOCKED);
}
