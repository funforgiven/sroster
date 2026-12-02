use super::{Search, SearchFilter, search_snapshot};
use crate::{
    auth,
    containers::live::{AUXILIARY_KINDS, FRESH_SECONDS},
    db::{ApiError, App, Result},
    live::{Change, send, until_unix},
    roster::{ONLINE_SECONDS, VISIBLE},
};
use axum::{
    extract::{Query, State, WebSocketUpgrade, ws::{CloseFrame, Message, WebSocket, close_code}},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde_json::Value;
use std::{collections::BTreeSet, time::Duration};
use tokio::{sync::broadcast::error::RecvError, time::{MissedTickBehavior, interval}};

pub async fn upgrade(
    State(app): State<App>, headers: HeaderMap, Query(mut input): Query<Search>, ws: WebSocketUpgrade,
) -> Result<Response> {
    if headers.get(header::ORIGIN).map(|value| value.as_bytes()) != Some(app.origin.as_bytes()) {
        return Err(ApiError(StatusCode::FORBIDDEN, "WebSocket origin rejected."));
    }
    auth::user_with_scope(&app, &headers, input.cache_scope.take()).await?;
    let filter = SearchFilter::new(input)?;
    Ok(ws.max_message_size(256).max_frame_size(256)
        .on_upgrade(move |socket| stream(socket, app, headers, filter)).into_response())
}

fn affects(change: Change, source: &str, visible: &BTreeSet<i64>) -> bool {
    match change {
        Change::Containers(id) => source != "stall" && visible.contains(&id),
        Change::StallStock(id) => matches!(source, "all" | "stall") && visible.contains(&id),
        _ => false,
    }
}

fn same_results(previous: &Value, next: &Value) -> bool {
    if ["next_offset", "previous_offset", "places", "quantity_total", "unknown_quantity_places"]
        .into_iter().any(|key| previous[key] != next[key])
    {
        return false;
    }
    previous["items"].as_array().zip(next["items"].as_array()).is_some_and(|(before, after)| {
        before.len() == after.len() && before.iter().zip(after).all(|(old, new)| {
            // Freshness renewal keeps the result stable. Expiry can restore an older observation.
            let renewed = old["at"].as_i64().zip(new["at"].as_i64()).is_some_and(|(old, new)| new >= old);
            renewed && ["character_id", "character", "server", "source", "item"]
                .into_iter().all(|field| old[field] == new[field])
        })
    })
}

async fn stream(mut socket: WebSocket, app: App, headers: HeaderMap, filter: SearchFilter) {
    let mut reports = app.changes.subscribe();
    let mut changes = app.view_changes.subscribe();
    let source = filter.source.as_str();
    let follows_fast = matches!(source, "all" | "on_character" | "carried" | "equipment" | "job_equipment")
        || AUXILIARY_KINDS.contains(&source);
    let mut recheck = interval(Duration::from_secs(5));
    recheck.set_missed_tick_behavior(MissedTickBehavior::Skip);
    recheck.tick().await;
    let mut previous = None;
    loop {
        let Ok(viewer) = auth::user(&app, &headers).await else {
            let _ = send(&mut socket, Message::Close(Some(CloseFrame {
                code: close_code::POLICY, reason: "Session ended".into(),
            }))).await;
            return;
        };
        let input = filter.clone();
        let Ok((visible, expires, next)) = app.db(move |db| {
            let tx = db.transaction()?;
            let mut scope = tx.prepare(&format!("SELECT c.id FROM sroster_character c WHERE {VISIBLE}"))?;
            let visible = scope.query_map([viewer.id], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?;
            let expires = if follows_fast {
                tx.query_row(&format!("SELECT min(min(f.at+{FRESH_SECONDS},unixepoch(c.received_at)+{ONLINE_SECONDS}+1))
                    FROM current_live_inventory f JOIN sroster_character c ON c.id=f.character
                    WHERE {VISIBLE} AND (?2 IN ('all','on_character') OR ?2=f.kind)"),
                    rusqlite::params![viewer.id, input.source], |row| row.get(0))?
            } else { None };
            Ok((visible, expires, search_snapshot(&tx, viewer.id, &input)?))
        }).await else { return; };
        if !previous.as_ref().is_some_and(|before| same_results(before, &next)) {
            if !send(&mut socket, Message::Text(next.to_string().into())).await { return; }
            previous = Some(next);
        }
        loop {
            tokio::select! {
                _ = recheck.tick() => break,
                _ = until_unix(expires) => break,
                result = reports.changed() => {
                    if result.is_err() { return; }
                    break;
                }
                change = changes.recv() => match change {
                    Ok(change) if affects(change, &filter.source, &visible) => break,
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
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
