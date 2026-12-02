use super::{PublicSnapshot, public_digest, public_snapshot};
use crate::{
    db::{ApiError, App, Result},
    live::{Change, initial_public_token, send, until_instant, until_unix},
};
use axum::{
    extract::{State, WebSocketUpgrade, ws::{CloseFrame, Message, WebSocket, close_code}},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde_json::json;
use std::time::Duration;
use tokio::{
    sync::broadcast::error::RecvError,
    time::{MissedTickBehavior, interval},
};

pub async fn upgrade(State(app): State<App>, headers: HeaderMap, ws: WebSocketUpgrade) -> Result<Response> {
    if headers.get(header::ORIGIN).map(|value| value.as_bytes()) != Some(app.origin.as_bytes()) {
        return Err(ApiError(StatusCode::FORBIDDEN, "WebSocket origin rejected."));
    }
    Ok(ws.max_message_size(256).max_frame_size(256)
        .on_upgrade(move |socket| stream(socket, app)).into_response())
}

async fn unavailable(socket: &mut WebSocket) {
    let _ = send(socket, Message::Close(Some(CloseFrame {
        code: close_code::POLICY,
        reason: "Profile unavailable".into(),
    }))).await;
}

async fn stream(mut socket: WebSocket, app: App) {
    let Some(digest) = initial_public_token(&mut socket).await.and_then(|token| public_digest(&token).ok()) else {
        unavailable(&mut socket).await;
        return;
    };
    let mut reports = app.changes.subscribe();
    let mut changes = app.view_changes.subscribe();
    let mut heartbeat = interval(Duration::from_secs(15));
    heartbeat.set_missed_tick_behavior(MissedTickBehavior::Skip);
    heartbeat.tick().await;
    let mut send_heartbeat = false;
    let mut previous = None;

    loop {
        let snapshot = public_snapshot(&app, digest.clone()).await;
        let PublicSnapshot { link, character, next_change, measurement_expiry, data } = match snapshot {
            Ok(current) => current,
            Err(ApiError(StatusCode::NOT_FOUND, _)) => {
                unavailable(&mut socket).await;
                return;
            }
            Err(_) => return,
        };
        let shares_items = ["inventory", "equipment", "worn"].into_iter()
            .any(|section| data["sections"].get(section).is_some());
        let shares_location = data["sections"].get("location").is_some();
        let shares_activity = data["sections"].get("activity").is_some();
        if previous.as_ref() != Some(&data) {
            let frame = json!({"type":"frame","data":data}).to_string();
            if !send(&mut socket, Message::Text(frame.into())).await { return; }
            previous = Some(data);
        }
        if send_heartbeat && !send(&mut socket, Message::Text(r#"{"type":"heartbeat"}"#.into())).await {
            return;
        }
        send_heartbeat = loop {
            tokio::select! {
                _ = heartbeat.tick() => break true,
                _ = until_unix(next_change) => break false,
                _ = until_instant(measurement_expiry) => break false,
                result = reports.changed() => {
                    if result.is_err() { return; }
                    break false;
                }
                change = changes.recv() => match change {
                    Ok(Change::PublicProfileLink(id, _)) if id == link => break false,
                    Ok(Change::CharacterLevel(id)) if id == character => break false,
                    Ok(Change::Containers(id)) if shares_items && id == character => break false,
                    Ok(Change::Position(id)) if shares_location && id == character => break false,
                    Ok(Change::TrainingSighting(id)) if shares_activity && id == character => break false,
                    Ok(_) => (),
                    Err(RecvError::Lagged(_)) => break false,
                    Err(RecvError::Closed) => return,
                },
                message = socket.recv() => match message {
                    Some(Ok(Message::Ping(_) | Message::Pong(_))) => (),
                    _ => return,
                }
            }
        };
    }
}
