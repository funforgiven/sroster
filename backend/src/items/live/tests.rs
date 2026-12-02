use super::*;
use crate::{router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::Request};
use futures_util::{SinkExt, StreamExt};
use serde_json::json;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{Message, client::IntoClientRequest},
};
use tower::ServiceExt;

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

async fn frame(socket: &mut Socket, seconds: u64) -> Value {
    let message = tokio::time::timeout(Duration::from_secs(seconds), socket.next())
        .await.unwrap().unwrap().unwrap();
    serde_json::from_str(message.to_text().unwrap()).unwrap()
}

#[tokio::test]
async fn search_stream_preserves_filters_page_totals_and_revocation() {
    let (_tmp, app, viewer) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let at = chrono::Utc::now().timestamp() - 3;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let publish = async |path: &str, payload: Value| {
        let response = api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(payload.to_string())).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
    };
    let login = "a".repeat(32);
    let stock = (13..64).map(|slot| json!({"slot":slot,"name":"Élixir Potion","quantity":1})).collect::<Vec<_>>();
    let report = |name: &str| json!({"version":1,"at":at,"server":"Legion","name":name,
        "level":114,"game_session":login,"game_account_id":17,"inventory":stock});
    publish("/v1/report", report("Blade")).await;
    publish("/v1/report", report("Private")).await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let connect = async |query: &str, origin: &str, session: Option<&str>| {
        let mut request = format!("ws://{address}/api/items/live?{query}").into_client_request().unwrap();
        request.headers_mut().insert("origin", origin.parse().unwrap());
        if let Some(session) = session {
            request.headers_mut().insert("cookie", format!("sroster_session={session}").parse().unwrap());
        }
        connect_async(request).await
    };
    assert!(matches!(connect("source=carried", "https://other.invalid", Some(&viewer)).await,
        Err(tokio_tungstenite::tungstenite::Error::Http(response)) if response.status() == StatusCode::FORBIDDEN));
    assert!(matches!(connect("source=carried", &app.origin, None).await,
        Err(tokio_tungstenite::tungstenite::Error::Http(response)) if response.status() == StatusCode::UNAUTHORIZED));
    assert!(matches!(connect("source=unknown", &app.origin, Some(&viewer)).await,
        Err(tokio_tungstenite::tungstenite::Error::Http(response)) if response.status() == StatusCode::BAD_REQUEST));
    let query = "source=carried&q=potion%20%C3%A9lixir&offset=50";
    let (mut carried, _) = connect(query, &app.origin, Some(&viewer)).await.unwrap();
    let (mut stall, _) = connect("source=stall&q=potion", &app.origin, Some(&viewer)).await.unwrap();
    let fallback = frame(&mut carried, 2).await;
    assert_eq!(fallback["items"].as_array().unwrap().len(), 1);
    assert_eq!(fallback["items"][0]["item"]["slot"], 63);
    assert_eq!(fallback["places"], 51);
    assert_eq!(fallback["quantity_total"], "51");
    assert!(fallback["next_offset"].is_null());
    assert_eq!(frame(&mut stall, 2).await["items"], json!([]));
    let response = api.clone().oneshot(Request::get(format!("/api/items?{query}"))
        .header("cookie", format!("sroster_session={viewer}"))
        .body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let http: Value = serde_json::from_slice(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap();
    assert_eq!(fallback, http);

    let mut changed = stock.clone();
    changed[0]["quantity"] = json!(3);
    let fast = |name: &str, sequence| json!({"server":"Legion","name":name,"at":at,"game_session":login,
        "sequence":sequence,"carried":{"size":64,"items":changed},"equipment":{"size":13,"items":[]}});
    publish("/v1/telemetry/inventory", fast("Blade", 1)).await;
    let updated = frame(&mut carried, 2).await;
    assert_eq!(updated["items"][0]["item"], fallback["items"][0]["item"]);
    assert_eq!(updated["quantity_total"], "53");
    publish("/v1/telemetry/inventory", fast("Blade", 2)).await;
    publish("/v1/telemetry/inventory", fast("Private", 1)).await;
    publish("/v1/stall", json!({"server":"Legion","name":"Blade","at":at,"open":true,"items":[
        {"slot":0,"name":"Stall potion","category":"other","quantity":7,"unit_gold":20}]})).await;
    let listed = frame(&mut stall, 2).await;
    assert_eq!(listed["items"][0]["item"]["name"], "Stall potion");
    assert_eq!(listed["quantity_total"], "7");
    assert!(tokio::time::timeout(Duration::from_millis(150), carried.next()).await.is_err());
    stall.send(Message::Text(r#"{"type":"heartbeat"}"#.into())).await.unwrap();
    assert_eq!(frame(&mut stall, 2).await, json!({"type":"heartbeat"}));
    assert_eq!(frame(&mut carried, 8).await, fallback);

    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    for socket in [&mut carried, &mut stall] {
        let hidden = frame(socket, 2).await;
        assert_eq!(hidden["items"], json!([]));
        assert_eq!(hidden["quantity_total"], "0");
    }
    let session_digest = auth::digest(&viewer);
    app.db(move |db| {
        db.execute("DELETE FROM web_sessions WHERE digest=?1", [session_digest])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    let closed = tokio::time::timeout(Duration::from_secs(2), carried.next()).await.unwrap().unwrap().unwrap();
    assert!(matches!(closed, Message::Close(Some(close))
        if close.code == tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode::Policy));
    server.abort();
}
