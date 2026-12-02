use super::*;
use crate::{router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::Request};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{Message, client::IntoClientRequest},
};
use tower::ServiceExt;

async fn next_preferences(socket: &mut WebSocketStream<MaybeTlsStream<TcpStream>>) -> Value {
    while let Some(Ok(message)) = socket.next().await {
        let Message::Text(text) = message else { continue; };
        let frame: Value = serde_json::from_str(text.as_str()).unwrap();
        if frame["type"] == "view" {
            assert_eq!(frame["view"], json!({"topic":"expiry_warning_preferences"}));
            return frame["data"].clone();
        }
    }
    panic!("Expiry warning preference subscription ended before an update");
}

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
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap(); });
    let open = async |session: &str| {
        let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
        request.headers_mut().insert("origin", app.origin.parse().unwrap());
        request.headers_mut().insert("cookie", format!("sroster_session={session}").parse().unwrap());
        let (mut socket, _) = connect_async(request).await.unwrap();
        socket.send(Message::Text(json!({"type":"subscribe","views":[{"topic":"expiry_warning_preferences"}]})
            .to_string().into())).await.unwrap();
        socket
    };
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
    let timeout = Duration::from_secs(3);
    let mut watch = open(&second).await;
    let mut unrelated = open(&owner).await;
    assert_eq!(tokio::time::timeout(timeout, next_preferences(&mut watch)).await.unwrap(), defaults);
    assert_eq!(tokio::time::timeout(timeout, next_preferences(&mut unrelated)).await.unwrap(), defaults);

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
    assert_eq!(tokio::time::timeout(timeout, next_preferences(&mut watch)).await.unwrap(), first);
    assert_eq!(send(Some(&second), "fixture-csrf", settings(0, 7, "pulsing")).await.0, StatusCode::CONFLICT);
    let (status, pulsing) = send(Some(&second), "fixture-csrf", settings(1, 3, "pulsing")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(pulsing["settings"], json!({"revision":2,"days":3,"style":"pulsing"}));
    assert_eq!(tokio::time::timeout(timeout, next_preferences(&mut watch)).await.unwrap(), pulsing);
    drop(watch);

    let (status, week) = send(Some(&friend), "fixture-csrf", settings(2, 7, "pulsing")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(week["settings"], json!({"revision":3,"days":7,"style":"pulsing"}));
    assert_eq!(send(Some(&owner), "", None).await.1, defaults);
    assert!(tokio::time::timeout(Duration::from_millis(150), next_preferences(&mut unrelated)).await.is_err());
    let mut reconnected = open(&second).await;
    assert_eq!(tokio::time::timeout(timeout, next_preferences(&mut reconnected)).await.unwrap(), week);

    app.db(|db| {
        db.execute("INSERT INTO dashboard_pins(player,encoded) VALUES(2,'fixture')", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(send(Some(&second), "", None).await.1, week);
    assert_eq!(send(Some(&second), "fixture-csrf", settings(3, 1, "color")).await.0, StatusCode::LOCKED);
    server.abort();
}
