use super::{invalid, native_log};
use crate::{auth, db::{ApiError, App, Result}};
use axum::{Json, extract::State, http::{HeaderMap, StatusCode}};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

const TOPICS: &[&str] = &["rare_items", "levels", "deaths", "returns", "items", "connections", "other"];

fn valid_options(values: &[impl AsRef<str>], options: &[&str]) -> bool {
    let mut seen = BTreeSet::new();
    values.iter().all(|value| options.contains(&value.as_ref()) && seen.insert(value.as_ref()))
}

pub(super) fn topic_filter(input: Option<&str>) -> Result<Option<String>> {
    let Some(input) = input else { return Ok(None) };
    let topics: Vec<_> = input.split_terminator(',').collect();
    if input.ends_with(',') || !valid_options(&topics, TOPICS) {
        return Err(invalid());
    }
    Ok((topics.len() != TOPICS.len()).then(|| serde_json::json!(topics).to_string()))
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    revision: i64,
    sources: Vec<String>,
    topics: Vec<String>,
    log_categories: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            revision: 0,
            sources: vec!["events".into(), "commands".into()],
            topics: TOPICS.iter().map(|&s| s.into()).collect(),
            log_categories: native_log::CATEGORIES.iter().map(|&s| s.into()).collect(),
        }
    }
}

fn load(db: &Connection, player: i64) -> Result<Settings> {
    let raw: Option<String> = db.query_row("SELECT settings FROM console_preferences WHERE player=?1",
        [player], |r| r.get(0)).optional()?;
    raw.map_or_else(|| Ok(Settings::default()), |json| {
        serde_json::from_str(&json).map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Console preferences unavailable."))
    })
}

pub async fn get(State(app): State<App>, headers: HeaderMap) -> Result<Json<Settings>> {
    let player = auth::user(&app, &headers).await?.id;
    app.db(move |db| load(db, player).map(Json)).await
}

pub async fn save(State(app): State<App>, headers: HeaderMap, Json(mut next): Json<Settings>) -> Result<Json<Settings>> {
    let player = auth::writer(&app, &headers).await?.id;
    if !valid_options(&next.sources, &["events", "commands", "log"])
        || !valid_options(&next.topics, TOPICS) || !valid_options(&next.log_categories, &native_log::CATEGORIES) {
        return Err(invalid());
    }
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if load(&tx, player)?.revision != next.revision {
            return Err(ApiError(StatusCode::CONFLICT, "Console filters changed in another session."));
        }
        next.revision += 1;
        tx.execute("INSERT INTO console_preferences(player,settings) VALUES (?1,?2)
            ON CONFLICT(player) DO UPDATE SET settings=excluded.settings", params![player, serde_json::json!(next).to_string()])?;
        tx.commit()?;
        Ok(Json(next))
    }).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{router, tests::fixture};
    use axum::{body::{Body, to_bytes}, http::Request};
    use serde_json::{Value, json};
    use tower::ServiceExt;

    #[tokio::test]
    async fn preferences_belong_to_the_viewer_and_reject_stale_writes() {
        let (_temp, app, friend) = fixture().await;
        let owner = auth::random();
        let owner_hash = auth::digest(&owner);
        app.db(move |db| {
            db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [owner_hash])?;
            Ok(())
        }).await.unwrap();
        let api = router(app);
        let request = async |method: &str, token: &str, csrf: &str, body: Value| {
            let req = Request::builder().method(method).uri("/api/preferences/console")
                .header("content-type", "application/json").header("x-csrf-token", csrf)
                .header("cookie", format!("sroster_session={token}")).body(Body::from(body.to_string())).unwrap();
            let result = api.clone().oneshot(req).await.unwrap();
            (result.status(), serde_json::from_slice::<Value>(&to_bytes(result.into_body(), 4096).await.unwrap()).unwrap())
        };
        let initial = json!(Settings::default());
        let selected = json!({"revision":0,"sources":["events","log"],"topics":["deaths","rare_items"],"log_categories":[]});
        assert_eq!(request("GET", "", "", Value::Null).await.0, 401);
        assert_eq!(request("GET", &friend, "", Value::Null).await.1, initial);
        assert_eq!(request("PUT", &friend, "", selected.clone()).await.0, 403);
        for (key, value) in [("topics",json!(["death"])),("topics",json!(["deaths","deaths"])),
            ("sources",json!(["public"])), ("log_categories",json!(["phbot"]))] {
            let mut invalid = selected.clone();
            invalid[key] = value;
            assert_eq!(request("PUT", &friend, "fixture-csrf", invalid).await.0, 400);
        }
        let saved = request("PUT", &friend, "fixture-csrf", selected.clone()).await;
        assert_eq!(saved.0, 200);
        assert_eq!(saved.1["revision"], 1);
        assert_eq!(request("GET", &friend, "", Value::Null).await.1, saved.1);
        assert_eq!(request("GET", &owner, "", Value::Null).await.1, initial);
        assert_eq!(request("PUT", &friend, "fixture-csrf", selected).await.0, 409);
        let empty = json!({"revision":1,"topics":[],"sources":[],"log_categories":[]});
        assert_eq!(request("PUT", &friend, "fixture-csrf", empty).await.1["topics"], json!([]));
    }

    #[tokio::test]
    async fn critical_topics_select_before_the_limit_with_the_same_access_and_clear_cursor() {
        let (_temp, app, friend) = fixture().await;
        app.db(|db| {
            db.execute_batch("INSERT INTO character_events(character,event_key,at,kind) VALUES
                (1,'rare',unixepoch()-120,'drop'),(1,'death',unixepoch()-130,'death'),
                (1,'level',unixepoch()-125,'level_up'),(1,'ordinary',unixepoch()-115,'drop');
                INSERT INTO drop_items(event,source,facts) SELECT id,'equipment','{\"rare\":true}' FROM character_events WHERE event_key='rare';
                INSERT INTO native_console_log(character,owner,installation,at,category,kind) VALUES
                (1,1,1,unixepoch()-100,'town','return_to_town_plugin'),(1,1,1,unixepoch()-90,'other','town_loaded');
                WITH RECURSIVE noise(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM noise WHERE i<60)
                INSERT INTO character_events(character,event_key,at,kind) SELECT 1,'noise'||i,unixepoch()-i,'gold' FROM noise;")?;
            Ok(())
        }).await.unwrap();
        let api = router(app.clone());
        let request = async |params: &str| {
            let req = Request::get(format!("/api/console?source=all&log_categories=town,other&character=1&{params}"))
                .header("cookie", format!("sroster_session={friend}")).body(Body::empty()).unwrap();
            let response = api.clone().oneshot(req).await.unwrap();
            (response.status(), serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 40_000).await.unwrap()).unwrap())
        };
        let unfiltered = request("").await.1;
        assert_eq!(unfiltered["events"].as_array().unwrap().len(), 50);
        assert!(unfiltered["events"].as_array().unwrap().iter().all(|row| row["kind"] == "gold"));
        let topics = "topics=rare_items,levels,deaths,returns";
        let (status, critical) = request(topics).await;
        assert_eq!(status, 200);
        let rows = critical["events"].as_array().unwrap();
        assert_eq!(rows.iter().map(|row| row["kind"].as_str().unwrap()).collect::<Vec<_>>(),
            ["return_to_town_plugin","rare_drop","level_up","death"]);
        let cursor = format!("{}.{}", rows[0]["at"], rows[0]["id"]);
        assert_eq!(request(&format!("{topics}&after={cursor}")).await.1["events"], json!([]));
        assert_eq!(request("topics=").await.1["events"], json!([]));
        for invalid in ["topics=raw", "topics=levels,", "topics=returns,returns"] {
            assert_eq!(request(invalid).await.0, 400);
        }
        use futures_util::StreamExt;
        use tokio_tungstenite::{connect_async, tungstenite::client::IntoClientRequest};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(axum::serve(listener, api.clone()).into_future());
        let mut handshake = format!("ws://{address}/api/console/live?source=all&log_categories=town,other&character=1&{topics}")
            .into_client_request().unwrap();
        handshake.headers_mut().insert("cookie", format!("sroster_session={friend}").parse().unwrap());
        handshake.headers_mut().insert("origin", app.origin.parse().unwrap());
        let (mut socket, _) = connect_async(handshake).await.unwrap();
        let next = async |socket: &mut tokio_tungstenite::WebSocketStream<_>| {
            let frame = tokio::time::timeout(std::time::Duration::from_secs(2), socket.next()).await.unwrap().unwrap().unwrap();
            serde_json::from_str::<Value>(frame.to_text().unwrap()).unwrap()
        };
        assert_eq!(next(&mut socket).await, critical);
        app.db(|db| {
            db.execute("INSERT INTO character_events(character,event_key,at,kind) VALUES(1,'new',unixepoch(),'death')", [])?;
            Ok(())
        }).await.unwrap();
        let _ = app.view_changes.send(crate::live::Change::HistoryEvents(1));
        let updated = next(&mut socket).await;
        assert_eq!(updated["events"][0]["kind"], "death");
        assert_eq!(updated, request(topics).await.1);
        app.db(|db| { db.execute("DELETE FROM sroster_friendgrant", [])?; Ok(()) }).await.unwrap();
        let _ = app.view_changes.send(crate::live::Change::HistoryEvents(1));
        assert_eq!(next(&mut socket).await["events"], json!([]));
        assert_eq!(request(topics).await.1["events"], json!([]));
        server.abort();
    }
}
