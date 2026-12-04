pub(crate) mod publisher;
mod views;

use crate::{
    auth, chat,
    db::{ApiError, App, Result},
    roster,
};
use axum::{
    extract::{
        Query, State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use chrono::Utc;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    future::pending,
    time::Duration,
};
use tokio::{
    sync::broadcast::error::RecvError,
    time::{Instant, MissedTickBehavior, sleep, sleep_until, timeout},
};
use views::{MAX_VIEWS, View};

// Leave room for the largest subscription, including twelve sets of 100 receipt IDs.
const MAX_DASHBOARD_MESSAGE: usize = 64 * 1024;

pub(crate) use views::Change;

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum ClientMessage {
    Visibility { visible: bool },
    Subscribe { views: Vec<View> },
    Heartbeat,
}

enum Wake {
    Roster { refresh: bool },
    Expiry,
    Changed(Vec<Change>),
    AllViews,
    Subscribe(Vec<View>),
}

#[derive(Deserialize)]
pub struct DashboardQuery {
    cache_scope: Option<String>,
}

pub async fn upgrade(
    State(app): State<App>,
    headers: HeaderMap,
    Query(query): Query<DashboardQuery>,
    ws: WebSocketUpgrade,
) -> Result<Response> {
    if headers.get(header::ORIGIN).map(|h| h.as_bytes()) != Some(app.origin.as_bytes()) {
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "WebSocket origin rejected.",
        ));
    }
    let viewer = auth::user_with_scope(&app, &headers, query.cache_scope).await?;
    Ok(ws
        .max_message_size(MAX_DASHBOARD_MESSAGE)
        .max_frame_size(MAX_DASHBOARD_MESSAGE)
        .on_upgrade(move |socket| stream(socket, app, headers, viewer.id))
        .into_response())
}

async fn stream(mut socket: WebSocket, app: App, headers: HeaderMap, viewer: i64) {
    let mut changed = app.changes.subscribe();
    let mut view_changes = app.view_changes.subscribe();
    let mut ticker = tokio::time::interval(Duration::from_secs(5));
    let mut expiry = tokio::time::interval(Duration::from_secs(2));
    ticker.set_missed_tick_behavior(MissedTickBehavior::Skip);
    expiry.set_missed_tick_behavior(MissedTickBehavior::Skip);
    // The initial roster is sent explicitly below.
    ticker.tick().await;
    expiry.tick().await;
    let mut last: Option<Value> = None;
    let mut last_revision = None;
    let mut last_chat = None;
    let mut visible = true;
    let mut views = BTreeSet::new();
    let mut sent = BTreeMap::<View, Value>::new();
    let mut last_ping = Instant::now();
    loop {
        // Establish the access baseline before serving queued subscriptions.
        let wake = if last_revision.is_none() {
            Wake::Roster { refresh: false }
        } else { tokio::select! {
            _ = ticker.tick() => Wake::Roster { refresh: false },
            version = changed.changed() => {
                if version.is_err() { return; }
                Wake::Roster { refresh: false }
            },
            _ = expiry.tick(), if visible && !views.is_empty() => Wake::Expiry,
            change = view_changes.recv(), if visible && !views.is_empty() => match change {
                Ok(change) => {
                    // A single native observation can invalidate several subscribed
                    // topics. Read those snapshots once from one transaction.
                    let mut batch = vec![change];
                    let mut lagged = false;
                    while batch.len() < 64 {
                        match view_changes.try_recv() {
                            Ok(next) => batch.push(next),
                            Err(tokio::sync::broadcast::error::TryRecvError::Empty) => break,
                            Err(tokio::sync::broadcast::error::TryRecvError::Lagged(_)) => {
                                lagged = true;
                                break;
                            }
                            Err(tokio::sync::broadcast::error::TryRecvError::Closed) => return,
                        }
                    }
                    if lagged { Wake::AllViews } else { Wake::Changed(batch) }
                }
                Err(RecvError::Lagged(_)) => Wake::AllViews,
                Err(RecvError::Closed) => return,
            },
            message = socket.recv() => match message {
                Some(Ok(Message::Text(text))) => {
                    match serde_json::from_str(text.as_str()) {
                        Ok(ClientMessage::Visibility { visible: next }) => {
                            if visible == next { continue; }
                            visible = next;
                            if !visible { continue; }
                            view_changes = app.view_changes.subscribe();
                            Wake::Roster { refresh: true }
                        }
                        Ok(ClientMessage::Subscribe { views }) if views.len() <= MAX_VIEWS
                            && views.iter().all(|view| view.valid()) => Wake::Subscribe(views),
                        Ok(ClientMessage::Heartbeat) => {
                            if !send(&mut socket, Message::Text(r#"{"type":"heartbeat"}"#.into())).await { return; }
                            continue;
                        }
                        _ => return,
                    }
                }
                Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
                _ => return,
            }
        }};
        if let Wake::Subscribe(next) = &wake {
            if views.is_empty() {
                view_changes = app.view_changes.subscribe();
            }
            views = next.iter().cloned().collect();
            sent.retain(|view, _| views.contains(view));
        }
        let selected = views
            .iter()
            .filter(|&view| visible && match &wake {
                Wake::Roster { .. } | Wake::AllViews => true,
                Wake::Expiry => view.expires_between_reports(sent.get(view)),
                Wake::Changed(batch) => batch.iter().any(|change| view.affected(*change, viewer, sent.get(view))),
                Wake::Subscribe(_) => !sent.contains_key(view),
            })
            .cloned()
            .collect::<Vec<_>>();
        if selected.is_empty() && !matches!(&wake, Wake::Roster { .. }) {
            continue;
        }
        let Ok(player) = auth::user(&app, &headers).await else {
            let _ = socket.send(Message::Close(None)).await;
            return;
        };
        if let Wake::Roster { refresh } = wake {
            if last_ping.elapsed() >= Duration::from_secs(15) {
                if !send(&mut socket, Message::Ping(Default::default())).await {
                    return;
                }
                last_ping = Instant::now();
            }
            let prior_revision = last_revision.take();
            let viewer = player.id;
            let session = player.session_digest().to_owned();
            let measurements = app.live_measurements.clone();
            let Ok((data, revision, access_changed, chat_version)) = app
                .db(move |db| {
                    let tx = db.transaction()?;
                    let revision = roster::access_revision(&tx, viewer, &session)?;
                    let access_changed = prior_revision.as_ref() != Some(&revision);
                    let data = (visible || access_changed)
                        .then(|| roster::dashboard_snapshot(&tx, &measurements, viewer, &revision))
                        .transpose()?;
                    Ok((data, revision, access_changed, chat::inbox_version(&tx, &session)?))
                })
                .await
            else {
                return;
            };
            last_revision = Some(revision);
            if access_changed {
                sent.clear();
            }
            if let Some(data) = data
                && (refresh || access_changed || last.as_ref() != Some(&data["members"]))
            {
                last = Some(data["members"].clone());
                let message = json!({
                    "type": "roster", "data": data, "access_changed": access_changed,
                    "visibility_updates": true, "view_subscriptions": true, "view_topics": views::TOPICS
                });
                if !send(&mut socket, Message::Text(message.to_string().into())).await {
                    return;
                }
            }
            if let Some(prior) = &last_chat && prior != &chat_version {
                let mut message = json!({"type":"chat_changed"});
                if Option::is_none(prior) != chat_version.is_none() {
                    message["locked"] = json!(chat_version.is_none());
                }
                if !send(
                    &mut socket,
                    Message::Text(message.to_string().into()),
                )
                .await
                {
                    return;
                }
            }
            last_chat = Some(chat_version);
        }
        if !selected.is_empty() {
            let state = app.clone();
            let Ok(snapshots) = app
                .db(move |db| {
                    let tx = db.transaction()?;
                    selected
                        .into_iter()
                        .map(|view| {
                            let data = view.snapshot(&tx, &state, &player)?.unwrap_or(Value::Null);
                            Ok((view, data))
                        })
                        .collect::<Result<Vec<_>>>()
                })
                .await
            else {
                return;
            };
            for (view, data) in snapshots {
                if sent
                    .get(&view)
                    .is_some_and(|prior| view.same_snapshot(prior, &data))
                {
                    continue;
                }
                let body = json!({"type":"view","view":view,"data":data}).to_string();
                if !send(&mut socket, Message::Text(body.into())).await {
                    return;
                }
                sent.insert(view, data);
            }
        }
    }
}

pub(crate) async fn send(socket: &mut WebSocket, message: Message) -> bool {
    matches!(
        timeout(Duration::from_secs(5), socket.send(message)).await,
        Ok(Ok(()))
    )
}

pub(crate) async fn initial_public_token(socket: &mut WebSocket) -> Option<String> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Authorization { token: String }

    let Ok(Some(Ok(Message::Text(text)))) = timeout(Duration::from_secs(5), socket.recv()).await else {
        return None;
    };
    serde_json::from_str::<Authorization>(text.as_str()).ok().map(|request| request.token)
}

pub(crate) async fn until_unix(at: Option<i64>) {
    if let Some(at) = at {
        let remaining = at.saturating_mul(1000).saturating_sub(Utc::now().timestamp_millis());
        sleep(Duration::from_millis(remaining.max(0) as u64)).await;
    } else {
        pending::<()>().await;
    }
}

pub(crate) async fn until_instant(at: Option<std::time::Instant>) {
    match at {
        Some(at) => sleep_until(at.into()).await,
        None => pending().await,
    }
}
