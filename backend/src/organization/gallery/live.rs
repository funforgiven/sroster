use super::{Browse, browse_snapshot, optional_viewer, read_card};
use crate::{
    db::{ApiError, App, Result},
    live::{Change, send},
};
use axum::{
    extract::{Query, State, WebSocketUpgrade, ws::{Message, WebSocket}},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::Value;
use std::time::Duration;
use tokio::{sync::broadcast::error::RecvError, time::{self, MissedTickBehavior}};
use uuid::Uuid;

#[derive(Clone, Copy)]
enum Target {
    Browse(Browse),
    Publication(Uuid),
}

impl Target {
    fn affected(self, change: Change) -> bool {
        match (self, change) {
            (_, Change::LayoutGallery) | (Self::Browse(_), Change::LayoutPublication(_)) => true,
            (Self::Publication(expected), Change::LayoutPublication(id)) => expected == id,
            _ => false,
        }
    }

    async fn snapshot(self, app: &App, viewer: Option<i64>) -> Result<Value> {
        app.db(move |db| match self {
            Self::Browse(filter) => browse_snapshot(db, viewer, &filter),
            Self::Publication(id) => match read_card(db, viewer, &id.to_string()) {
                Ok(card) => Ok(card.0),
                Err(ApiError(StatusCode::NOT_FOUND, _)) => Ok(Value::Null),
                Err(error) => Err(error),
            },
        }).await
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Publication {
    id: Uuid,
}

pub async fn browse(
    State(app): State<App>, headers: HeaderMap, Query(filter): Query<Browse>, ws: WebSocketUpgrade,
) -> Result<Response> {
    upgrade(app, headers, ws, Target::Browse(filter))
}

pub async fn publication(
    State(app): State<App>, headers: HeaderMap, Query(target): Query<Publication>, ws: WebSocketUpgrade,
) -> Result<Response> {
    upgrade(app, headers, ws, Target::Publication(target.id))
}

fn upgrade(app: App, headers: HeaderMap, ws: WebSocketUpgrade, target: Target) -> Result<Response> {
    if headers.get(header::ORIGIN).map(|value| value.as_bytes()) != Some(app.origin.as_bytes()) {
        return Err(ApiError(StatusCode::FORBIDDEN, "WebSocket origin rejected."));
    }
    Ok(ws.max_message_size(256).max_frame_size(256)
        .on_upgrade(move |socket| stream(socket, app, headers, target)).into_response())
}

async fn stream(mut socket: WebSocket, app: App, headers: HeaderMap, target: Target) {
    let mut changes = app.view_changes.subscribe();
    let mut recheck = time::interval(Duration::from_secs(5));
    recheck.set_missed_tick_behavior(MissedTickBehavior::Skip);
    recheck.tick().await;
    let mut previous = None;
    loop {
        let Ok(viewer) = optional_viewer(&app, &headers).await else { return; };
        let Ok(next) = target.snapshot(&app, viewer).await else { return; };
        if previous.as_ref() != Some(&next) {
            if !send(&mut socket, Message::Text(next.to_string().into())).await { return; }
            previous = Some(next);
        }
        loop {
            tokio::select! {
                _ = recheck.tick(), if viewer.is_some() => {
                    let Ok(current) = optional_viewer(&app, &headers).await else { return; };
                    if current != viewer { break; }
                },
                change = changes.recv() => match change {
                    Ok(change) if target.affected(change) => break,
                    Ok(_) => (),
                    Err(RecvError::Lagged(_)) => break,
                    Err(RecvError::Closed) => return,
                },
                message = socket.recv() => match message {
                    Some(Ok(Message::Text(text))) if text.as_str() == r#"{"type":"heartbeat"}"# => {
                        if !send(&mut socket, Message::Text(text)).await { return; }
                    }
                    Some(Ok(Message::Ping(_) | Message::Pong(_))) => (),
                    _ => return,
                },
            }
        }
    }
}
