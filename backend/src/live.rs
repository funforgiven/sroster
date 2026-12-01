use crate::{
    auth,
    chat,
    db::{ApiError, App, Result},
    roster,
};
use axum::{
    extract::{
        State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use chrono::Utc;
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum ClientMessage {
    Visibility { visible: bool },
}

pub async fn upgrade(
    State(app): State<App>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Result<Response> {
    if headers.get(header::ORIGIN).map(|h| h.as_bytes()) != Some(app.origin.as_bytes()) {
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "WebSocket origin rejected.",
        ));
    }
    auth::user(&app, &headers).await?;
    Ok(ws
        .max_message_size(1024)
        .max_frame_size(1024)
        .on_upgrade(move |socket| stream(socket, app, headers))
        .into_response())
}

async fn stream(mut socket: WebSocket, app: App, headers: HeaderMap) {
    let mut changed = app.changes.subscribe();
    let mut ticker = tokio::time::interval(Duration::from_secs(5));
    let mut last: Option<Value> = None;
    let mut last_scope = None;
    let mut last_chat = None;
    let mut visible = true;
    loop {
        let refresh = tokio::select! {
            _ = ticker.tick() => false,
            version = changed.changed() => {
                if version.is_err() { return; }
                false
            },
            message = socket.recv() => match message {
                Some(Ok(Message::Text(text))) => {
                    let Ok(ClientMessage::Visibility { visible: next }) = serde_json::from_str(text.as_str()) else {
                        return;
                    };
                    if visible == next { continue; }
                    visible = next;
                    if !visible { continue; }
                    true
                }
                Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
                _ => return,
            }
        };
        let Ok(player) = auth::user(&app, &headers).await else {
            let _ = socket.send(Message::Close(None)).await;
            return;
        };
        let prior_scope = last_scope.take();
        let Ok((data, scope, access_changed, chat_versions)) = app
            .db(move |db| {
                let tx = db.transaction()?;
                let scope = roster::access_scope(&tx, player.id)?;
                let access_changed = prior_scope.as_ref() != Some(&scope);
                let data = (visible || access_changed)
                    .then(|| roster::snapshot(&tx, player.id, Utc::now().timestamp()))
                    .transpose()?;
                Ok((data, scope, access_changed, chat::versions(&tx, player.id)?))
            })
            .await
        else {
            return;
        };
        last_scope = Some(scope);
        if let Some(data) = data
            && (refresh || access_changed || last.as_ref() != Some(&data["members"]))
        {
            last = Some(data["members"].clone());
            if socket
                .send(Message::Text(
                    json!({
                        "type": "roster", "data": data, "access_changed": access_changed,
                        "visibility_updates": true
                    })
                        .to_string()
                        .into(),
                ))
                .await
                .is_err()
            {
                return;
            }
        }
        let chat_changed = last_chat.as_ref().is_some_and(|prior| prior != &chat_versions);
        last_chat = Some(chat_versions);
        if chat_changed {
            if socket
                .send(Message::Text(r#"{"type":"chat_changed"}"#.into()))
                .await
                .is_err()
            {
                return;
            }
        }
    }
}
