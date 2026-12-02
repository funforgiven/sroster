use super::{Browse, BrowseFilter, snapshot};
use crate::{db::{ApiError, App, Result}, live::{Change, send, until_unix}};
use axum::{
    extract::{Query, State, WebSocketUpgrade, ws::{Message, WebSocket}},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use tokio::sync::broadcast::error::RecvError;

pub async fn upgrade(
    State(app): State<App>,
    headers: HeaderMap,
    Query(input): Query<Browse>,
    ws: WebSocketUpgrade,
) -> Result<Response> {
    if headers.get(header::ORIGIN).map(|value| value.as_bytes()) != Some(app.origin.as_bytes()) {
        return Err(ApiError(StatusCode::FORBIDDEN, "WebSocket origin rejected."));
    }
    let filter = BrowseFilter::try_from(input)?;
    Ok(ws.max_message_size(256).max_frame_size(256)
        .on_upgrade(move |socket| stream(socket, app, filter)).into_response())
}

async fn stream(mut socket: WebSocket, app: App, filter: BrowseFilter) {
    let mut reports = app.changes.subscribe();
    let mut changes = app.view_changes.subscribe();
    let mut previous = None;
    loop {
        let Ok((data, expires)) = snapshot(&app, filter.clone()).await else { return; };
        if previous.as_ref() != Some(&data) {
            if !send(&mut socket, Message::Text(data.to_string().into())).await { return; }
            previous = Some(data);
        }
        loop {
            tokio::select! {
                _ = until_unix(expires) => break,
                result = reports.changed() => {
                    if result.is_err() { return; }
                    break;
                },
                change = changes.recv() => match change {
                    Ok(Change::StallStock(_)) | Err(RecvError::Lagged(_)) => break,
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
