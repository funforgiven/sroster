use crate::{auth, db::{ApiError, App, Result}};
use axum::{Json, extract::State, http::{HeaderMap, StatusCode}};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashSet;

const CATEGORIES: &[&str] = &[
    "general", "private", "gm", "party", "party_union", "guild", "global", "notice",
    "stall", "union", "academy", "note", "unique", "other",
];

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Preferences {
    revision: i64,
    categories: Vec<String>,
}

fn load(db: &Connection, player: i64) -> Result<Preferences> {
    let row: Option<(i64, String)> = db.query_row(
        "SELECT revision,categories FROM chat_preferences WHERE player=?1", [player],
        |row| Ok((row.get(0)?, row.get(1)?)),
    ).optional()?;
    let Some((revision, raw)) = row else {
        return Ok(Preferences { revision: 0, categories: CATEGORIES.iter().map(|&id| id.to_owned()).collect() });
    };
    let categories = serde_json::from_str(&raw)
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Chat preferences unavailable."))?;
    Ok(Preferences { revision, categories })
}

fn response(settings: Preferences) -> Value {
    json!({"settings":settings,"available":CATEGORIES})
}

pub(crate) fn snapshot(db: &Connection, player: i64) -> Result<Value> {
    load(db, player).map(response)
}

pub async fn get(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let player = auth::user(&app, &headers).await?.id;
    app.db(move |db| snapshot(db, player).map(Json)).await
}

pub async fn save(
    State(app): State<App>, headers: HeaderMap, Json(mut settings): Json<Preferences>,
) -> Result<Json<Value>> {
    let player = auth::writer(&app, &headers).await?.id;
    let mut seen = HashSet::new();
    if settings.categories.iter().any(|id| !CATEGORIES.contains(&id.as_str()) || !seen.insert(id)) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Unknown or duplicate chat category."));
    }
    let settings = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if load(&tx, player)?.revision != settings.revision {
            return Err(ApiError(StatusCode::CONFLICT, "Chat filters changed in another session."));
        }
        settings.revision += 1;
        tx.execute("INSERT INTO chat_preferences(player,revision,categories) VALUES (?1,?2,?3)
            ON CONFLICT(player) DO UPDATE SET revision=excluded.revision,categories=excluded.categories",
            params![player,settings.revision,json!(settings.categories).to_string()])?;
        tx.commit()?;
        Ok(settings)
    }).await?;
    let _ = app.view_changes.send(crate::live::Change::ChatPreferences(player));
    Ok(Json(response(settings)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{router, tests::fixture};
    use axum::{body::{Body, to_bytes}, http::Request};
    use futures_util::{SinkExt, StreamExt};
    use std::time::Duration;
    use tokio::net::{TcpListener, TcpStream};
    use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async,
        tungstenite::{Message, client::IntoClientRequest}};
    use tower::ServiceExt;

    #[tokio::test]
    async fn categories_persist_privately_with_revision_checks_and_an_empty_selection() {
        let (_temp, app, friend) = fixture().await;
        let api = router(app.clone());
        let request = async |method: &str, include_session: bool, body: Value| {
            let req = Request::builder().method(method).uri("/api/preferences/chat")
                .header("content-type", "application/json").header("x-csrf-token", "fixture-csrf");
            let req = if include_session { req.header("cookie", format!("sroster_session={friend}")) } else { req };
            let result = api.clone().oneshot(req.body(Body::from(body.to_string())).unwrap()).await.unwrap();
            let status = result.status();
            let data: Value = serde_json::from_slice(&to_bytes(result.into_body(), 8000).await.unwrap()).unwrap();
            (status, data)
        };
        assert_eq!(request("GET", false, Value::Null).await.0, 401);
        let initial = request("GET", true, Value::Null).await.1;
        assert_eq!(initial["settings"]["categories"], json!(CATEGORIES));
        assert_eq!(request("PUT", true, json!({"revision":0,"categories":["party","party"]})).await.0, 400);
        assert_eq!(request("PUT", true, json!({"revision":0,"categories":["guild","unique"]})).await.0, 200);
        assert_eq!(request("PUT", true, json!({"revision":0,"categories":[]})).await.0, 409);
        assert_eq!(request("GET", true, Value::Null).await.1["settings"]["categories"], json!(["guild","unique"]));
        assert_eq!(request("PUT", true, json!({"revision":1,"categories":[]})).await.1["settings"]["categories"], json!([]));
        app.db(|db| { assert_eq!(load(db, 1)?.categories.len(), CATEGORIES.len()); Ok(()) }).await.unwrap();
    }

    #[tokio::test]
    async fn saved_chat_categories_stream_only_to_sessions_for_the_same_player() {
        type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
        async fn preferences(socket: &mut Socket) -> Value {
            tokio::time::timeout(Duration::from_secs(2), async {
                loop {
                    if let Message::Text(text) = socket.next().await.unwrap().unwrap() {
                        let frame: Value = serde_json::from_str(text.as_str()).unwrap();
                        if frame["view"]["topic"] == "chat_preferences" {
                            return frame["data"].clone();
                        }
                    }
                }
            }).await.unwrap()
        }

        let (_temp, app, writer) = fixture().await;
        let console = auth::random();
        let owner = auth::random();
        let (console_digest, owner_digest) = (auth::digest(&console), auth::digest(&owner));
        app.db(move |db| {
            db.execute("INSERT INTO web_sessions VALUES(?1,2,'fixture-csrf',unixepoch()+600),
                (?2,1,'fixture-csrf',unixepoch()+600)", params![console_digest, owner_digest])?;
            Ok(())
        }).await.unwrap();
        let api = router(app.clone());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(axum::serve(listener, api.clone()).into_future());
        let subscribe = async |session: &str| {
            let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
            request.headers_mut().insert("origin", app.origin.parse().unwrap());
            request.headers_mut().insert("cookie", format!("sroster_session={session}").parse().unwrap());
            let (mut socket, _) = connect_async(request).await.unwrap();
            socket.send(Message::Text(r#"{"type":"subscribe","views":[{"topic":"chat_preferences"}]}"#.into())).await.unwrap();
            socket
        };
        let request = async |method: &str, session: &str, body: Value| {
            let response = api.clone().oneshot(Request::builder().method(method).uri("/api/preferences/chat")
                .header("cookie", format!("sroster_session={session}"))
                .header("x-csrf-token", "fixture-csrf").header("content-type", "application/json")
                .body(Body::from(body.to_string())).unwrap()).await.unwrap();
            (response.status(), serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap())
        };
        let mut reader = subscribe(&console).await;
        let mut other = subscribe(&owner).await;
        assert_eq!(preferences(&mut reader).await, request("GET", &writer, Value::Null).await.1);
        assert_eq!(preferences(&mut other).await["settings"]["revision"], 0);

        let (status, saved) = request("PUT", &writer, json!({"revision":0,"categories":["guild","unique"]})).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(preferences(&mut reader).await, saved);
        let (status, independent) = request("PUT", &owner, json!({"revision":0,"categories":["general"]})).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(preferences(&mut other).await, independent);
        assert_eq!(request("GET", &console, Value::Null).await.1, saved);
        assert_eq!(request("PUT", &console, json!({"revision":0,"categories":[]})).await.0, StatusCode::CONFLICT);

        let (status, empty) = request("PUT", &console, json!({"revision":1,"categories":[]})).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(preferences(&mut reader).await, empty);
        assert_eq!(request("GET", &owner, Value::Null).await.1, independent);
        drop(reader);
        let mut reconnected = subscribe(&console).await;
        assert_eq!(preferences(&mut reconnected).await, empty);
        server.abort();
    }
}
