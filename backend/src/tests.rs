use super::{auth, db::App, router};
use axum::{
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode},
};
use futures_util::{SinkExt, StreamExt};
use rusqlite::params;
use serde_json::Value;
use std::time::Duration;
use tokio_tungstenite::{
    connect_async,
    tungstenite::{Message, client::IntoClientRequest},
};
use tower::ServiceExt;

pub(crate) async fn fixture() -> (tempfile::TempDir, App, String) {
    let temp = tempfile::tempdir().unwrap();
    let app = App::new(temp.path().join("test.db"), "http://localhost:8000".into())
        .await
        .unwrap();
    let token = auth::random();
    let hash = auth::digest(&token);
    app.db(move|db|{
        db.execute_batch("INSERT INTO sroster_player(id,issuer,subject,display_name,friend_code) VALUES
            (1,'issuer','owner','Owner','1111'),(2,'issuer','friend','Friend','2222');
            INSERT INTO sroster_installation(id,name,credential_digest,created_at,owner_id)
            VALUES(1,'PC','test',CURRENT_TIMESTAMP,1);
            INSERT INTO sroster_character (id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,unixepoch(),'{\"level\":114}','[]');
            INSERT INTO sroster_friendgrant(access,character_id,grantee_id) VALUES ('read',1,2);")?;
        db.execute("INSERT INTO web_sessions VALUES(?1,2,'fixture-csrf',unixepoch()+600)",[hash])?;
        Ok(())
    }).await.unwrap();
    (temp, app, token)
}

#[tokio::test]
async fn news_changelog_and_guide_endpoints_are_retired() {
    let (_temp, app, viewer) = fixture().await;
    let api = router(app);
    for (method, path) in [
        ("GET", "/api/public/news"),
        ("GET", "/api/public/news/choose-what-you-share"),
        ("GET", "/api/public/news/media/sharing-ledger"),
        ("GET", "/api/public/changelog"),
        ("GET", "/api/preferences/tours"),
        ("POST", "/api/preferences/tours/complete"),
        ("POST", "/api/preferences/tours/reset"),
    ] {
        let response = api.clone().oneshot(Request::builder()
            .method(method).uri(path)
            .header("cookie", format!("sroster_session={viewer}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from("{}")).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{method} {path}");
    }
}

#[tokio::test]
async fn trade_transport_choices_are_native_and_require_current_character_access() {
    let (_temp, app, viewer) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let at = chrono::Utc::now().timestamp() - 10;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let publish = async |offset: i64, locale: i64, choices: Value| {
        let response = api.clone().oneshot(Request::post("/v1/report")
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(serde_json::json!({"version":1,"at":at+offset,"server":"Legion","name":"Blade",
                "level":114,"game_locale":locale,"trade_transport_choices":choices}).to_string())).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
    };
    let read = async |path: &str| {
        let response = api.clone().oneshot(Request::get(path)
            .header("cookie", format!("sroster_session={viewer}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        (response.status(), serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 16384).await.unwrap()).unwrap())
    };
    let choices = serde_json::json!([{"model":400,"name":"Binek"},{"model":401,"name":"Binek"}]);
    let mut reported = choices.clone();
    reported[0]["path"] = serde_json::json!("Local source");
    publish(0, 22, reported).await;
    assert_eq!(read("/api/characters/1").await.1["character"]["trade_transport_choices"], choices);
    assert_eq!(read("/api/party").await.1["members"][0]["trade_transport_choices"], choices);
    publish(1, 56, choices.clone()).await;
    assert!(read("/api/characters/1").await.1["character"].get("trade_transport_choices").is_none());
    publish(2, 22, serde_json::json!([choices[0], choices[0]])).await;
    assert!(read("/api/characters/1").await.1["character"].get("trade_transport_choices").is_none());
    publish(3, 22, serde_json::json!([])).await;
    assert_eq!(read("/api/characters/1").await.1["character"]["trade_transport_choices"], serde_json::json!([]));
    publish(4, 22, choices).await;
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read("/api/characters/1").await.0, StatusCode::NOT_FOUND);
    assert_eq!(read("/api/party").await.1["members"], serde_json::json!([]));
}

#[tokio::test]
async fn private_session_events_preserve_zero_and_clear_missing_or_invalid_observations() {
    let (_temp, app, viewer) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let at = chrono::Utc::now().timestamp() - 10;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let push = async |seconds: i64, events: Option<Value>| {
        let mut body = serde_json::json!({"version":1,"at":at + seconds,"server":"Legion","name":"Blade","level":114});
        if let Some(events) = events { body["session_events"] = events; }
        let response = api.clone().oneshot(Request::post("/v1/report")
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap();
        assert_eq!(response.status(), 204);
    };
    let read = async || {
        let response = api.clone().oneshot(Request::get("/api/characters/1")
            .header("cookie", format!("sroster_session={viewer}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        let status = response.status();
        let body: Value = serde_json::from_slice(&to_bytes(response.into_body(), 12000).await.unwrap()).unwrap();
        (status, body)
    };
    let zero = serde_json::json!({"started_at":at,"deaths":0,"drops":0,"rare_drops":0});
    let mut input = zero.clone();
    input["private"] = serde_json::json!("strip this field");
    push(0, Some(input)).await;
    assert_eq!(read().await.1["character"]["session_events"], zero);

    for (second, events) in [
        (1, Some(serde_json::json!({"started_at":at+10,"deaths":1,"drops":0,"rare_drops":0}))),
        (2, Some(serde_json::json!({"started_at":at,"deaths":1,"drops":0,"rare_drops":1}))),
        (3, None),
    ] {
        push(second, events).await;
        assert!(read().await.1["character"].get("session_events").is_none());
    }
    push(4, Some(zero)).await;
    app.db(|db| { db.execute("DELETE FROM sroster_friendgrant", [])?; Ok(()) }).await.unwrap();
    assert_eq!(read().await.0, 404);
}

#[tokio::test]
async fn protected_http_routes_and_csrf() {
    let (_tmp, app, token) = fixture().await;
    let request = |path: &str, cookie: bool| {
        let mut req = Request::builder().uri(path);
        if cookie {
            req = req.header("cookie", format!("sroster_session={token}"));
        }
        req.body(Body::empty()).unwrap()
    };
    let service = router(app.clone());
    assert_eq!(
        service
            .clone()
            .oneshot(request("/api/party", false))
            .await
            .unwrap()
            .status(),
        401
    );
    let response = service
        .clone()
        .oneshot(request("/api/characters/1", true))
        .await
        .unwrap();
    let json: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
    assert_eq!(json["character"]["name"], "Blade");
    assert_eq!(json["access"], "read");
    let logout = |csrf: &str, origin: &str| {
        Request::post("/auth/logout")
            .header("cookie", format!("sroster_session={token}"))
            .header("x-csrf-token", csrf)
            .header("origin", origin)
            .body(Body::empty())
            .unwrap()
    };
    assert_eq!(
        service
            .clone()
            .oneshot(logout("bad", "http://localhost:8000"))
            .await
            .unwrap()
            .status(),
        403
    );
    assert_eq!(
        service
            .clone()
            .oneshot(logout("fixture-csrf", "https://other.example"))
            .await
            .unwrap()
            .status(),
        403
    );
    assert_eq!(
        service
            .clone()
            .oneshot(logout("fixture-csrf", "http://localhost:8000"))
            .await
            .unwrap()
            .status(),
        204
    );
    assert_eq!(
        service
            .oneshot(request("/api/party", true))
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn browser_recovery_uses_the_session_that_owns_its_cache_scope() {
    let (_temp, app, previous) = fixture().await;
    let current = auth::random();
    let sibling = auth::random();
    let hashes = [auth::digest(&current), auth::digest(&sibling)];
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES
            (?1,1,'owner-csrf',unixepoch()+600), (?2,2,'friend-csrf',unixepoch()+600)", hashes)?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let read = async |path: &str, session: Option<&str>, scope: Option<&str>| {
        let mut request = Request::get(path);
        if let Some(session) = session {
            request = request.header("cookie", format!("sroster_session={session}"));
        }
        if let Some(scope) = scope {
            request = request.header("x-sroster-cache-scope", scope);
        }
        let response = api.clone().oneshot(request.body(Body::empty()).unwrap()).await.unwrap();
        let status = response.status();
        let body: Value = serde_json::from_slice(&to_bytes(response.into_body(), 32768).await.unwrap()).unwrap();
        (status, body)
    };
    let read_scope = async |session: &str| {
        let (status, body) = read("/api/session", Some(session), None).await;
        assert_eq!(status, StatusCode::OK);
        body["cache_scope"].as_str().unwrap().to_owned()
    };
    let previous_scope = read_scope(&previous).await;
    let current_scope = read_scope(&current).await;
    assert_ne!(previous_scope, current_scope);
    let date = chrono::Utc::now().date_naive().pred_opt().unwrap();
    let summary = format!("date={date}&timezone=UTC&live=false");
    let filtered_views = [
        ("/api/items", "/api/items/live", "q=potion&source=carried"),
        ("/api/console", "/api/console/live", "character=1&source=events"),
        ("/api/history/summary", "/api/history/summary/live", summary.as_str()),
    ];

    let digest = auth::digest(&current);
    let old_last_used = chrono::Utc::now().timestamp() - 120;
    let update_digest = digest.clone();
    app.db(move |db| {
        db.execute("UPDATE browser_session_details SET last_used=?2 WHERE session=?1", params![update_digest, old_last_used])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read("/api/console/chat?before=2", Some(&current), Some(&previous_scope)).await.0, StatusCode::CONFLICT);
    for (path, _, query) in filtered_views {
        let path = format!("{path}?{query}");
        assert_eq!(read(&path, Some(&current), Some(&previous_scope)).await, (
            StatusCode::CONFLICT, serde_json::json!({"error": "The browser session changed. Try again."}),
        ), "{path}");
        assert_eq!(read(&path, Some(&sibling), Some(&previous_scope)).await.0, StatusCode::CONFLICT, "{path}");
        assert_eq!(read(&path, None, Some(&current_scope)).await.0, StatusCode::UNAUTHORIZED, "{path}");
    }
    let last_used = app.db(move |db| {
        Ok(db.query_row("SELECT last_used FROM browser_session_details WHERE session=?1", [digest], |row| row.get::<_, i64>(0))?)
    }).await.unwrap();
    assert_eq!(last_used, old_last_used);

    for path in [
        "/api/party", "/api/telemetry?focus=1", "/api/notes", "/api/character-choices", "/api/notifications",
        "/api/characters/1/chat", "/api/characters/1/chat?before=2", "/api/console/chat", "/api/console/chat?before=2",
        "/api/characters/1/chat/outgoing", "/api/preferences/chat", "/api/console/uniques?character=1",
    ] {
        assert_eq!(read(path, Some(&current), Some(&current_scope)).await.0, StatusCode::OK, "{path}");
        assert_eq!(read(path, Some(&current), Some(&previous_scope)).await, (
            StatusCode::CONFLICT, serde_json::json!({"error": "The browser session changed. Try again."}),
        ), "{path}");
    }
    assert_eq!(read("/api/party", Some(&sibling), Some(&previous_scope)).await.0, StatusCode::CONFLICT);
    assert_eq!(read("/api/console/chat", Some(&sibling), Some(&previous_scope)).await.0, StatusCode::CONFLICT);
    assert_eq!(read("/api/console/chat", Some(&current), None).await.0, StatusCode::OK);
    assert_eq!(read("/api/party", None, Some(&current_scope)).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(read("/api/party", Some(&current), None).await.0, StatusCode::OK);

    let (_, initial_inbox) = read("/api/characters/1/chat", Some(&current), Some(&current_scope)).await;
    let (_, initial_preferences) = read("/api/preferences/chat", Some(&current), Some(&current_scope)).await;
    for (method, path, body) in [
        (Method::PUT, "/api/characters/1/chat/pairing",
            serde_json::json!({"revision":initial_inbox["pairing"]["revision"],"key_id":"a".repeat(64)})),
        (Method::PUT, "/api/preferences/chat",
            serde_json::json!({"revision":initial_preferences["settings"]["revision"],"categories":["private"]})),
        (Method::POST, "/api/characters/1/chat/outgoing", serde_json::json!({
            "id":uuid::Uuid::new_v4(),"binding":uuid::Uuid::new_v4(),"session":"a".repeat(32),
            "nonce":"A".repeat(16),"ciphertext":"A".repeat(24)
        })),
    ] {
        let request = Request::builder().method(method).uri(path)
            .header("cookie", format!("sroster_session={current}"))
            .header("x-sroster-cache-scope", previous_scope.as_str())
            .header("x-csrf-token", "owner-csrf")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap();
        let response = api.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::CONFLICT, "{path}");
        let body: Value = serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap();
        assert_eq!(body, serde_json::json!({"error":"The browser session changed. Try again."}));
    }
    assert_eq!(read("/api/characters/1/chat", Some(&current), Some(&current_scope)).await.1, initial_inbox);
    assert_eq!(read("/api/preferences/chat", Some(&current), Some(&current_scope)).await.1, initial_preferences);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let socket_api = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, socket_api).await.unwrap() });
    for (path, array) in [("/api/live", false), ("/api/telemetry/live", true)] {
        let request = |scope: &str| {
            let focus = if array { "&focus=1" } else { "" };
            let mut request = format!("ws://{address}{path}?cache_scope={scope}{focus}")
                .into_client_request().unwrap();
            request.headers_mut().insert("origin", app.origin.parse().unwrap());
            request.headers_mut().insert("cookie", format!("sroster_session={current}").parse().unwrap());
            request
        };
        let mismatch = connect_async(request(&previous_scope)).await.err().expect("old scope rejected");
        assert!(matches!(mismatch, tokio_tungstenite::tungstenite::Error::Http(response)
            if response.status() == StatusCode::CONFLICT));
        let (mut socket, _) = connect_async(request(&current_scope)).await.unwrap();
        let frame = tokio::time::timeout(Duration::from_secs(2), socket.next()).await.unwrap().unwrap().unwrap();
        let body: Value = serde_json::from_str(frame.to_text().unwrap()).unwrap();
        if array {
            assert!(body.is_array());
            assert_eq!(body, read("/api/telemetry?focus=1", Some(&current), Some(&current_scope)).await.1);
        } else {
            assert_eq!(body["type"], "roster");
            assert_eq!(body["data"]["members"][0]["name"], "Blade");
            assert_eq!(body["data"]["access_revision"],
                read("/api/party", Some(&current), Some(&current_scope)).await.1["access_revision"]);
        }
    }
    let sibling_digest = auth::digest(&sibling);
    let update_digest = sibling_digest.clone();
    app.db(move |db| {
        db.execute("UPDATE browser_session_details SET last_used=?2 WHERE session=?1", params![update_digest, old_last_used])?;
        Ok(())
    }).await.unwrap();
    for (http_path, socket_path, query) in filtered_views {
        let request = |session: Option<&str>, scope: &str| {
            let mut request = format!("ws://{address}{socket_path}?{query}&cache_scope={scope}")
                .into_client_request().unwrap();
            request.headers_mut().insert("origin", app.origin.parse().unwrap());
            if let Some(session) = session {
                request.headers_mut().insert("cookie", format!("sroster_session={session}").parse().unwrap());
            }
            request
        };
        for (cookie, expected) in [(Some(current.as_str()), StatusCode::CONFLICT),
            (Some(sibling.as_str()), StatusCode::CONFLICT), (None, StatusCode::UNAUTHORIZED)] {
            let error = connect_async(request(cookie, &previous_scope)).await.err().expect("request rejected");
            assert!(matches!(error, tokio_tungstenite::tungstenite::Error::Http(response)
                if response.status() == expected), "{socket_path}");
        }
        let path = format!("{http_path}?{query}");
        let (status, expected) = read(&path, Some(&current), Some(&current_scope)).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        assert_eq!(read(&path, Some(&current), None).await, (status, expected.clone()));
        let (mut socket, _) = connect_async(request(Some(&current), &current_scope)).await.unwrap();
        let frame = tokio::time::timeout(Duration::from_secs(2), socket.next()).await.unwrap().unwrap().unwrap();
        assert_eq!(serde_json::from_str::<Value>(frame.to_text().unwrap()).unwrap(), expected, "{socket_path}");
    }
    let last_used = app.db(move |db| {
        Ok(db.query_row("SELECT last_used FROM browser_session_details WHERE session=?1", [sibling_digest],
            |row| row.get::<_, i64>(0))?)
    }).await.unwrap();
    assert_eq!(last_used, old_last_used);
    server.abort();
}

#[tokio::test]
async fn open_socket_rechecks_grants_and_sessions() {
    let (_tmp, app, token) = fixture().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let serve_app = app.clone();
    let server =
        tokio::spawn(async move { axum::serve(listener, router(serve_app)).await.unwrap() });
    let request = |origin: &str| {
        let mut req = format!("ws://{addr}/api/live")
            .into_client_request()
            .unwrap();
        req.headers_mut().insert("origin", origin.parse().unwrap());
        req.headers_mut().insert(
            "cookie",
            format!("sroster_session={token}").parse().unwrap(),
        );
        req
    };
    let http_roster = async |session: &str| {
        let response = router(app.clone()).oneshot(Request::get("/api/party")
            .header("cookie", format!("sroster_session={session}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 32768).await.unwrap()).unwrap()
    };
    assert!(
        connect_async(request("https://other.example"))
            .await
            .is_err()
    );
    let (mut socket, _) = connect_async(request("http://localhost:8000"))
        .await
        .unwrap();
    let first = socket.next().await.unwrap().unwrap();
    let first: Value = serde_json::from_str(first.to_text().unwrap()).unwrap();
    assert_eq!(first["data"]["members"][0]["name"], "Blade");
    assert_eq!(first["access_changed"], true);
    assert_eq!(first["visibility_updates"], true);
    assert_eq!(first["view_subscriptions"], true);
    let initial = http_roster(&token).await;
    assert_eq!(first["data"]["members"], initial["members"]);
    let initial_revision = initial["access_revision"].as_str().unwrap();
    assert_eq!(initial_revision.len(), 43);
    assert_eq!(first["data"]["access_revision"], initial_revision);
    let other_session = auth::random();
    let other_hash = auth::digest(&other_session);
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,2,'fixture-csrf',unixepoch()+600)", [other_hash])?;
        Ok(())
    }).await.unwrap();
    let other = http_roster(&other_session).await;
    assert_eq!(other["members"], initial["members"]);
    assert_ne!(other["access_revision"], initial["access_revision"]);
    let visibility = |visible: bool| {
        Message::Text(serde_json::json!({"type":"visibility","visible":visible}).to_string().into())
    };
    socket.send(visibility(false)).await.unwrap();
    socket.send(Message::Ping(vec![1].into())).await.unwrap();
    assert!(tokio::time::timeout(Duration::from_secs(2), socket.next())
        .await.unwrap().unwrap().unwrap().is_pong());
    socket.send(Message::Text(r#"{"type":"heartbeat"}"#.into())).await.unwrap();
    let echo = tokio::time::timeout(Duration::from_secs(2), socket.next())
        .await.unwrap().unwrap().unwrap();
    assert_eq!(echo.to_text().unwrap(), r#"{"type":"heartbeat"}"#);
    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.level',115) WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    assert!(tokio::time::timeout(Duration::from_millis(200), socket.next()).await.is_err());
    socket.send(visibility(true)).await.unwrap();
    let latest = tokio::time::timeout(Duration::from_secs(2), socket.next())
        .await.unwrap().unwrap().unwrap();
    let latest: Value = serde_json::from_str(latest.to_text().unwrap()).unwrap();
    assert_eq!(latest["data"]["members"][0]["level"], 115);
    assert_eq!(latest["access_changed"], false);
    assert_eq!(latest["data"]["access_revision"], initial_revision);
    app.db(|db| {
        db.execute(
            "UPDATE sroster_character SET received_at=datetime('now','-2 days') WHERE id=1",
            [],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    app.notify();
    let old = tokio::time::timeout(Duration::from_secs(2), socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let old: Value = serde_json::from_str(old.to_text().unwrap()).unwrap();
    assert!(old["data"]["members"].as_array().unwrap().is_empty());
    assert_eq!(old["access_changed"], false);
    assert_eq!(old["data"]["access_revision"], initial_revision);
    let aged_out = http_roster(&token).await;
    assert_eq!(aged_out["members"], old["data"]["members"]);
    assert_eq!(aged_out["access_revision"], initial_revision);
    socket.send(visibility(false)).await.unwrap();
    socket.send(Message::Ping(vec![2].into())).await.unwrap();
    assert!(tokio::time::timeout(Duration::from_secs(2), socket.next())
        .await.unwrap().unwrap().unwrap().is_pong());
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1 AND grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    let role_change = tokio::time::timeout(Duration::from_secs(2), socket.next())
        .await.unwrap().unwrap().unwrap();
    let role_change: Value = serde_json::from_str(role_change.to_text().unwrap()).unwrap();
    let played = http_roster(&token).await;
    assert_eq!(played["members"], aged_out["members"]);
    assert_ne!(played["access_revision"], initial_revision);
    assert_eq!(role_change["access_changed"], true);
    assert_eq!(role_change["data"]["access_revision"], played["access_revision"]);
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        Ok(())
    })
    .await
    .unwrap();
    app.notify();
    let revoked = tokio::time::timeout(Duration::from_secs(2), socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let revoked: Value = serde_json::from_str(revoked.to_text().unwrap()).unwrap();
    assert_eq!(revoked["data"]["members"].as_array().unwrap().len(), 0);
    assert_eq!(revoked["access_changed"], true);
    let after_revoke = http_roster(&token).await;
    assert_eq!(after_revoke["members"], aged_out["members"]);
    assert_ne!(after_revoke["access_revision"], played["access_revision"]);
    assert_eq!(revoked["data"]["access_revision"], after_revoke["access_revision"]);
    let (mut reconnect, _) = connect_async(request("http://localhost:8000")).await.unwrap();
    let fresh = tokio::time::timeout(Duration::from_secs(2), reconnect.next())
        .await.unwrap().unwrap().unwrap();
    let fresh: Value = serde_json::from_str(fresh.to_text().unwrap()).unwrap();
    assert!(fresh["data"]["members"].as_array().unwrap().is_empty());
    assert_eq!(fresh["access_changed"], true);
    assert_eq!(fresh["data"]["members"], after_revoke["members"]);
    assert_eq!(fresh["data"]["access_revision"], after_revoke["access_revision"]);
    drop(reconnect);
    app.db(|db| {
        db.execute("DELETE FROM web_sessions", params![])?;
        Ok(())
    })
    .await
    .unwrap();
    app.notify();
    assert!(
        tokio::time::timeout(Duration::from_secs(2), socket.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap()
            .is_close()
    );
    server.abort();
}

#[tokio::test]
async fn live_private_views_follow_uploads_unsubscribe_and_revoke_access() {
    use serde_json::json;
    let (_temp, app, viewer) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let at = chrono::Utc::now().timestamp() - 1;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1", [at])?;
        Ok(())
    }).await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let api = router(app.clone());
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut request = format!("ws://{addr}/api/live").into_client_request().unwrap();
    request.headers_mut().insert("origin", "http://localhost:8000".parse().unwrap());
    request.headers_mut().insert("cookie", format!("sroster_session={viewer}").parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    let initial: Value = serde_json::from_str(socket.next().await.unwrap().unwrap().to_text().unwrap()).unwrap();
    assert_eq!(initial["view_subscriptions"], true);
    let view = json!({"topic":"containers","character":1,"carried_and_worn":true,"include_counts":true});
    let subscribe = |views| Message::Text(json!({"type":"subscribe","views":views}).to_string().into());
    socket.send(subscribe(json!([view]))).await.unwrap();
    let frame: Value = serde_json::from_str(socket.next().await.unwrap().unwrap().to_text().unwrap()).unwrap();
    assert_eq!(frame, json!({"type":"view","view":view,"data":{"containers":{},"counts":{}}}));

    socket.send(Message::Text(r#"{"type":"visibility","visible":false}"#.into())).await.unwrap();
    socket.send(Message::Text(r#"{"type":"heartbeat"}"#.into())).await.unwrap();
    assert_eq!(socket.next().await.unwrap().unwrap().to_text().unwrap(), r#"{"type":"heartbeat"}"#);

    let response = api.clone().oneshot(Request::post("/v1/containers")
        .header("authorization", format!("Bearer {credential}"))
        .header("content-type", "application/json")
        .body(Body::from(json!({"at":at,"server":"Legion","name":"Blade","containers":{
            "equipment":{"size":13,"items":[
                {"slot":0,"name":"Fixture item","model":25,"code":"ITEM_FIXTURE","plus":0,"quantity":9007199254740993_u64},
                {"slot":1,"name":"Fixture item","model":25,"code":"ITEM_FIXTURE","plus":0,"quantity":1},
                {"slot":2,"name":"Fixture item","model":25,"code":"ITEM_FIXTURE","plus":0},
                {"slot":3,"name":"Fixture item","model":26,"code":"ITEM_OTHER","plus":0,"quantity":7},
                {"slot":4,"name":"Fixture item","model":25,"code":"ITEM_Fixture","plus":0,"quantity":6},
                {"slot":5,"name":"Fixture item","model":25,"code":"ITEM_FIXTURE","quantity":5},
                {"slot":6,"name":"Fixture item","quantity":2},
                {"slot":7,"name":"Fixture item","quantity":0}
            ]}
        }}).to_string())).unwrap()).await.unwrap();
    assert_eq!(response.status(), 204);
    assert!(tokio::time::timeout(Duration::from_millis(200), socket.next()).await.is_err());
    socket.send(Message::Text(r#"{"type":"visibility","visible":true}"#.into())).await.unwrap();
    let resumed: Value = serde_json::from_str(socket.next().await.unwrap().unwrap().to_text().unwrap()).unwrap();
    assert_eq!(resumed["type"], "roster");
    let update = tokio::time::timeout(Duration::from_secs(1), socket.next()).await.unwrap().unwrap().unwrap();
    let update: Value = serde_json::from_str(update.to_text().unwrap()).unwrap();
    let ordinary = api.clone().oneshot(Request::get("/api/characters/1/containers?carried_and_worn=true")
        .header("cookie", format!("sroster_session={viewer}"))
        .body(Body::empty()).unwrap()).await.unwrap();
    let ordinary: Value = serde_json::from_slice(&to_bytes(ordinary.into_body(), 32768).await.unwrap()).unwrap();
    assert!(ordinary.get("counts").is_none());
    let response = api.oneshot(Request::get("/api/characters/1/containers?carried_and_worn=true&include_counts=true")
        .header("cookie", format!("sroster_session={viewer}"))
        .body(Body::empty()).unwrap()).await.unwrap();
    let http: Value = serde_json::from_slice(&to_bytes(response.into_body(), 32768).await.unwrap()).unwrap();
    assert_eq!(update["data"], http);
    assert_eq!(http["containers"], ordinary["containers"]);
    assert_eq!(http["counts"]["equipment"]["groups"], json!([
        {"slots":[0,1,2],"quantity_total":"9007199254740994","unknown_quantity_places":1},
        {"slots":[3],"quantity_total":"7","unknown_quantity_places":0},
        {"slots":[4],"quantity_total":"6","unknown_quantity_places":0},
        {"slots":[5],"quantity_total":"5","unknown_quantity_places":0},
        {"slots":[6],"quantity_total":"2","unknown_quantity_places":0},
        {"slots":[7],"quantity_total":"0","unknown_quantity_places":0}
    ]));
    socket.send(subscribe(json!([]))).await.unwrap();
    socket.send(Message::Text(r#"{"type":"heartbeat"}"#.into())).await.unwrap();
    assert_eq!(socket.next().await.unwrap().unwrap().to_text().unwrap(), r#"{"type":"heartbeat"}"#);
    let _ = app.view_changes.send(crate::live::Change::Containers(1));
    assert!(tokio::time::timeout(Duration::from_millis(150), socket.next()).await.is_err());
    socket.send(subscribe(json!([view]))).await.unwrap();
    let resubscribed: Value = serde_json::from_str(socket.next().await.unwrap().unwrap().to_text().unwrap()).unwrap();
    assert_eq!(resubscribed["data"], http);

    app.db(|db| { db.execute("DELETE FROM sroster_friendgrant", [])?; Ok(()) }).await.unwrap();
    app.notify();
    let roster: Value = serde_json::from_str(socket.next().await.unwrap().unwrap().to_text().unwrap()).unwrap();
    assert_eq!(roster["access_changed"], true);
    let revoked: Value = serde_json::from_str(socket.next().await.unwrap().unwrap().to_text().unwrap()).unwrap();
    assert_eq!(revoked, json!({"type":"view","view":view,"data":null}));
    server.abort();
}

#[tokio::test]
async fn character_detail_socket_uses_the_same_report_and_access_as_http() {
    use serde_json::json;
    let (_temp, app, viewer) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let at = chrono::Utc::now().timestamp() - 1;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let api = router(app.clone());
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut request = format!("ws://{addr}/api/live").into_client_request().unwrap();
    request.headers_mut().insert("origin", "http://localhost:8000".parse().unwrap());
    request.headers_mut().insert("cookie", format!("sroster_session={viewer}").parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    async fn next_frame<S>(socket: &mut S, kind: &str) -> Value
    where S: futures_util::Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin {
        tokio::time::timeout(Duration::from_secs(2), async {
            while let Some(message) = socket.next().await {
                if let Message::Text(text) = message.unwrap() {
                    let data: Value = serde_json::from_str(text.as_str()).unwrap();
                    if data["type"] == kind {
                        return data;
                    }
                }
            }
            panic!("waiting for {kind}");
        }).await.unwrap()
    }
    let http = async || {
        let response = api.clone().oneshot(Request::get("/api/characters/1")
            .header("cookie", format!("sroster_session={viewer}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        let status = response.status();
        let data = serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 32768).await.unwrap()).unwrap();
        (status, data)
    };
    let roster = next_frame(&mut socket, "roster").await;
    assert!(roster["view_topics"].as_array().unwrap().contains(&json!("character")));
    assert_eq!(roster["data"]["members"][0]["reported_at"], at - 1);
    let view = json!({"topic":"character","character":1});
    socket.send(Message::Text(json!({"type":"subscribe","views":[view]}).to_string().into())).await.unwrap();
    let first = next_frame(&mut socket, "view").await;
    assert_eq!(first["view"], view);
    assert_eq!(first["data"], http().await.1);
    assert_eq!(first["data"]["access"], "read");

    let new_report = json!({"version":1,"server":"Legion","name":"Blade","at":at,"level":115,"xp":0,"max_xp":200});
    let response = api.clone().oneshot(Request::post("/v1/report")
        .header("authorization", format!("Bearer {credential}"))
        .header("content-type", "application/json")
        .body(Body::from(new_report.to_string())).unwrap()).await.unwrap();
    assert_eq!(response.status(), 204);
    let update = next_frame(&mut socket, "view").await;
    assert_eq!(update["data"], http().await.1);
    assert_eq!(update["data"]["character"]["reported_at"], at);
    assert_eq!(update["data"]["character"]["level"], 115);
    assert_eq!(update["data"]["character"]["xp_percent"], 0.0);

    app.db(|db| { db.execute("DELETE FROM sroster_friendgrant", [])?; Ok(()) }).await.unwrap();
    app.notify();
    assert_eq!(next_frame(&mut socket, "view").await, json!({"type":"view","view":view,"data":null}));
    assert_eq!(http().await.0, StatusCode::NOT_FOUND);
    server.abort();
}

#[tokio::test]
async fn console_unique_socket_updates_visible_reporters_and_matches_http() {
    use serde_json::json;
    use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

    async fn next_view(socket: &mut WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>) -> Value {
        tokio::time::timeout(Duration::from_secs(2), async {
            while let Some(Ok(message)) = socket.next().await {
                if let Message::Text(text) = message {
                    let frame: Value = serde_json::from_str(text.as_str()).unwrap();
                    if frame["type"] == "view" {
                        return frame;
                    }
                }
            }
            panic!("Console subscription closed");
        }).await.unwrap()
    }

    let (_temp, app, viewer) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let at = chrono::Utc::now().timestamp() - 5;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at])?;
        db.execute("INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES(2,'Bard','Legion',1,1,CURRENT_TIMESTAMP,?1,'{}','[]'),
                  (3,'Pilot','Legion',1,1,CURRENT_TIMESTAMP,?1,'{}','[]')", [at])?;
        db.execute("INSERT INTO sroster_friendgrant(access,character_id,grantee_id) VALUES('read',2,2)", [])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
    request.headers_mut().insert("origin", app.origin.parse().unwrap());
    request.headers_mut().insert("cookie", format!("sroster_session={viewer}").parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    let initial: Value = serde_json::from_str(socket.next().await.unwrap().unwrap().to_text().unwrap()).unwrap();
    assert!(initial["view_topics"].as_array().unwrap().contains(&json!("console_uniques")));
    let fleet = json!({"topic":"console_uniques","character":null});
    let bard = json!({"topic":"console_uniques","character":2});
    let frame = |view: &Value, data: Value| json!({"type":"view","view":view,"data":data});
    let empty = || json!({"announcements":[]});
    socket.send(Message::Text(json!({"type":"subscribe","views":[fleet,bard]}).to_string().into())).await.unwrap();
    assert_eq!(next_view(&mut socket).await, frame(&fleet, empty()));
    assert_eq!(next_view(&mut socket).await, frame(&bard, empty()));

    let publish = async |name: &str, event: &Value| {
        let batch = json!({"at":at,"server":"Legion","name":name,"events":[event]});
        let response = api.clone().oneshot(Request::post("/v1/events")
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(batch.to_string())).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
    };
    let http = async |suffix: &str| {
        let response = api.clone().oneshot(Request::get(format!("/api/console/uniques{suffix}"))
            .header("cookie", format!("sroster_session={viewer}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap()
    };
    let event = |seconds| json!({"id":uuid::Uuid::new_v4(),"at":at+seconds,"kind":"unique","label":"Tiger Girl"});
    publish("Blade", &event(0_i64)).await;
    let blade_only = http("").await;
    assert_eq!(next_view(&mut socket).await, frame(&fleet, blade_only.clone()));
    assert_eq!(blade_only["announcements"][0]["reporters"], json!([{"id":1,"name":"Blade"}]));

    let bard_sighting = event(1);
    publish("Bard", &bard_sighting).await;
    let combined = http("").await;
    assert_eq!(combined["announcements"].as_array().unwrap().len(), 1);
    assert_eq!(combined["announcements"][0]["reporters"], json!([{"id":1,"name":"Blade"},{"id":2,"name":"Bard"}]));
    assert_eq!(next_view(&mut socket).await, frame(&fleet, combined));
    assert_eq!(next_view(&mut socket).await, frame(&bard, http("?character=2").await));

    publish("Bard", &bard_sighting).await;
    publish("Pilot", &event(1)).await;
    assert!(tokio::time::timeout(Duration::from_millis(150), socket.next()).await.is_err());
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE character_id=2", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    assert_eq!(next_view(&mut socket).await, frame(&fleet, blade_only));
    assert_eq!(next_view(&mut socket).await, frame(&bard, empty()));
    assert_eq!(http("?character=2").await, empty());
    server.abort();
}

#[tokio::test]
async fn live_inboxes_match_http_and_follow_reads_and_character_revocation() {
    use serde_json::json;
    use tokio::net::{TcpListener, TcpStream};
    use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};
    use uuid::Uuid;

    type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
    async fn next_view(socket: &mut Socket, topic: &str) -> Value {
        tokio::time::timeout(Duration::from_secs(2), async {
            while let Some(Ok(message)) = socket.next().await {
                if let Message::Text(text) = message {
                    let frame: Value = serde_json::from_str(text.as_str()).unwrap();
                    if frame["type"] == "view" {
                        assert_eq!(frame["view"], serde_json::json!({"topic":topic}));
                        return frame["data"].clone();
                    }
                }
            }
            panic!("dashboard socket closed");
        }).await.unwrap()
    }

    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let owner_digest = auth::digest(&owner);
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let at = chrono::Utc::now().timestamp();
    let note = Uuid::new_v4().to_string();
    let reminder = Uuid::new_v4().to_string();
    let fixture_ids = (note.clone(), reminder.clone());
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'owner-csrf',unixepoch()+600)", [owner_digest])?;
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at])?;
        db.execute("INSERT INTO alert_preferences(player,revision,in_app,shared,kinds)
            VALUES(2,1,1,1,'[\"death\"]')", [])?;
        db.execute("INSERT INTO notes VALUES(?1,2,'Private reminder','',0,'[]',1,?2)", params![fixture_ids.0, at])?;
        db.execute("INSERT INTO note_characters(note,character) VALUES(?1,1)", [&fixture_ids.0])?;
        db.execute("INSERT INTO note_reminders(note,id,kind,character,armed,armed_after)
            VALUES(?1,?2,'death',1,1,?3)", params![fixture_ids.0, fixture_ids.1, at])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let read = async |path: &str, viewer: &str| {
        let reply = api.clone().oneshot(Request::get(path)
            .header("cookie", format!("sroster_session={viewer}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(reply.status(), StatusCode::OK);
        serde_json::from_slice::<Value>(&to_bytes(reply.into_body(), 8192).await.unwrap()).unwrap()
    };
    let post = async |path: &str, body: Value| {
        api.clone().oneshot(Request::post(path)
            .header("cookie", format!("sroster_session={friend}"))
            .header("content-type", "application/json")
            .header("x-csrf-token", "fixture-csrf")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap().status()
    };
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let open = async || {
        let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
        request.headers_mut().insert("origin", app.origin.parse().unwrap());
        request.headers_mut().insert("cookie", format!("sroster_session={friend}").parse().unwrap());
        let (mut socket, _) = connect_async(request).await.unwrap();
        let first = socket.next().await.unwrap().unwrap();
        let roster: Value = serde_json::from_str(first.to_text().unwrap()).unwrap();
        for topic in ["alert_inbox", "reminder_inbox"] {
            assert!(roster["view_topics"].as_array().unwrap().contains(&json!(topic)));
        }
        let request = json!({"type":"subscribe","views":[{"topic":"alert_inbox"},{"topic":"reminder_inbox"}]});
        socket.send(Message::Text(request.to_string().into())).await.unwrap();
        assert_eq!(next_view(&mut socket,"alert_inbox").await, json!({"unread":0,"alerts":[]}));
        assert_eq!(next_view(&mut socket,"reminder_inbox").await, json!({"unread":0,"notifications":[]}));
        socket
    };
    let mut first = open().await;
    let mut second = open().await;
    assert_eq!(post("/api/alerts/test", json!({})).await, StatusCode::CREATED);
    let sample = read("/api/alerts", &friend).await;
    assert_eq!(sample["alerts"][0]["kind"], "test");
    assert_eq!(next_view(&mut first,"alert_inbox").await, sample);
    assert_eq!(next_view(&mut second,"alert_inbox").await, sample);
    assert_eq!(read("/api/alerts", &owner).await["alerts"], json!([]));

    let event = json!({"at":at,"server":"Legion","name":"Blade",
        "events":[{"id":Uuid::new_v4(),"at":at,"kind":"death"}]});
    let upload = api.clone().oneshot(Request::post("/v1/events")
        .header("authorization", format!("Bearer {credential}"))
        .header("content-type", "application/json")
        .body(Body::from(event.to_string())).unwrap()).await.unwrap();
    assert_eq!(upload.status(), StatusCode::NO_CONTENT);
    let alerts = read("/api/alerts", &friend).await;
    let reminders = read("/api/notifications", &friend).await;
    assert_eq!((alerts["unread"].as_i64(), reminders["unread"].as_i64()), (Some(2), Some(1)));
    for socket in [&mut first, &mut second] {
        assert_eq!(next_view(socket,"alert_inbox").await, alerts);
        assert_eq!(next_view(socket,"reminder_inbox").await, reminders);
    }
    assert_eq!(read("/api/notifications", &owner).await["notifications"], json!([]));
    assert_eq!(post("/api/alerts/read-all", json!({})).await, StatusCode::NO_CONTENT);
    assert_eq!(post("/api/notifications/read", json!({"note":note,"id":reminder})).await, StatusCode::NO_CONTENT);
    for socket in [&mut first, &mut second] {
        assert_eq!(next_view(socket,"alert_inbox").await["unread"], 0);
        assert_eq!(next_view(socket,"reminder_inbox").await["unread"], 0);
    }

    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    let after = read("/api/alerts", &friend).await;
    assert_eq!(after["alerts"].as_array().unwrap().len(), 1);
    assert_eq!(after["alerts"][0]["kind"], "test");
    for socket in [&mut first, &mut second] {
        assert_eq!(next_view(socket,"alert_inbox").await, after);
        assert_eq!(next_view(socket,"reminder_inbox").await, json!({"unread":0,"notifications":[]}));
    }
    server.abort();
}

#[tokio::test]
async fn publisher_identity_rotation_order_and_xp_rollover() {
    use serde_json::json;
    let (_tmp, app, token) = fixture().await;
    let services = router(app.clone());
    let install = Request::post("/api/installations")
        .header("cookie", format!("sroster_session={token}"))
        .header("content-type", "application/json")
        .header("x-csrf-token", "fixture-csrf")
        .body(Body::from(r#"{"name":"test publisher"}"#))
        .unwrap();
    let issued = services.clone().oneshot(install).await.unwrap();
    assert_eq!(issued.status(), 201);
    let issued: Value =
        serde_json::from_slice(&to_bytes(issued.into_body(), 1024).await.unwrap()).unwrap();
    let credential = issued["token"].as_str().unwrap().to_owned();
    let id = issued["id"].as_i64().unwrap();
    let at = chrono::Utc::now().timestamp() - 60;
    let send = |time: i64, level: i64, xp: i64| {
        Request::post("/v1/report").header("authorization",format!("Bearer {credential}"))
        .header("content-type","application/json").body(Body::from(json!({"at":time,"level":level,"xp":xp,"max_xp":100,
        "version":1,"server":"Legion","name":"Pilot","game_account_id":991,"botting":true,"hidden":"private fixture",
        "inventory":[{"slot":13,"name":"Potion","model":8,"quantity":1,"account":"private fixture",
        "facts":{"level":0,"max_stack":1000,"cash_item":false,"rare":false,"tag":"private fixture"}}]}).to_string())).unwrap()
    };
    assert_eq!(
        services
            .clone()
            .oneshot(send(at, 50, 80))
            .await
            .unwrap()
            .status(),
        204
    );
    assert_eq!(
        services
            .clone()
            .oneshot(send(at, 99, 0))
            .await
            .unwrap()
            .status(),
        204
    );
    assert_eq!(
        services
            .clone()
            .oneshot(send(at - 1, 50, 20))
            .await
            .unwrap()
            .status(),
        409
    );
    assert_eq!(
        services
            .clone()
            .oneshot(send(at + 60, 51, 15))
            .await
            .unwrap()
            .status(),
        204
    );
    let snapshot = app
        .db(move |db| super::roster::snapshot(db, &Default::default(), 2, at + 60))
        .await
        .unwrap();
    let pilot = snapshot["members"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["name"] == "Pilot")
        .unwrap();
    assert_eq!(pilot["xp_rate"], 35.0);
    assert_eq!(pilot["xp_per_hour"], 2100.0);
    assert_eq!(pilot["xp_percent"], 15.0);
    assert_eq!(pilot["level_eta_seconds"], 146.0);
    assert_eq!(pilot["botting_seconds"], 60);
    assert_eq!(pilot["inventory"][0]["facts"], json!({"level":0,"max_stack":1000,"cash_item":false,"rare":false}));
    let stale = app
        .db(move |db| super::roster::snapshot(db, &Default::default(), 2, at + 170))
        .await
        .unwrap();
    assert!(
        stale["members"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["name"] == "Pilot")
            .unwrap()["level_eta_seconds"]
            .is_null()
    );
    assert!(!pilot.to_string().contains("private fixture"));
    assert!(pilot.get("game_account_id").is_none());
    let revoke = Request::post(format!("/api/installations/{id}/revoke"))
        .header("cookie", format!("sroster_session={token}"))
        .header("x-csrf-token", "fixture-csrf")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        services.clone().oneshot(revoke).await.unwrap().status(),
        204
    );
    assert_eq!(
        services
            .oneshot(send(at + 61, 51, 17))
            .await
            .unwrap()
            .status(),
        401
    );
}

#[tokio::test]
async fn public_and_friend_shares_enforce_current_scope() {
    use serde_json::json;
    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let hash = auth::digest(&owner);
    let friend_code = uuid::Uuid::new_v4().simple().to_string();
    let code = friend_code.clone();
    app.db(move|db|{
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)",[hash])?;
        db.execute("UPDATE sroster_player SET friend_code=?1 WHERE id=2",[code])?;
        db.execute_batch(r#"DELETE FROM sroster_friendgrant;
            INSERT INTO sroster_gameaccount(id,number,server,owner_id) VALUES(3,77,'Legion',1);
            UPDATE sroster_character SET account_id=3,latest='{"level":114,"weapon":"Shield","zone":"Town","chat":"private fixture","inventory":[{"slot":13,"name":"Potion","model":8,"account":"private fixture","facts":{"rare":false}}]}' WHERE id=1;"#)?;
        Ok(())
    }).await.unwrap();
    let service = router(app.clone());
    let post_json = |url: &str, session: &str, body: Value| {
        Request::post(url)
            .header("cookie", format!("sroster_session={session}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    };
    let get = |url: &str, session: &str| {
        Request::get(url)
            .header("cookie", format!("sroster_session={session}"))
            .body(Body::empty())
            .unwrap()
    };
    let grant = |kind: &str, targets: Value, access: &str| json!({"friend_code":friend_code,"scope":kind,"access":access,"targets":targets});
    assert_eq!(
        service
            .clone()
            .oneshot(post_json(
                "/api/grants",
                &owner,
                grant("character", json!([1, 999]), "read")
            ))
            .await
            .unwrap()
            .status(),
        404
    );
    assert_eq!(
        service
            .clone()
            .oneshot(get("/api/characters/1", &friend))
            .await
            .unwrap()
            .status(),
        404
    );
    assert_eq!(
        service
            .clone()
            .oneshot(post_json(
                "/api/grants",
                &owner,
                grant("account", json!([3]), "play")
            ))
            .await
            .unwrap()
            .status(),
        204
    );
    app.db(|db|{db.execute_batch("INSERT INTO sroster_character(name,server,owner_id,installation_id,account_id,received_at,reported_at,latest,xp_samples)
        VALUES('Future','Legion',1,1,3,CURRENT_TIMESTAMP,unixepoch(),'{}','[]');")?;Ok(())}).await.unwrap();
    let detail = service
        .clone()
        .oneshot(get("/api/characters/2", &friend))
        .await
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&to_bytes(detail.into_body(), 10000).await.unwrap())
            .unwrap()["access"],
        "play"
    );
    assert_eq!(
        service
            .clone()
            .oneshot(get("/api/characters/1/links", &friend))
            .await
            .unwrap()
            .status(),
        404
    );
    let issued = service
        .clone()
        .oneshot(post_json(
            "/api/characters/1/links",
            &owner,
            json!({"label":"Friend","sections":["inventory"]}),
        ))
        .await
        .unwrap();
    assert_eq!(issued.status(), 201);
    let link: Value =
        serde_json::from_slice(&to_bytes(issued.into_body(), 4096).await.unwrap()).unwrap();
    let token = link["url"].as_str().unwrap().split_once('#').unwrap().1;
    let profile = || {
        Request::get("/api/public/profile")
            .header("authorization", format!("Bearer {token}"))
            .body(Body::empty())
            .unwrap()
    };
    let response = service.clone().oneshot(profile()).await.unwrap();
    assert_eq!(response.status(), 200);
    let body: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
    assert_eq!(body["sections"].as_object().unwrap().len(), 1);
    assert_eq!(
        body["sections"]["inventory"],
        json!([{"slot":13,"name":"Potion"}])
    );
    assert!(!body.to_string().contains("private fixture"));
    let revoke = format!("/api/links/{}/revoke", link["id"]);
    assert_eq!(
        service
            .clone()
            .oneshot(post_json(&revoke, &friend, json!({})))
            .await
            .unwrap()
            .status(),
        404
    );
    assert_eq!(
        service
            .clone()
            .oneshot(post_json(&revoke, &owner, json!({})))
            .await
            .unwrap()
            .status(),
        204
    );
    assert_eq!(service.oneshot(profile()).await.unwrap().status(), 404);
}

#[tokio::test]
async fn commands_require_current_gameplay_scope_and_exact_publisher_target() {
    use serde_json::json;
    let (_temp, app, friend) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let hash = auth::digest(&credential);
    app.db(move|db|{db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1",[hash])?;
         db.execute_batch("INSERT INTO sroster_character(name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES('Bard','Legion',1,1,CURRENT_TIMESTAMP,unixepoch(),'{}','[]');
            UPDATE sroster_character SET latest=json_set(latest,'$.bot_controls',json('true')) WHERE id=1;")?;Ok(())}).await.unwrap();
    let service = router(app.clone());
    let change = |access: &'static str| {
        app.db(move |db| {
            db.execute(
                "UPDATE sroster_friendgrant SET access=?1 WHERE grantee_id=2",
                [access],
            )?;
            Ok(())
        })
    };
    let key = uuid::Uuid::new_v4();
    let queue = |k: uuid::Uuid| {
        Request::post("/api/characters/1/commands")
            .header("cookie", format!("sroster_session={friend}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(
                json!({"action":"stop_bot","request_id":k}).to_string(),
            ))
            .unwrap()
    };
    let plugin = |path: &str, name: &str| {
        Request::post(path)
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(
                json!({"server":"Legion","name":name,"success":true}).to_string(),
            ))
            .unwrap()
    };
    let poll_login = |game_session: &str| {
        Request::post("/v1/commands/next")
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(json!({"server":"Legion","name":"Blade","game_session":game_session}).to_string()))
            .unwrap()
    };
    let dispatch = |path: &str, name: &str, game_session: &str| {
        Request::post(path)
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(json!({"server":"Legion","name":name,"game_session":game_session,
                                  "authorize_dispatch":true}).to_string()))
            .unwrap()
    };
    let bind = |character: i64, session: &str| {
        let session = session.to_owned();
        app.db(move |db| {
            let account = db.query_row("SELECT account_id FROM sroster_character WHERE id=?1", [character], |row| row.get(0))?;
            crate::social::bind_report(db, character, 1, account, None, Some(&session))
        })
    };
    async fn json_response(response: axum::response::Response) -> Value {
        serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap()
    }
    assert_eq!(
        service.clone().oneshot(queue(key)).await.unwrap().status(),
        404
    );
    change("play").await.unwrap();
    assert_eq!(
        service.clone().oneshot(queue(key)).await.unwrap().status(),
        202
    );
    change("read").await.unwrap();
    assert!(
        json_response(
            service
                .clone()
                .oneshot(plugin("/v1/commands/next", "Blade"))
                .await
                .unwrap()
        )
        .await["command"]
            .is_null()
    );
    change("play").await.unwrap();
    let newer = uuid::Uuid::new_v4();
    let id =
        json_response(service.clone().oneshot(queue(newer)).await.unwrap()).await["id"].clone();
    assert_eq!(
        json_response(service.clone().oneshot(queue(newer)).await.unwrap()).await["id"],
        id
    );
    assert!(
        json_response(
            service
                .clone()
                .oneshot(plugin("/v1/commands/next", "Bard"))
                .await
                .unwrap()
        )
        .await["command"]
            .is_null()
    );
    let old_login = "a".repeat(32);
    let new_login = "b".repeat(32);
    assert_eq!(service.clone().oneshot(poll_login(&new_login)).await.unwrap().status(), 409);
    bind(1, &old_login).await.unwrap();
    let queued_key = uuid::Uuid::new_v4();
    let queued_for_old_login = json_response(service.clone().oneshot(queue(queued_key)).await.unwrap()).await["id"]
        .as_str().unwrap().to_owned();
    assert_eq!(service.clone().oneshot(poll_login(&new_login)).await.unwrap().status(), 409);
    bind(1, &new_login).await.unwrap();
    assert_eq!(service.clone().oneshot(poll_login("invalid")).await.unwrap().status(), 400);
    assert_eq!(service.clone().oneshot(poll_login(&old_login)).await.unwrap().status(), 409);
    let claim = json_response(service.clone().oneshot(poll_login(&new_login)).await.unwrap()).await;
    assert_eq!(claim["command"]["id"], id);
    assert_eq!(claim["command"]["name"], "Blade");
    assert!(
        json_response(
            service
                .clone()
                .oneshot(plugin("/v1/commands/next", "Blade"))
                .await
                .unwrap()
        )
        .await["command"]
            .is_null()
    );
    let retired = queued_for_old_login.clone();
    let (status, login) = app.db(move |db| Ok(db.query_row(
        "SELECT g.status,a.game_session FROM gameplay_commands g JOIN command_accounts a ON a.command=g.id WHERE g.id=?1",
        [retired], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
    )?)).await.unwrap();
    assert_eq!((status.as_str(), login.as_str()), ("cancelled", old_login.as_str()));
    assert_eq!(json_response(service.clone().oneshot(queue(queued_key)).await.unwrap()).await["id"], queued_for_old_login);
    let ack = format!("/v1/commands/{}/ack", id.as_str().unwrap());
    assert_eq!(
        service
            .clone()
            .oneshot(plugin(&ack, "Bard"))
            .await
            .unwrap()
            .status(),
        404
    );
    for _ in 0..2 {
        assert_eq!(
            service
                .clone()
                .oneshot(plugin(&ack, "Blade"))
                .await
                .unwrap()
                .status(),
            204
        );
    }

    let stop = uuid::Uuid::new_v4();
    let queued = json_response(service.clone().oneshot(queue(stop)).await.unwrap()).await;
    let command = queued["id"].as_str().unwrap();
    let authorize = format!("/v1/commands/{command}/authorize");
    let ack = format!("/v1/commands/{command}/ack");
    let claim_path = "/v1/commands/next";
    let claim = json_response(service.clone().oneshot(dispatch(claim_path, "Blade", &new_login)).await.unwrap()).await;
    assert_eq!(claim["command"]["id"], command);
    assert_eq!(claim["command"]["authorize_dispatch"], true);
    assert_eq!(service.clone().oneshot(plugin(&ack, "Blade")).await.unwrap().status(), 404);
    bind(2, &old_login).await.unwrap();
    assert_eq!(service.clone().oneshot(dispatch(&authorize, "Bard", &old_login)).await.unwrap().status(), 404);
    assert_eq!(service.clone().oneshot(dispatch(&authorize, "Blade", &old_login)).await.unwrap().status(), 409);

    change("read").await.unwrap();
    assert_eq!(service.clone().oneshot(dispatch(&authorize, "Blade", &new_login)).await.unwrap().status(), 403);
    let status = app.db({
        let command = command.to_owned();
        move |db| Ok(db.query_row("SELECT status FROM gameplay_commands WHERE id=?1", [&command], |row| row.get::<_, String>(0))?)
    }).await.unwrap();
    assert_eq!(status, "cancelled");
    change("play").await.unwrap();
    assert_eq!(service.clone().oneshot(dispatch(&authorize, "Blade", &new_login)).await.unwrap().status(), 404);
    assert_eq!(service.clone().oneshot(plugin(&ack, "Blade")).await.unwrap().status(), 404);

    let queued = json_response(service.clone().oneshot(queue(uuid::Uuid::new_v4())).await.unwrap()).await;
    let command = queued["id"].as_str().unwrap();
    let authorize = format!("/v1/commands/{command}/authorize");
    let ack = format!("/v1/commands/{command}/ack");
    let claim = json_response(service.clone().oneshot(dispatch(claim_path, "Blade", &new_login)).await.unwrap()).await;
    assert_eq!(claim["command"]["id"], command);
    assert_eq!(service.clone().oneshot(dispatch(&authorize, "Blade", &new_login)).await.unwrap().status(), 204);
    assert_eq!(service.clone().oneshot(dispatch(&authorize, "Blade", &new_login)).await.unwrap().status(), 404);
    assert_eq!(service.clone().oneshot(plugin(&ack, "Blade")).await.unwrap().status(), 204);

    let queued = json_response(service.clone().oneshot(queue(uuid::Uuid::new_v4())).await.unwrap()).await;
    let command = queued["id"].as_str().unwrap();
    let authorize = format!("/v1/commands/{command}/authorize");
    let claim = json_response(service.clone().oneshot(dispatch(claim_path, "Blade", &new_login)).await.unwrap()).await;
    assert_eq!(claim["command"]["id"], command);
    let relog = "c".repeat(32);
    bind(1, &relog).await.unwrap();
    assert_eq!(service.clone().oneshot(dispatch(&authorize, "Blade", &new_login)).await.unwrap().status(), 409);
    assert_eq!(service.oneshot(dispatch(&authorize, "Blade", &relog)).await.unwrap().status(), 404);
}

#[tokio::test]
async fn optional_native_measurements_are_validated_and_follow_private_roster_access() {
    use serde_json::json;

    let (_tmp, app, friend) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let credential_hash = auth::digest(&credential);
    let public = auth::random();
    let link_hash = auth::digest(&public);
    app.db(move |db| {
        db.execute(
            "UPDATE sroster_installation SET credential_digest=?1 WHERE id=1",
            [credential_hash],
        )?;
        db.execute(
            r#"INSERT INTO sroster_publiclink(character_id,digest,label,sections,created_at)
            VALUES(1,?1,'Guest','["equipment","location","inventory","activity"]',CURRENT_TIMESTAMP)"#,
            [link_hash],
        )?;
        Ok(())
    })
    .await
    .unwrap();

    let api = router(app.clone());
    let at = chrono::Utc::now().timestamp() + 1;
    let publish = async |offset: i64, goods: Option<Value>, gold_per_loop: Option<Value>, native_sp: Option<Value>| {
        let mut frame = json!({"version":1,"server":"Legion","name":"Blade","level":114,"at":at+offset,"sp":42});
        if let Some(goods) = goods {
            frame["job_goods"] = goods;
        }
        if let Some(gold_per_loop) = gold_per_loop {
            frame["gold_per_loop"] = gold_per_loop;
        }
        if let Some(native_sp) = native_sp {
            frame["native_sp"] = native_sp;
        }
        api.clone()
            .oneshot(
                Request::post("/v1/report")
                    .header("authorization", format!("Bearer {credential}"))
                    .header("content-type", "application/json")
                    .body(Body::from(frame.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap()
            .status()
    };
    let read = async |path: &str| {
        let reply = api.clone()
            .oneshot(Request::get(path)
                .header("cookie", format!("sroster_session={friend}"))
                .body(Body::empty()).unwrap())
            .await.unwrap();
        assert_eq!(reply.status(), StatusCode::OK);
        serde_json::from_slice::<Value>(&to_bytes(reply.into_body(), 8192).await.unwrap()).unwrap()
    };

    let reported_goods = json!({"pouch_units":0,"transport_units":37,"private_item":"silk"});
    let mut reported_sp = json!({"per_minute":0,"per_hour":12.5,"gained":-5});
    let native_sp = reported_sp.clone();
    reported_sp["unlisted"] = json!("ignored");
    assert_eq!(publish(0, Some(reported_goods), Some(json!(731)), Some(reported_sp)).await, StatusCode::NO_CONTENT);
    let both = json!({"pouch_units":0,"transport_units":37});
    let party = read("/api/party").await;
    let detail = read("/api/characters/1").await;
    assert_eq!(party["members"][0]["job_goods"], both);
    assert_eq!(party["members"][0]["gold_per_loop"], 731);
    assert_eq!(party["members"][0]["native_sp"], native_sp);
    assert_eq!(detail["character"]["job_goods"], both);
    assert_eq!(detail["character"]["gold_per_loop"], 731);
    assert_eq!(detail["character"]["native_sp"], native_sp);
    assert_eq!(detail["character"]["sp"], 42);

    let shared = api.clone()
        .oneshot(Request::get("/api/public/profile")
            .header("authorization", format!("Bearer {public}"))
            .body(Body::empty()).unwrap())
        .await.unwrap();
    assert_eq!(shared.status(), StatusCode::OK);
    let projection: Value = serde_json::from_slice(&to_bytes(shared.into_body(), 8192).await.unwrap()).unwrap();
    assert!(!projection.to_string().contains("job_goods"));
    assert!(!projection.to_string().contains("gold_per_loop"));
    assert!(!projection.to_string().contains("native_sp"));

    let partial_goods = json!({"pouch_units":-1,"transport_units":0});
    let partial_sp = json!({"per_minute":true,"per_hour":9_007_199_254_740_992_u64,"gained":0});
    assert_eq!(publish(1, Some(partial_goods), Some(json!(0)), Some(partial_sp)).await, StatusCode::NO_CONTENT);
    let measured_zero = read("/api/party").await;
    assert_eq!(measured_zero["members"][0]["job_goods"], json!({"transport_units":0}));
    assert_eq!(measured_zero["members"][0]["gold_per_loop"], 0);
    assert_eq!(measured_zero["members"][0]["native_sp"], json!({"gained":0}));
    assert_eq!(publish(2, None, None, None).await, StatusCode::NO_CONTENT);
    let unknown = read("/api/party").await;
    assert!(unknown["members"][0].get("job_goods").is_none());
    assert!(unknown["members"][0].get("gold_per_loop").is_none());
    assert!(unknown["members"][0].get("native_sp").is_none());
    let invalid_goods = json!({"pouch_units":true,"transport_units":9_007_199_254_740_992_u64});
    let invalid_sp = json!({"per_minute":null,"per_hour":"8.5","gained":-9_007_199_254_740_992_i64});
    assert_eq!(publish(3, Some(invalid_goods), Some(json!(false)), Some(invalid_sp)).await, StatusCode::NO_CONTENT);
    let invalid = read("/api/party").await;
    assert!(invalid["members"][0].get("job_goods").is_none());
    assert!(invalid["members"][0].get("gold_per_loop").is_none());
    assert!(invalid["members"][0].get("native_sp").is_none());
    for (offset, value) in [
        (4, json!(0.5)),
        (5, json!("8")),
        (6, json!(-9_007_199_254_740_992_i64)),
        (7, json!(9_007_199_254_740_992_i64)),
    ] {
        assert_eq!(publish(offset, None, Some(value), None).await, StatusCode::NO_CONTENT);
        assert!(read("/api/characters/1").await["character"].get("gold_per_loop").is_none());
    }
    assert_eq!(publish(8, Some(both), Some(json!(-250)), Some(native_sp)).await, StatusCode::NO_CONTENT);
    assert_eq!(read("/api/characters/1").await["character"]["gold_per_loop"], -250);
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(read("/api/party").await["members"], json!([]));
}

#[tokio::test]
async fn private_containers_bind_to_the_character_report_and_current_grant() {
    use serde_json::json;
    let (_temp, app, friend) = fixture().await;
    let api = router(app.clone());
    let credential = format!("sroster_{}", auth::random());
    let hash = auth::digest(&credential);
    let at = chrono::Utc::now().timestamp();
    app.db(move |db| {
        db.execute(
            "UPDATE sroster_installation SET credential_digest=?1 WHERE id=1",
            [hash],
        )?;
        db.execute(
            "UPDATE sroster_character SET reported_at=?1 WHERE id=1",
            [at],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    let publish = |time: i64, containers: Value| {
        Request::post("/v1/containers")
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(
                json!({"at":time,"name":"Blade","server":"Legion","containers":containers})
                    .to_string(),
            ))
            .unwrap()
    };
    let read = || {
        Request::get("/api/characters/1/containers")
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty())
            .unwrap()
    };
    let snapshots = json!({"equipment":{"size":13,"items":[{"slot":6,"name":"Dao","model":4108,"plus":10,"hidden":"private",
                       "facts":{"level":72,"max_stack":1,"cash_item":false,"rare":true,"hidden":"private",
                                "base_stats":{"physical_attack":[15,18],"attack_distance":[0.6,0.6],
                                    "block_rate":[20,10],"private_tag":[1,2],"critical":[0,0]}}},
                       {"slot":7,"name":"Unidentified","facts":{"level":50}}]},
                   "storage":{"size":32,"items":[]},"pickup_pet":null});
    assert_eq!(
        api.clone()
            .oneshot(publish(at - 1, snapshots.clone()))
            .await
            .unwrap()
            .status(),
        409
    );
    assert_eq!(
        api.clone()
            .oneshot(publish(at, snapshots.clone()))
            .await
            .unwrap()
            .status(),
        204
    );
    assert_eq!(
        api.clone()
            .oneshot(publish(at, json!({"equipment":null})))
            .await
            .unwrap()
            .status(),
        204
    );
    assert_eq!(
        api.clone()
            .oneshot(publish(
                at,
                json!({"guild":{"size":1,"items":[{"slot":1,"name":"invalid"}]}})
            ))
            .await
            .unwrap()
            .status(),
        400
    );
    assert_eq!(
        api.clone()
            .oneshot(publish(at, json!({"chat":{"size":1,"items":[]}})))
            .await
            .unwrap()
            .status(),
        400
    );
    let reply = api.clone().oneshot(read()).await.unwrap();
    assert_eq!(reply.status(), 200);
    let result: Value =
        serde_json::from_slice(&to_bytes(reply.into_body(), 8192).await.unwrap()).unwrap();
    assert!(!result.to_string().contains("private"));
    assert_eq!(
        result["containers"]["equipment"]["contents"]["items"][0]["model"],
        4108
    );
    assert_eq!(
        result["containers"]["equipment"]["contents"]["items"][0]["slot"],
        6
    );
    assert_eq!(result["containers"]["equipment"]["contents"]["items"][0]["facts"],
        json!({"level":72,"max_stack":1,"cash_item":false,"rare":true,
            "base_stats":{"physical_attack":[15.0,18.0],"attack_distance":[0.6,0.6]}}));
    assert!(result["containers"]["equipment"]["contents"]["items"][1].get("facts").is_none());
    assert_eq!(
        result["containers"]["storage"]["contents"]["items"],
        json!([])
    );
    assert!(result["containers"]["pickup_pet"]["contents"].is_null());
    for (delta, stock, expected_change) in [
        (1, json!({"size":32,"items":[]}), at),
        (
            2,
            json!({"size":32,"items":[{"slot":2,"name":"Potion"},{"slot":1,"name":"Arrow"}]}),
            at + 2,
        ),
        (
            3,
            json!({"size":32,"items":[{"slot":1,"name":"Arrow"},{"slot":2,"name":"Potion"}]}),
            at + 2,
        ),
    ] {
        app.db(move |db| {
            db.execute(
                "UPDATE sroster_character SET reported_at=?1 WHERE id=1",
                [at + delta],
            )?;
            Ok(())
        })
        .await
        .unwrap();
        assert_eq!(
            api.clone()
                .oneshot(publish(at + delta, json!({"storage": stock})))
                .await
                .unwrap()
                .status(),
            204
        );
        let reply = api.clone().oneshot(read()).await.unwrap();
        let result: Value =
            serde_json::from_slice(&to_bytes(reply.into_body(), 8192).await.unwrap()).unwrap();
        assert_eq!(result["containers"]["storage"]["at"], at + delta);
        assert_eq!(
            result["containers"]["storage"]["changed_at"],
            expected_change
        );
    }
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(api.clone().oneshot(read()).await.unwrap().status(), 404);
    app.db(|db| {
        db.execute(
            "UPDATE sroster_installation SET revoked_at=CURRENT_TIMESTAMP",
            [],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(
        api.oneshot(publish(at, snapshots)).await.unwrap().status(),
        401
    );
}

#[tokio::test]
async fn item_search_filters_current_visibility_unicode_names_sources_and_pages() {
    use serde_json::json;
    let (_temp, app, friend) = fixture().await;
    app.db(|db| {
        let bag: Vec<_> = (13..65)
            .map(|i| json!({"slot":i,"name":"Élixir HP","quantity":30}))
            .collect();
        db.execute(
            "UPDATE sroster_character SET latest=?1 WHERE id=1",
            [json!({"inventory":bag}).to_string()],
        )?;
        db.execute(
            "INSERT INTO inventory_containers(character,kind,installation,account,at,contents) VALUES (1,'storage',1,NULL,unixepoch(),?1)",
            [json!({"size":3,"items":[{"slot":1,"name":"Élixir MP","quantity":8}]}).to_string()],
        )?;
        db.execute("INSERT INTO inventory_containers(character,kind,installation,account,at,contents) VALUES(1,'pickup_pet',1,NULL,unixepoch(),?1)",
            [json!({"size":4,"items":[{"slot":0,"name":"HP Recovery Potion","quantity":11}]}).to_string()])?;
        db.execute_batch("INSERT INTO character_stalls(character,installation,account,at,received,open) VALUES(1,1,NULL,unixepoch(),unixepoch(),1);
            INSERT INTO stall_items(character,slot,name,search_name,category,quantity,unit_gold) VALUES(1,7,'HP Recovery Potion','hp recovery potion','other',3,9);
            INSERT INTO inventory_containers(character,kind,installation,account,at,contents) VALUES(1,'equipment',1,NULL,unixepoch(),
                '{\"items\":[{\"slot\":0,\"name\":\"Antique Ring\"}]}');")?;
        Ok(())
    })
    .await
    .unwrap();
    let api = router(app.clone());
    let get = |path: &str| {
        Request::get(path)
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty())
            .unwrap()
    };
    for (query, count, next) in [
        ("q=%C3%A9lixir", 50, Some(50)),
        ("q=%C3%A9lixir&offset=50", 3, None),
        ("source=storage&q=MP", 1, None),
        ("q=potion%20HP", 2, None),
        ("source=on_character&q=potion%20HP", 1, None),
        ("source=stall&q=Recovery", 1, None),
        ("source=equipment&q=ring", 1, None),
        ("q=absent", 0, None),
    ] {
        let response = api
            .clone()
            .oneshot(get(&format!("/api/items?{query}")))
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        let value: Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 50000).await.unwrap()).unwrap();
        assert_eq!(value["items"].as_array().unwrap().len(), count);
        assert_eq!(value["next_offset"].as_u64(), next);
        let (places, total, unknown) = match query {
            "source=storage&q=MP" => (1, "8", 0),
            "q=potion%20HP" => (2, "14", 0),
            "source=on_character&q=potion%20HP" => (1, "11", 0),
            "source=stall&q=Recovery" => {
                assert_eq!(value["items"][0]["source"], "stall");
                assert_eq!(value["items"][0]["item"]["unit_gold"], 9);
                (1, "3", 0)
            }
            "source=equipment&q=ring" => (1, "0", 1),
            "q=absent" => (0, "0", 0),
            _ => (53, "1568", 0),
        };
        assert_eq!(value["places"], places);
        assert_eq!(value["quantity_total"], total);
        assert_eq!(value["unknown_quantity_places"], unknown);
    }
    assert_eq!(
        api.clone()
            .oneshot(get("/api/items?source=unknown"))
            .await
            .unwrap()
            .status(),
        400
    );
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        Ok(())
    })
    .await
    .unwrap();
    let reply = api.oneshot(get("/api/items")).await.unwrap();
    let value: Value =
        serde_json::from_slice(&to_bytes(reply.into_body(), 2000).await.unwrap()).unwrap();
    assert_eq!(value["items"], json!([]));
}

#[tokio::test]
async fn roster_xp_rate_retains_the_time_window_at_one_report_per_second() {
    use crate::telemetry::{self, Report};
    use serde_json::json;

    let (_temp, app, friend) = fixture().await;
    let newest = chrono::Utc::now().timestamp() - 1;
    let oldest = newest - 331;
    app.db(move |db| {
        for offset in 0..=331 {
            let at = oldest + offset;
            let xp = match offset {
                0 => 0,
                1..=9 => 50,
                _ => 100,
            };
            let report: Report = serde_json::from_value(json!({
                "version": 1, "server": "Legion", "name": "Fast reporter",
                "at": at, "level": 30, "xp": xp, "max_xp": 1000,
            })).unwrap();
            assert!(telemetry::save(db, "test".into(), report, at)?);
            if matches!(offset, 59 | 60 | 330) {
                let (latest, samples): (String, String) = db.query_row(
                    "SELECT latest,xp_samples FROM sroster_character WHERE name='Fast reporter'", [],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )?;
                let latest: Value = serde_json::from_str(&latest).unwrap();
                let samples: Value = serde_json::from_str(&samples).unwrap();
                assert_eq!(samples[0][0], oldest);
                assert_eq!(latest["xp_rate"], match offset {
                    59 => Value::Null,
                    60 => json!(100.0),
                    _ => json!(100.0 * 60.0 / 330.0),
                });
            }
        }
        let samples: String = db.query_row(
            "SELECT xp_samples FROM sroster_character WHERE name='Fast reporter'", [],
            |row| row.get(0),
        )?;
        let samples: Value = serde_json::from_str(&samples).unwrap();
        assert_eq!(samples.as_array().unwrap().len(), 331);
        assert_eq!(samples[0][0], oldest + 1);
        db.execute("INSERT INTO sroster_friendgrant(access,character_id,grantee_id)
            SELECT 'read',id,2 FROM sroster_character WHERE name='Fast reporter'", [])?;
        Ok(())
    }).await.unwrap();

    let response = router(app).oneshot(Request::get("/api/party")
        .header("cookie", format!("sroster_session={friend}"))
        .body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(response.status(), 200);
    let body: Value = serde_json::from_slice(&to_bytes(response.into_body(), 32_768).await.unwrap()).unwrap();
    let reporter = body["members"].as_array().unwrap().iter()
        .find(|member| member["name"] == "Fast reporter").unwrap();
    assert_eq!(reporter["xp_rate"], 50.0 * 60.0 / 330.0);
}

#[tokio::test]
async fn roster_time_boundaries_and_identity_survive_the_receiver_migration() {
    use super::{
        roster::snapshot,
        telemetry::{self, Report},
    };
    use serde_json::json;
    let (_temp, app, _friend) = fixture().await;
    app.db(|db|{
        let now=chrono::Utc::now().timestamp();
        let submit=|db:&mut rusqlite::Connection,at:i64,received:i64,server:&str,xp:i64| {
            let report:Report=serde_json::from_value(json!({"version":1,"level":20,"name":"Twin","server":server,"at":at,"xp":xp,"max_xp":100})).unwrap();
            telemetry::save(db,"test".into(),report,received)
        };
        submit(db,now,now,"A",10)?;
        submit(db,now,now,"B",70)?;
        submit(db,now+60,now+60,"A",25)?;
        assert!(!submit(db,now+60,now+70,"A",90)?);
        let measurements = super::live_measurements::Measurements::default();
        let entries=|db:&rusqlite::Connection,t|->super::db::Result<Vec<Value>>{
            Ok(snapshot(db,&measurements,1,t)?["members"].as_array().unwrap().iter().filter(|v|v["name"]=="Twin").cloned().collect())
        };
        let twins=entries(db,now+150)?;
        assert_eq!(twins.len(),2);assert_ne!(twins[0]["id"],twins[1]["id"]);
        assert_eq!(twins[0]["xp_rate"],15.0);assert_eq!(twins[0]["online"],true);assert_eq!(twins[1]["online"],false);
        assert_eq!(entries(db,now+151)?[0]["online"],false);
        submit(db,now+160,now+160,"A",60)?;
        assert!(entries(db,now+160)?[0]["xp_rate"].is_null());
        assert_eq!(entries(db,now+86400)?.len(),2);
        assert_eq!(entries(db,now+86401)?.len(),1);
        assert!(entries(db,now+86561)?.is_empty());
        assert!(!snapshot(db,&measurements,2,now)?["members"].to_string().contains("Twin"));
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn unknown_oidc_callback_cannot_create_or_replace_a_session() {
    let (_tmp, app, known) = fixture().await;
    let api = router(app.clone());
    let response = api
        .oneshot(
            Request::get("/auth/callback?code=fixture&state=wrong")
                .header(
                    "cookie",
                    format!("sroster_session={known}; sroster_login={}", auth::random()),
                )
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 403);
    assert!(response.headers().get("set-cookie").is_none());
    let (sessions, profiles) = app
        .db(|db| {
            Ok((
                db.query_row("SELECT count(*) FROM web_sessions", [], |r| {
                    r.get::<_, i64>(0)
                })?,
                db.query_row("SELECT count(*) FROM sroster_player", [], |r| {
                    r.get::<_, i64>(0)
                })?,
            ))
        })
        .await
        .unwrap();
    assert_eq!((sessions, profiles), (1, 2));
}

#[tokio::test]
async fn notes_are_private_versioned_and_hide_revoked_character_links() {
    use serde_json::json;
    let (_temp, app, friend) = fixture().await;
    let other = auth::random();
    let hashed = auth::digest(&other);
    app.db(move |db| {
        db.execute(
            "INSERT INTO web_sessions VALUES (?1,1,'fixture-csrf',unixepoch()+120)",
            [hashed],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    let id = uuid::Uuid::new_v4();
    let path = format!("/api/notes/{id}");
    let write = |token: &str, body: Value| {
        Request::put(&path)
            .header("cookie", format!("sroster_session={token}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    };
    let read = |token: &str, path: &str| {
        Request::get(path)
            .header("cookie", format!("sroster_session={token}"))
            .body(Body::empty())
            .unwrap()
    };
    let delete = |token: &str, rev| {
        Request::delete(format!("{path}?revision={rev}"))
            .header("cookie", format!("sroster_session={token}"))
            .header("x-csrf-token", "fixture-csrf")
            .body(Body::empty())
            .unwrap()
    };
    let mark = |token: &str, csrf: &str, revision, done| {
        Request::patch(&path)
            .header("cookie", format!("sroster_session={token}"))
            .header("x-csrf-token", csrf)
            .header("content-type", "application/json")
            .body(Body::from(json!({"revision":revision,"done":done}).to_string()))
            .unwrap()
    };
    let todo = json!({"id":uuid::Uuid::new_v4(),"text":"Check shield","done":false});
    let reminder = uuid::Uuid::new_v4();
    let original = json!({"revision":0,"title":"Gear","body":"Bag notes","characters":[1],"todos":[todo],
        "reminders":[{"id":reminder,"kind":"time","threshold":253402300799_i64}]});
    let api = router(app.clone());
    let as_json = async |reply: axum::response::Response| -> Value {
        serde_json::from_slice(&to_bytes(reply.into_body(), 65536).await.unwrap()).unwrap()
    };
    app.db(|db| {
        db.execute(
            "UPDATE sroster_character SET received_at=datetime('now','-2 days') WHERE id=1",
            [],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    let targets = as_json(
        api.clone()
            .oneshot(read(&friend, "/api/notes/characters"))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(targets["characters"][0]["name"], "Blade");
    let reply = api
        .clone()
        .oneshot(write(&friend, original.clone()))
        .await
        .unwrap();
    assert_eq!(reply.status(), 201);
    let saved = as_json(reply).await;
    assert_eq!(saved["revision"], 1);
    assert_eq!(saved["characters"][0]["name"], "Blade");
    assert_eq!(
        api.clone()
            .oneshot(write(&friend, original.clone()))
            .await
            .unwrap()
            .status(),
        409
    );
    assert_eq!(
        api.clone()
            .oneshot(read(&other, &path))
            .await
            .unwrap()
            .status(),
        404
    );
    assert_eq!(
        api.clone()
            .oneshot(write(&other, original))
            .await
            .unwrap()
            .status(),
        404
    );
    let edit = json!({"revision":1,"title":"Gear","body":"Bag notes","characters":[1],"done":true,
        "todos":[{"id":todo["id"],"text":"Check shield","done":true}]});
    assert_eq!(
        api.clone()
            .oneshot(write(&friend, edit))
            .await
            .unwrap()
            .status(),
        200
    );
    let filtered = as_json(
        api.clone()
            .oneshot(read(&friend, "/api/notes?q=SHIELD&character=1&done=true"))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(filtered["notes"][0]["revision"], 2);
    assert_eq!(filtered["notes"][0]["todos"][0]["done"], true);
    let unlinked = "/api/notes?character=none&done=false";
    assert_eq!(
        api.clone().oneshot(mark(&friend, "wrong", 2, false)).await.unwrap().status(),
        403
    );
    assert_eq!(
        api.clone().oneshot(mark(&other, "fixture-csrf", 2, false)).await.unwrap().status(),
        404
    );
    let reply = api.clone().oneshot(mark(&friend, "fixture-csrf", 2, false)).await.unwrap();
    assert_eq!(reply.status(), 200);
    let reopened = as_json(reply).await;
    assert_eq!(reopened["revision"], 3);
    assert_eq!(reopened["done"], false);
    assert_eq!(reopened["body"], "Bag notes");
    assert_eq!(reopened["todos"][0]["done"], true);
    assert_eq!(reopened["characters"][0]["id"], 1);
    assert_eq!(reopened["reminders"][0]["id"], json!(reminder));
    assert_eq!(
        api.clone().oneshot(mark(&friend, "fixture-csrf", 2, true)).await.unwrap().status(),
        409
    );
    let same = as_json(api.clone().oneshot(mark(&friend, "fixture-csrf", 3, false)).await.unwrap()).await;
    assert_eq!(same["revision"], 3);
    let current = as_json(api.clone().oneshot(read(&friend, unlinked)).await.unwrap()).await;
    assert_eq!(current["notes"], json!([]));
    assert_eq!(
        api.clone()
            .oneshot(delete(&friend, 1))
            .await
            .unwrap()
            .status(),
        409
    );
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        Ok(())
    })
    .await
    .unwrap();
    let after = as_json(api.clone().oneshot(read(&friend, &path)).await.unwrap()).await;
    assert_eq!(after["characters"], json!([]));
    assert_eq!(after["body"], "Bag notes");
    let unlinked_result = as_json(api.clone().oneshot(read(&friend, unlinked)).await.unwrap()).await;
    assert_eq!(unlinked_result["notes"][0]["id"], json!(id));
    assert_eq!(unlinked_result["notes"][0]["characters"], json!([]));
    let targets = as_json(
        api.clone()
            .oneshot(read(&friend, "/api/notes/characters"))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(targets["characters"], json!([]));
    assert_eq!(
        api.clone()
            .oneshot(write(
                &friend,
                json!({"revision":3,"title":"Unlinked","characters":[1]})
            ))
            .await
            .unwrap()
            .status(),
        404
    );
    assert_eq!(
        api.clone()
            .oneshot(delete(&other, 3))
            .await
            .unwrap()
            .status(),
        404
    );
    assert_eq!(
        api.clone()
            .oneshot(delete(&friend, 3))
            .await
            .unwrap()
            .status(),
        204
    );
    assert_eq!(
        api.oneshot(read(&friend, &path)).await.unwrap().status(),
        404
    );
}

#[tokio::test]
async fn note_limits_accept_reference_lengths_and_protect_existing_long_bodies() {
    use serde_json::json;
    let (_temp, app, author) = fixture().await;
    let id = uuid::Uuid::new_v4();
    let path = format!("/api/notes/{id}");
    let api = router(app.clone());
    let save = async |revision, length| {
        let body = json!({"revision":revision,"title":"t".repeat(200),"body":"b".repeat(length),
            "todos":[{"id":uuid::Uuid::new_v4(),"text":"t".repeat(300)}]});
        api.clone().oneshot(Request::put(&path)
            .header("cookie", format!("sroster_session={author}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap().status()
    };
    assert_eq!(save(0, 5001).await, 400);
    assert_eq!(save(0, 5000).await, 201);
    app.db(move |db| {
        db.execute("UPDATE notes SET body=?2 WHERE id=?1", params![id.to_string(), "b".repeat(7000)])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(save(1, 7001).await, 400);
    assert_eq!(save(1, 7000).await, 200);
    assert_eq!(save(2, 6000).await, 200);
    assert_eq!(save(3, 6001).await, 400);
}

#[tokio::test]
async fn reminders_fire_once_at_boundaries_survive_restart_and_respect_revocation() {
    use super::reminders;
    use serde_json::json;
    let (temp, app, friend) = fixture().await;
    let note = uuid::Uuid::new_v4();
    let path = format!("/api/notes/{note}");
    let now = chrono::Utc::now().timestamp();
    let definitions:Vec<_>=[("time",None,Some(now+5)),("level",Some(1),Some(114)),("gold",Some(1),Some(200)),
        ("death",Some(1),None),("offline",Some(1),None),("bot_stop",Some(1),None)].into_iter()
        .map(|(kind,character,threshold)|json!({"id":uuid::Uuid::new_v4(),"kind":kind,"character":character,"threshold":threshold})).collect();
    let write = |rev| {
        Request::put(&path).header("cookie",format!("sroster_session={friend}")).header("x-csrf-token","fixture-csrf")
        .header("content-type","application/json").body(Body::from(json!({"revision":rev,"title":"Reminder check","characters":[1],"reminders":definitions}).to_string())).unwrap()
    };
    assert_eq!(
        router(app.clone())
            .oneshot(write(0))
            .await
            .unwrap()
            .status(),
        201
    );
    // Reopen the persisted database to exercise recovery with pending reminders.
    let app = App::new(temp.path().join("test.db"), "http://localhost:8000".into())
        .await
        .unwrap();
    app.db(move |db| {
        db.execute(
            "UPDATE sroster_character SET received_at=datetime(?1,'unixepoch') WHERE id=1",
            [now],
        )?;
        assert_eq!(reminders::tick(db, now + 4)?, 0);
        assert_eq!(reminders::tick(db, now + 5)?, 1);
        assert_eq!(reminders::tick(db, now + 6)?, 0);
        reminders::report(
            db,
            1,
            now + 10,
            &json!({"level":113,"gold":200,"dead":false}),
            true,
            false,
        )?;
        let count = |db: &rusqlite::Connection| {
            db.query_row(
                "SELECT count(*) FROM note_reminders WHERE fired IS NOT NULL",
                [],
                |r| r.get::<_, i64>(0),
            )
        };
        assert_eq!(count(db)?, 1);
        for at in [now + 20, now + 21] {
            reminders::report(
                db,
                1,
                at,
                &json!({"level":114,"gold":201,"dead":true}),
                true,
                false,
            )?;
        }
        assert_eq!(count(db)?, 4);
        reminders::bot_stopped(db, 1, now + 25)?;
        reminders::bot_stopped(db, 1, now + 26)?;
        assert_eq!(reminders::tick(db, now + 90)?, 0);
        db.execute("UPDATE sroster_installation SET revoked_at=CURRENT_TIMESTAMP WHERE id=1", [])?;
        assert_eq!(reminders::tick(db, now + 91)?, 0);
        db.execute("UPDATE sroster_installation SET revoked_at=NULL WHERE id=1", [])?;
        assert_eq!(reminders::tick(db, now + 91)?, 1);
        assert_eq!(count(db)?, 6);
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(
        router(app.clone())
            .oneshot(write(1))
            .await
            .unwrap()
            .status(),
        200
    );
    let notifications = || {
        Request::get("/api/notifications")
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty())
            .unwrap()
    };
    let as_json = async |reply: axum::response::Response| -> Value {
        serde_json::from_slice(&to_bytes(reply.into_body(), 10000).await.unwrap()).unwrap()
    };
    let read = |id: &Value| {
        Request::post("/api/notifications/read")
            .header("cookie", format!("sroster_session={friend}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(json!({"note":note,"id":id}).to_string()))
            .unwrap()
    };
    let delivered = as_json(router(app.clone()).oneshot(notifications()).await.unwrap()).await;
    assert_eq!(delivered["unread"], 6);
    let delivered = delivered["notifications"].as_array().unwrap();
    let offline = delivered
        .iter()
        .find(|entry| entry["kind"] == "offline")
        .unwrap();
    assert_eq!(offline["cause"], "report_timeout");
    assert!(delivered
        .iter()
        .filter(|entry| entry["kind"] != "offline")
        .all(|entry| entry["cause"].is_null()));
    assert_eq!(
        router(app.clone())
            .oneshot(read(&definitions[0]["id"]))
            .await
            .unwrap()
            .status(),
        204
    );
    assert_eq!(
        as_json(router(app.clone()).oneshot(notifications()).await.unwrap()).await["unread"],
        5
    );
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        Ok(())
    })
    .await
    .unwrap();
    let hidden = as_json(router(app.clone()).oneshot(notifications()).await.unwrap()).await;
    assert_eq!(hidden["unread"], 0);
    assert_eq!(hidden["notifications"].as_array().unwrap().len(), 1);
    assert_eq!(
        router(app)
            .oneshot(read(&definitions[1]["id"]))
            .await
            .unwrap()
            .status(),
        404
    );
}

#[tokio::test]
async fn native_disconnect_delivers_armed_notes_once_for_the_matching_report() {
    use serde_json::json;
    use uuid::Uuid;

    let (_tmp, app, friend) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let reported = chrono::Utc::now().timestamp() - 10;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
        db.execute(
            "UPDATE sroster_character SET reported_at=?1,received_at=datetime(?1,'unixepoch')",
            [reported],
        )?;
        Ok(())
    }).await.unwrap();

    let api = router(app.clone());
    let create = async |note: Uuid| {
        let body = json!({"revision":0,"title":"Connection check","characters":[1],"reminders":[
            {"id":Uuid::new_v4(),"kind":"offline","character":1,"threshold":null}
        ]});
        let response = api.clone().oneshot(Request::put(format!("/api/notes/{note}"))
            .header("cookie", format!("sroster_session={friend}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap();
        assert_eq!(response.status(), 201);
    };
    let disconnect = async |report_at: i64, event_at: i64, id: Uuid| {
        let body = json!({"server":"Legion","name":"Blade","at":report_at,"events":[
            {"id":id,"kind":"game_disconnect","at":event_at}
        ]});
        api.clone().oneshot(Request::post("/v1/events")
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap().status()
    };
    let notifications = async || {
        let response = api.clone().oneshot(Request::get("/api/notifications")
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        let body = to_bytes(response.into_body(), 10000).await.unwrap();
        serde_json::from_slice::<Value>(&body).unwrap()
    };

    let first = Uuid::new_v4();
    create(first).await;
    let armed_at: i64 = app.db(move |db| {
        Ok(db.query_row("SELECT armed_after FROM note_reminders WHERE note=?1", [first.to_string()], |r| r.get(0))?)
    }).await.unwrap();
    assert!(armed_at > reported);
    assert_eq!(disconnect(reported - 1, armed_at, Uuid::new_v4()).await, 409);
    assert_eq!(disconnect(reported, armed_at - 1, Uuid::new_v4()).await, 204);
    assert_eq!(notifications().await["unread"], 0);
    let event = Uuid::new_v4();
    for _ in 0..2 {
        assert_eq!(disconnect(reported, armed_at, event).await, 204);
    }
    let delivered = notifications().await;
    assert_eq!(delivered["unread"], 1);
    assert_eq!(delivered["notifications"][0]["note"], first.to_string());
    assert_eq!(delivered["notifications"][0]["cause"], "game_disconnect");

    app.db(move |db| {
        assert_eq!(super::reminders::tick(db, reported + 91)?, 0);
        db.execute("UPDATE sroster_character SET received_at=datetime('now','-100 seconds')", [])?;
        Ok(())
    }).await.unwrap();
    let second = Uuid::new_v4();
    create(second).await;
    assert_eq!(disconnect(reported, armed_at + 1, Uuid::new_v4()).await, 204);
    assert_eq!(notifications().await["unread"], 1);

    let next_report = armed_at + 2;
    let report = json!({"version":1,"at":next_report,"server":"Legion","name":"Blade","level":114});
    assert_eq!(api.clone().oneshot(Request::post("/v1/report")
        .header("authorization", format!("Bearer {credential}"))
        .header("content-type", "application/json")
        .body(Body::from(report.to_string())).unwrap()).await.unwrap().status(), 204);
    assert_eq!(disconnect(next_report, next_report, Uuid::new_v4()).await, 204);
    assert_eq!(notifications().await["unread"], 2);

    let third = Uuid::new_v4();
    create(third).await;
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(disconnect(next_report, next_report + 5, Uuid::new_v4()).await, 204);
    assert_eq!(notifications().await["unread"], 0);
    app.db(move |db| {
        let fired: Option<i64> = db.query_row("SELECT fired FROM note_reminders WHERE note=?1", [third.to_string()], |r| r.get(0))?;
        assert_eq!(fired, None);
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn death_reminders_deliver_between_reports_and_keep_the_report_fallback() {
    use serde_json::json;
    use uuid::Uuid;

    let (_tmp, app, friend) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let anchor = chrono::Utc::now().timestamp() - 10;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1,received_at=datetime(?1,'unixepoch'),
            latest=json_set(latest,'$.dead',json('false')) WHERE id=1", [anchor])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let create = async |note: Uuid| {
        let body = json!({"revision":0,"title":"Death reminder","characters":[1],"reminders":[
            {"id":Uuid::new_v4(),"kind":"death","character":1,"threshold":null}
        ]});
        let response = api.clone().oneshot(Request::put(format!("/api/notes/{note}"))
            .header("cookie", format!("sroster_session={friend}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
    };
    let publish = async |path: &str, body: Value| {
        api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap().status()
    };
    let notifications = async || {
        let response = api.clone().oneshot(Request::get("/api/notifications")
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap()
    };
    let event = |report_at, at, kind: &str, id: Uuid| {
        json!({"at":report_at,"server":"Legion","name":"Blade","events":[{"id":id,"at":at,"kind":kind}]})
    };
    let report = |at, dead| json!({"version":1,"at":at,"server":"Legion","name":"Blade","level":114,"dead":dead});

    let first = Uuid::new_v4();
    create(first).await;
    let armed: i64 = app.db(move |db| {
        Ok(db.query_row("SELECT armed_after FROM note_reminders WHERE note=?1", [first.to_string()], |row| row.get(0))?)
    }).await.unwrap();
    assert!(armed > anchor);
    assert_eq!(publish("/v1/events", event(anchor - 1, armed, "death", Uuid::new_v4())).await, StatusCode::CONFLICT);
    assert_eq!(publish("/v1/events", event(anchor, armed - 1, "death", Uuid::new_v4())).await, StatusCode::NO_CONTENT);
    assert_eq!(publish("/v1/events", event(anchor, armed, "transport_death", Uuid::new_v4())).await, StatusCode::NO_CONTENT);
    assert_eq!(notifications().await["unread"], 0);

    let death = event(anchor, armed, "death", Uuid::new_v4());
    assert_eq!(publish("/v1/events", death.clone()).await, StatusCode::NO_CONTENT);
    let delivered = notifications().await;
    assert_eq!(delivered["unread"], 1);
    assert_eq!(delivered["notifications"][0]["note"], first.to_string());
    assert_eq!(publish("/v1/events", death).await, StatusCode::NO_CONTENT);
    assert_eq!(publish("/v1/report", report(armed + 1, false)).await, StatusCode::NO_CONTENT);
    assert_eq!(notifications().await, delivered);

    let legacy = Uuid::new_v4();
    create(legacy).await;
    app.db(move |db| {
        db.execute("UPDATE note_reminders SET armed_after=NULL WHERE note=?1", [legacy.to_string()])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(publish("/v1/events", event(armed + 1, armed + 2, "death", Uuid::new_v4())).await, StatusCode::NO_CONTENT);
    assert_eq!(notifications().await, delivered);
    assert_eq!(publish("/v1/report", report(armed + 3, true)).await, StatusCode::NO_CONTENT);
    let with_fallback = notifications().await;
    assert_eq!(with_fallback["unread"], 2);
    assert!(with_fallback["notifications"].as_array().unwrap().iter()
        .any(|entry| entry["note"] == legacy.to_string()));

    let revoked = Uuid::new_v4();
    create(revoked).await;
    let revoked_cutoff: i64 = app.db(move |db| {
        let cutoff = db.query_row("SELECT armed_after FROM note_reminders WHERE note=?1",
            [revoked.to_string()], |row| row.get(0))?;
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        Ok(cutoff)
    }).await.unwrap();
    assert_eq!(publish("/v1/events", event(armed + 3, revoked_cutoff, "death", Uuid::new_v4())).await, StatusCode::NO_CONTENT);
    assert_eq!(notifications().await["unread"], 0);
    app.db(move |db| {
        let fired: Option<i64> = db.query_row("SELECT fired FROM note_reminders WHERE note=?1",
            [revoked.to_string()], |row| row.get(0))?;
        assert_eq!(fired, None);
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn history_records_transitions_once_and_checks_the_current_grant_on_every_page() {
    use super::telemetry;
    use serde_json::json;
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let now = chrono::Utc::now().timestamp();
    app.db(move|db|{
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1",[&hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1,received_at=datetime(?1,'unixepoch'),latest=?2 WHERE id=1",params![now-120,r#"{"level":113,"gold":50}"#])?;
        let report=||serde_json::from_value(json!({"at":now,"version":1,"level":114,"server":"Legion","name":"Blade","gold":60})).unwrap();
        assert!(telemetry::save(db,hash.clone(),report(),now)?);
        assert!(!telemetry::save(db,hash.clone(),report(),now)?);
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = |events: &Value, time: i64| {
        Request::post("/v1/events")
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(Body::from(
                json!({"name":"Blade","server":"Legion","at":time,"events":events}).to_string(),
            ))
            .unwrap()
    };
    let events:Vec<_>=(0..55).map(|_|json!({"at":now,"kind":"rare_drop","id":uuid::Uuid::new_v4(),"label":"Élixir","amount":100,"private":"hidden"})).collect();
    let events = json!(events);
    assert_eq!(
        api.clone()
            .oneshot(send(&events, now - 1))
            .await
            .unwrap()
            .status(),
        409
    );
    for _ in 0..2 {
        assert_eq!(
            api.clone()
                .oneshot(send(&events, now))
                .await
                .unwrap()
                .status(),
            204
        );
    }
    app.db(|db| {
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM gameplay_alerts WHERE recipient=1 AND kind='rare_drop'",
                [],
                |r| r.get::<_, i64>(0)
            )?,
            55
        );
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM gameplay_alerts WHERE recipient=1 AND kind='level_up'",
                [],
                |r| r.get::<_, i64>(0)
            )?,
            1
        );
        Ok(())
    })
    .await
    .unwrap();
    let invalid = json!([{"at":now,"kind":"private_chat","id":uuid::Uuid::new_v4()}]);
    assert_eq!(
        api.clone()
            .oneshot(send(&invalid, now))
            .await
            .unwrap()
            .status(),
        400
    );
    let history = async |query: &str| -> Value {
        let req = Request::get(format!("/api/history?{query}"))
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty())
            .unwrap();
        let resp = api.clone().oneshot(req).await.unwrap();
        assert_eq!(resp.status(), 200);
        serde_json::from_slice(&to_bytes(resp.into_body(), 100000).await.unwrap()).unwrap()
    };
    let page = history("kind=drops&q=%C3%A9LIXIR&range=all").await;
    assert_eq!(page["events"].as_array().unwrap().len(), 50);
    assert!(!page.to_string().contains("hidden"));
    let again = history(&format!(
        "kind=drops&range=all&before={}",
        page["next"].as_str().unwrap()
    ))
    .await;
    assert_eq!(again["events"].as_array().unwrap().len(), 5);
    assert_ne!(again["events"][0]["id"], page["events"][49]["id"]);
    assert_eq!(history("kind=gold").await["events"][0]["previous"], 50);
    assert_eq!(history("kind=level_up").await["events"][0]["amount"], 114);
    assert_eq!(
        history("kind=reconnected").await["events"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(history("range=all").await["events"], json!([]));
}
