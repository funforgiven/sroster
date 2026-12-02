use crate::{
    combat, console, containers,
    db::{ApiError, App, Result},
    live_measurements, telemetry,
};
use axum::{
    Json,
    extract::{
        State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::{json, value::RawValue};
use std::time::Duration;
use tokio::time::timeout;

const INVENTORY_LIMIT: usize = 262_144;
const FRAME_LIMIT: usize = INVENTORY_LIMIT + 256;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Measurements,
    Inventory,
    Console,
    Combat,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Upload<'a> {
    kind: Kind,
    #[serde(borrow)]
    payload: &'a RawValue,
}

pub(crate) async fn upgrade(
    State(app): State<App>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Result<Response> {
    // This channel accepts installation credentials only and has no browser protocol.
    if headers.contains_key(header::ORIGIN) {
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "Publisher WebSocket origin rejected.",
        ));
    }
    let hash = telemetry::installation_hash(&headers)?;
    let admitted = app.db(move |db| {
        Ok(db.prepare("SELECT 1 FROM sroster_installation WHERE credential_digest=?1 AND revoked_at IS NULL")?
            .exists([hash])?)
    }).await?;
    if !admitted {
        return Err(ApiError(
            StatusCode::UNAUTHORIZED,
            "Installation unavailable.",
        ));
    }
    Ok(ws
        .max_message_size(FRAME_LIMIT)
        .max_frame_size(FRAME_LIMIT)
        .on_upgrade(move |socket| stream(socket, app, headers))
        .into_response())
}

async fn stream(mut socket: WebSocket, app: App, headers: HeaderMap) {
    while let Ok(Some(Ok(message))) = timeout(Duration::from_secs(30), socket.recv()).await {
        let status = match message {
            Message::Text(text) => {
                let result = match serde_json::from_str::<Upload<'_>>(text.as_str()) {
                    Ok(upload) => ingest(app.clone(), headers.clone(), upload).await,
                    Err(_) => Err(ApiError(
                        StatusCode::BAD_REQUEST,
                        "Invalid publisher frame.",
                    )),
                };
                result.unwrap_or_else(|error| error.0)
            }
            Message::Ping(_) | Message::Pong(_) => continue,
            _ => break,
        };
        let response = json!({"status":status.as_u16()}).to_string();
        if !super::send(&mut socket, Message::Text(response.into())).await
            || status == StatusCode::UNAUTHORIZED
            || status == StatusCode::FORBIDDEN
        {
            break;
        }
    }
}

async fn ingest(app: App, headers: HeaderMap, upload: Upload<'_>) -> Result<StatusCode> {
    let body = upload.payload.get();
    let limit = match upload.kind {
        Kind::Measurements | Kind::Console => 32 * 1024,
        Kind::Inventory => INVENTORY_LIMIT,
        Kind::Combat => combat::PAYLOAD_LIMIT,
    };
    if body.len() > limit {
        return Err(ApiError(
            StatusCode::PAYLOAD_TOO_LARGE,
            "Publisher payload is too large.",
        ));
    }
    match upload.kind {
        Kind::Measurements => live_measurements::ingest(State(app), headers, payload(body)?).await,
        Kind::Inventory => containers::live::ingest(State(app), headers, payload(body)?).await,
        Kind::Console => console::native_log::ingest(State(app), headers, payload(body)?).await,
        Kind::Combat => combat::ingest(State(app), headers, payload(body)?).await,
    }
}

fn payload<T: serde::de::DeserializeOwned>(body: &str) -> Result<Json<T>> {
    serde_json::from_str(body).map(Json).map_err(|_| {
        ApiError(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Invalid publisher payload.",
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::{SinkExt, StreamExt};
    use serde_json::Value;
    use tokio_tungstenite::{
        connect_async,
        tungstenite::{Message, client::IntoClientRequest},
    };

    #[tokio::test]
    async fn publisher_socket_enforces_the_existing_scope_and_credential_rotation() {
        let (_temp, app, _viewer) = crate::tests::fixture().await;
        let credential = format!("sroster_{}", crate::auth::random());
        let digest = crate::auth::digest(&credential);
        let at = chrono::Utc::now().timestamp();
        let session = "a".repeat(32);
        let linked = session.clone();
        app.db(move |db| {
            db.execute(
                "UPDATE sroster_installation SET credential_digest=?1",
                [digest],
            )?;
            db.execute("UPDATE sroster_character SET reported_at=?1", [at])?;
            crate::social::bind_report(db, 1, 1, None, None, Some(&linked))?;
            Ok(())
        })
        .await
        .unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let serving = app.clone();
        let server =
            tokio::spawn(
                async move { axum::serve(listener, crate::router(serving)).await.unwrap() },
            );
        let url = format!("ws://{address}/v1/telemetry/socket");
        assert!(connect_async(url.as_str()).await.is_err());
        let mut request = url.into_client_request().unwrap();
        request.headers_mut().insert(
            header::AUTHORIZATION,
            format!("Bearer {credential}").parse().unwrap(),
        );
        let (mut socket, _) = connect_async(request).await.unwrap();
        let frame = |kind: &str, session: &str, sequence: u64| {
            json!({"kind":kind,"payload":{
                "server":"Legion","name":"Blade","at":at,"game_session":session,"sequence":sequence,
                "teleport":0,"values":{"hp":13}, "carried":{"size":16,"items":[]},
                "equipment":{"size":13,"items":[]}
            }})
        };
        for (payload, status) in [
            (frame("measurements", &session, 1), 204),
            (frame("inventory", &session, 2), 204),
            (frame("measurements", &"b".repeat(32), 3), 409),
            (frame("unexpected", &session, 4), 400),
        ] {
            socket
                .send(Message::Text(payload.to_string().into()))
                .await
                .unwrap();
            let ack = timeout(Duration::from_secs(2), socket.next())
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            assert_eq!(
                serde_json::from_str::<Value>(ack.to_text().unwrap()).unwrap(),
                json!({"status":status})
            );
        }
        app.db(|db| {
            db.execute(
                "UPDATE sroster_installation SET credential_digest='rotated'",
                [],
            )?;
            Ok(())
        })
        .await
        .unwrap();
        socket
            .send(Message::Text(
                frame("measurements", &session, 5).to_string().into(),
            ))
            .await
            .unwrap();
        let ack = timeout(Duration::from_secs(2), socket.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(ack.to_text().unwrap()).unwrap(),
            json!({"status":401})
        );
        server.abort();
    }
}
