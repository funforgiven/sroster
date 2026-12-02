use super::{Snapshot, Viewer, snapshot, source_digest};
use crate::{
    db::{ApiError, App, Result},
    live::{Change, send},
};
use axum::{
    extract::{State, WebSocketUpgrade, ws::{CloseFrame, Message, WebSocket, close_code}},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{future::pending, time::Duration};
use tokio::{
    sync::broadcast::{Receiver, error::RecvError},
    time::{MissedTickBehavior, interval, sleep, timeout},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Authorization {
    token: String,
}

pub async fn upgrade(
    State(app): State<App>, headers: HeaderMap, ws: WebSocketUpgrade,
) -> Result<Response> {
    if headers.get(header::ORIGIN).map(|value| value.as_bytes()) != Some(app.origin.as_bytes()) {
        return Err(ApiError(StatusCode::FORBIDDEN, "WebSocket origin rejected."));
    }
    Ok(ws.max_message_size(256).max_frame_size(256)
        .on_upgrade(move |socket| stream(socket, app)).into_response())
}

async fn authorize(socket: &mut WebSocket) -> Option<String> {
    let Ok(Some(Ok(Message::Text(text)))) = timeout(Duration::from_secs(5), socket.recv()).await else {
        return None;
    };
    let auth: Authorization = serde_json::from_str(text.as_str()).ok()?;
    source_digest(&auth.token).ok()
}

async fn unavailable(socket: &mut WebSocket) {
    let _ = send(socket, Message::Close(Some(CloseFrame {
        code: close_code::POLICY,
        reason: "Overlay unavailable".into(),
    }))).await;
}

async fn relevant_change(changes: &mut Receiver<Change>, owner: i64, characters: &[i64]) -> bool {
    loop {
        match changes.recv().await {
            Ok(Change::OverlaySettings(id)) if id == owner => return true,
            Ok(Change::OverlayEvent(id)) if characters.contains(&id) => return true,
            Ok(_) => (),
            Err(RecvError::Lagged(_)) => return true,
            Err(RecvError::Closed) => return false,
        }
    }
}

async fn expiry(at: Option<i64>) {
    match at {
        Some(at) => {
            let remaining = at.saturating_mul(1000).saturating_sub(chrono::Utc::now().timestamp_millis());
            sleep(Duration::from_millis(remaining.max(0) as u64)).await;
        }
        None => pending::<()>().await,
    }
}

async fn stream(mut socket: WebSocket, app: App) {
    let Some(digest) = authorize(&mut socket).await else {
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
        let Snapshot { owner, characters, data } = match snapshot(&app, Viewer::Source(digest.clone()), false).await {
            Ok(current) => current,
            Err(ApiError(StatusCode::NOT_FOUND, _)) => {
                unavailable(&mut socket).await;
                return;
            }
            Err(_) => return,
        };
        let expires = data["drop_expires_at"].as_i64();
        if previous.as_ref() != Some(&data) {
            let frame = json!({"type":"frame","data":data}).to_string();
            if !send(&mut socket, Message::Text(frame.into())).await {
                return;
            }
            previous = Some(data);
        }
        if send_heartbeat && !send(&mut socket, Message::Text(r#"{"type":"heartbeat"}"#.into())).await {
            return;
        }
        send_heartbeat = loop {
            tokio::select! {
                _ = heartbeat.tick() => break true,
                _ = expiry(expires) => break false,
                result = reports.changed() => {
                    if result.is_err() { return; }
                    break false;
                }
                changed = relevant_change(&mut changes, owner, &characters) => {
                    if !changed { return; }
                    break false;
                }
                message = socket.recv() => match message {
                    Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
                    _ => return,
                }
            }
        };
    }
}
