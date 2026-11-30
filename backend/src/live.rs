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
use serde_json::{Value, json};
use std::time::Duration;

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
    loop {
        tokio::select! {
            _ = ticker.tick() => {},
            version = changed.changed() => { if version.is_err(){return;} },
            message=socket.recv() => {
                match message {Some(Ok(Message::Ping(_)|Message::Pong(_)))=>continue,_=>return}
            },
        }
        let Ok(player) = auth::user(&app, &headers).await else {
            let _ = socket.send(Message::Close(None)).await;
            return;
        };
        let Ok((data, scope, chat_versions)) = app
            .db(move |db| {
                let tx = db.transaction()?;
                let data = roster::snapshot(&tx, player.id, Utc::now().timestamp())?;
                let scope = roster::access_scope(&tx, player.id)?;
                Ok((data, scope, chat::versions(&tx, player.id)?))
            })
            .await
        else {
            return;
        };
        let access_changed = last_scope.as_ref() != Some(&scope);
        if access_changed || last.as_ref() != Some(&data["members"]) {
            last_scope = Some(scope);
            last = Some(data["members"].clone());
            if socket
                .send(Message::Text(
                    json!({"type":"roster","data":data,"access_changed":access_changed})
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
