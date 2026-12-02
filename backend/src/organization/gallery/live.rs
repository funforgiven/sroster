use super::{Browse, browse_snapshot, optional_viewer, read_card};
use crate::{
    db::{ApiError, App, Result},
    live::{Change, send},
};
use axum::{
    extract::{Query, State, WebSocketUpgrade, ws::{CloseFrame, Message, WebSocket, close_code}},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::Value;
use std::time::Duration;
use tokio::{sync::broadcast::error::RecvError, time::{self, MissedTickBehavior}};
use uuid::Uuid;

#[derive(Clone)]
enum Target {
    Browse(Browse),
    Publication(Uuid),
}

impl Target {
    fn affected(&self, change: Change) -> bool {
        match (self, change) {
            (_, Change::LayoutGallery) | (Self::Browse(_), Change::LayoutPublication(_)) => true,
            (Self::Publication(expected), Change::LayoutPublication(id)) => *expected == id,
            _ => false,
        }
    }

    async fn snapshot(&self, app: &App, viewer: Option<i64>) -> Result<Value> {
        let target = self.clone();
        app.db(move |db| match target {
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
    cache_scope: Option<String>,
}

pub async fn browse(
    State(app): State<App>, headers: HeaderMap, Query(mut filter): Query<Browse>, ws: WebSocketUpgrade,
) -> Result<Response> {
    let scope = filter.cache_scope.take();
    upgrade(app, headers, ws, Target::Browse(filter), scope).await
}

pub async fn publication(
    State(app): State<App>, headers: HeaderMap, Query(target): Query<Publication>, ws: WebSocketUpgrade,
) -> Result<Response> {
    upgrade(app, headers, ws, Target::Publication(target.id), target.cache_scope).await
}

async fn upgrade(app: App, headers: HeaderMap, ws: WebSocketUpgrade, target: Target, scope: Option<String>) -> Result<Response> {
    if headers.get(header::ORIGIN).map(|value| value.as_bytes()) != Some(app.origin.as_bytes()) {
        return Err(ApiError(StatusCode::FORBIDDEN, "WebSocket origin rejected."));
    }
    optional_viewer(&app, &headers, scope.as_deref()).await?;
    Ok(ws.max_message_size(256).max_frame_size(256)
        .on_upgrade(move |socket| stream(socket, app, headers, target, scope)).into_response())
}

async fn stream(mut socket: WebSocket, app: App, headers: HeaderMap, target: Target, scope: Option<String>) {
    let mut changes = app.view_changes.subscribe();
    let mut recheck = time::interval(Duration::from_secs(5));
    recheck.set_missed_tick_behavior(MissedTickBehavior::Skip);
    recheck.tick().await;
    let mut previous = None;
    loop {
        let viewer = match optional_viewer(&app, &headers, scope.as_deref()).await {
            Ok(viewer) => viewer,
            Err(ApiError(StatusCode::UNAUTHORIZED | StatusCode::CONFLICT, _)) => {
                let _ = send(&mut socket, Message::Close(Some(CloseFrame {
                    code: close_code::POLICY, reason: "Session ended".into(),
                }))).await;
                return;
            }
            Err(_) => return,
        };
        let Ok(next) = target.snapshot(&app, viewer).await else { return; };
        if previous.as_ref() != Some(&next) {
            if !send(&mut socket, Message::Text(next.to_string().into())).await { return; }
            previous = Some(next);
        }
        loop {
            tokio::select! {
                _ = recheck.tick(), if viewer.is_some() => {
                    if !matches!(optional_viewer(&app, &headers, scope.as_deref()).await,
                        Ok(current) if current == viewer) { break; }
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
