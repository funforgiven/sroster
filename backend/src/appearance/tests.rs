use super::*;
use crate::{router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::Request};
use serde_json::{Value, json};
use tower::ServiceExt;

#[tokio::test]
async fn committed_appearance_updates_reach_the_same_players_open_dashboards() {
    use futures_util::{SinkExt, StreamExt};
    use std::time::Duration;
    use tokio::net::{TcpListener, TcpStream};
    use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async,
        tungstenite::{Message, client::IntoClientRequest}};

    type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
    async fn next_appearance(socket: &mut Socket) -> Value {
        while let Some(Ok(message)) = socket.next().await {
            if let Ok(text) = message.to_text() {
                let frame: Value = serde_json::from_str(text).unwrap();
                if frame["type"] == "view" {
                    assert_eq!(frame["view"], json!({"topic":"appearance"}));
                    return frame["data"].clone();
                }
            }
        }
        panic!("appearance subscription ended before an update");
    }

    let (_temp, app, browser) = fixture().await;
    let writer = auth::random();
    let other = auth::random();
    let digests = [auth::digest(&writer), auth::digest(&other)];
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,2,'fixture-csrf',unixepoch()+600),
            (?2,1,'fixture-csrf',unixepoch()+600)", digests)?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let open = async |session: &str| {
        let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
        request.headers_mut().insert("origin", app.origin.parse().unwrap());
        request.headers_mut().insert("cookie", format!("sroster_session={session}").parse().unwrap());
        let (mut socket, _) = connect_async(request).await.unwrap();
        socket.send(Message::Text(json!({"type":"subscribe","views":[{"topic":"appearance"}]}).to_string().into()))
            .await.unwrap();
        socket
    };
    let call = async |method: &str, session: &str, value: Value| {
        let response = api.clone().oneshot(Request::builder().method(method).uri("/api/preferences/appearance")
            .header("cookie", format!("sroster_session={session}"))
            .header("x-csrf-token", "fixture-csrf").header("content-type", "application/json")
            .body(Body::from(value.to_string())).unwrap()).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 8192).await.unwrap();
        (status, serde_json::from_slice::<Value>(&bytes).unwrap())
    };
    let expect = async |socket: &mut Socket, session: &str| {
        let data = tokio::time::timeout(Duration::from_secs(2), next_appearance(socket)).await.unwrap();
        assert_eq!(data, call("GET", session, Value::Null).await.1);
        data
    };
    let mut watch = open(&browser).await;
    let mut unrelated = open(&other).await;
    assert_eq!(expect(&mut watch, &browser).await["revision"], 0);
    assert_eq!(expect(&mut unrelated, &other).await["revision"], 0);

    let draft = json!({"revision":0,"theme":"dark","locale":"tr","icon_style":"color_badge",
        "character_page":"simple","alchemy_show_all_items":true});
    let (status, saved) = call("PUT", &writer, draft.clone()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(expect(&mut watch, &browser).await, saved);
    assert_eq!(call("PUT", &browser, draft).await.0, StatusCode::CONFLICT);
    assert!(tokio::time::timeout(Duration::from_millis(150), next_appearance(&mut unrelated)).await.is_err());

    drop(watch);
    let (status, latest) = call("PUT", &writer, json!({"revision":1,"theme":"system","locale":"pt-BR",
        "alchemy_show_all_items":false})).await;
    assert_eq!(status, StatusCode::OK);
    assert!(latest.get("alchemy_show_all_items").is_none());
    assert_eq!(latest["icon_style"], "color_badge");
    let mut reconnected = open(&browser).await;
    assert_eq!(expect(&mut reconnected, &browser).await, latest);
    server.abort();
}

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
