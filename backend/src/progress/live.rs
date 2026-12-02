use super::{CalendarDay, Day, daily_snapshot};
use crate::{auth, db::{ApiError, App, Result}, live::{Change, send}, roster};
use axum::{
    extract::{Query, State, WebSocketUpgrade, ws::{CloseFrame, Message, WebSocket, close_code}},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use chrono::Utc;
use std::{collections::BTreeSet, time::Duration};
use tokio::{sync::broadcast::error::RecvError, time::{MissedTickBehavior, interval}};

pub async fn upgrade(
    State(app): State<App>,
    headers: HeaderMap,
    Query(mut input): Query<Day>,
    ws: WebSocketUpgrade,
) -> Result<Response> {
    if headers.get(header::ORIGIN).map(|value| value.as_bytes()) != Some(app.origin.as_bytes()) {
        return Err(ApiError(StatusCode::FORBIDDEN, "WebSocket origin rejected."));
    }
    auth::user_with_scope(&app, &headers, input.cache_scope.take()).await?;
    let day = CalendarDay::new(input, Utc::now())?;
    Ok(ws.max_message_size(256).max_frame_size(256)
        .on_upgrade(move |socket| stream(socket, app, headers, day)).into_response())
}

async fn stream(mut socket: WebSocket, app: App, headers: HeaderMap, day: CalendarDay) {
    let mut reports = app.changes.subscribe();
    let mut changes = app.view_changes.subscribe();
    let mut recheck = interval(Duration::from_secs(2));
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
        let viewer = viewer.id;
        let now = Utc::now();
        let current = now.timestamp() < day.end;
        let measurements = app.live_measurements.clone();
        let Ok((visible, data)) = app.db(move |db| {
            let tx = db.transaction()?;
            let visible: BTreeSet<_> = roster::access_scope(&tx, viewer)?
                .into_iter().map(|(id, _, _, _)| id).collect();
            Ok((visible, daily_snapshot(&tx, &measurements, viewer, day, now)?))
        }).await else { return; };
        if previous.as_ref() != Some(&data) {
            if !send(&mut socket, Message::Text(data.to_string().into())).await { return; }
            previous = Some(data);
        }
        loop {
            tokio::select! {
                _ = recheck.tick() => break,
                // Closed days can settle late. The periodic check coalesces
                // ordinary reports, while scoped journal changes still wake the view.
                result = reports.changed(), if current => {
                    if result.is_err() { return; }
                    break;
                },
                change = changes.recv() => match change {
                    Ok(Change::Overview(id)) if current && day.live && visible.contains(&id) => break,
                    Ok(Change::HistoryEvents(id) | Change::GoldWallet(id))
                        if visible.contains(&id) => break,
                    Ok(Change::GoldHistorySettings(id) | Change::RosterOrganization(id)) if id == viewer => break,
                    Err(RecvError::Lagged(_)) => break,
                    Ok(_) => (),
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
