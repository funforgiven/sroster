use crate::{
    auth,
    commands::{SHARED_PICK_RECEIPT, receipt_status_sql},
    db::{ApiError, App, Result},
    history::EVENT_ACCOUNT,
    items::DROP_EVENT_KIND,
    live::{Change, send},
    roster::VISIBLE,
};
use axum::{
    Json,
    extract::{Query, State, WebSocketUpgrade, ws::{CloseFrame, Message, WebSocket, close_code}},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::HashMap, time::Duration};
use tokio::{sync::broadcast::error::RecvError, time::MissedTickBehavior};

pub(crate) mod native_log;
pub(crate) mod preferences;

#[derive(Deserialize)]
pub struct Filter {
    cache_scope: Option<String>,
    source: Option<String>,
    character: Option<i64>,
    after: Option<String>,
    log_categories: Option<String>,
    topics: Option<String>,
}

fn invalid() -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, "Invalid console filter.")
}

#[derive(Deserialize)]
pub struct UniqueFilter {
    character: Option<i64>,
}

#[derive(Serialize)]
struct UniqueAnnouncement {
    id: i64,
    at: i64,
    server: String,
    name: String,
    reporters: Vec<Reporter>,
}

#[derive(Serialize)]
struct Reporter {
    id: i64,
    name: String,
}

const UNIQUE_SECONDS: i64 = 2;
const UNIQUE_ROWS: usize = 2000;

pub async fn uniques(
    State(app): State<App>, headers: HeaderMap, Query(filter): Query<UniqueFilter>,
) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    app.db(move |db| unique_snapshot(db, viewer, filter.character).map(Json)).await
}

pub(crate) fn unique_snapshot(db: &Connection, viewer: i64, character: Option<i64>) -> Result<Value> {
    let mut stmt = db.prepare(&format!("SELECT e.id,e.at,c.server,e.label,c.id,c.name
        FROM character_events e JOIN sroster_character c ON c.id=e.character
        WHERE e.kind='unique' AND e.label IS NOT NULL AND e.at>=unixepoch()-86400
          AND e.private_owner IS NULL AND {VISIBLE} AND (c.owner_id=?1 OR e.account IS c.account_id)
          AND (?2 IS NULL OR c.id=?2)
        ORDER BY e.at DESC,e.id DESC LIMIT ?3"))?;
    let sightings = stmt.query_map(params![viewer, character, UNIQUE_ROWS as i64 + 1], |r| Ok((
        r.get::<_, i64>(0)?,r.get::<_, i64>(1)?,r.get::<_, String>(2)?,r.get::<_, String>(3)?,
        Reporter { id:r.get(4)?,name:r.get(5)? },
    )))?.collect::<rusqlite::Result<Vec<_>>>()?;
    let clipped = sightings.get(UNIQUE_ROWS).map(|row| row.1 + UNIQUE_SECONDS);
    let mut recent = HashMap::<(String, String), usize>::new();
    let mut announcements = Vec::<UniqueAnnouncement>::new();
    for (id, at, server, name, reporter) in sightings.into_iter().rev() {
        if clipped.is_some_and(|cutoff| at <= cutoff) { continue; }
        let key = (server.clone(), name.clone());
        if let Some(row) = recent.get(&key).and_then(|&index| announcements.get_mut(index))
            && at - row.at <= UNIQUE_SECONDS && !row.reporters.iter().any(|seen| seen.id == reporter.id)
        {
            row.reporters.push(reporter);
        } else {
            recent.insert(key, announcements.len());
            announcements.push(UniqueAnnouncement { id, at, server, name, reporters: vec![reporter] });
        }
    }
    // The phBot callback supplies a name. This bounds correlation without
    // treating a reporter's current position as the spawn location.
    announcements.reverse();
    announcements.truncate(50);
    Ok(json!({"announcements":announcements}))
}

pub async fn list(
    State(app): State<App>,
    headers: HeaderMap,
    Query(filter): Query<Filter>,
) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    Ok(Json(entries(&app, viewer, FilterQuery::try_from(filter)?).await?))
}

#[derive(Clone)]
struct FilterQuery {
    character: Option<i64>,
    events: bool,
    commands: bool,
    log_categories: String,
    topics: Option<String>,
    cursor: (i64, i64),
}

impl TryFrom<Filter> for FilterQuery {
    type Error = ApiError;

    fn try_from(filter: Filter) -> Result<Self> {
        let source = filter.source.as_deref().unwrap_or("all");
        if !matches!(source, "all" | "events" | "commands" | "log") {
            return Err(invalid());
        }
        let cursor = match filter.after {
            Some(cursor) => {
                let (at, sequence) = cursor.split_once('.').ok_or_else(invalid)?;
                (at.parse().map_err(|_| invalid())?, sequence.parse().map_err(|_| invalid())?)
            }
            None => (0, 0),
        };
        Ok(Self {
            character: filter.character,
            events: matches!(source, "all" | "events"),
            commands: matches!(source, "all" | "commands"),
            log_categories: native_log::category_filter(filter.log_categories.as_deref(), source == "log")?,
            topics: preferences::topic_filter(filter.topics.as_deref())?,
            cursor,
        })
    }
}

impl FilterQuery {
    fn affected(&self, change: Change) -> bool {
        let character = match change {
            Change::HistoryEvents(character) if self.events => character,
            Change::Commands(character) if self.commands => character,
            Change::ConsoleLog(character) if self.log_categories != "[]" => character,
            _ => return false,
        };
        self.character.is_none_or(|target| target == character)
    }
}

async fn entries(app: &App, viewer: i64, filter: FilterQuery) -> Result<Value> {
    let FilterQuery { character, events, commands, log_categories, topics, cursor: (at, sequence) } = filter;
    let receipt_status = receipt_status_sql();
    // Keep existing event and command cursor IDs. Native log IDs occupy the negative range.
    let sql=format!("WITH visible AS (
        SELECT c.id,c.name,c.server,c.account_id,c.installation_id,c.owner_id,c.owner_id=?1 AS owned FROM sroster_character c
        WHERE {VISIBLE} AND (?2 IS NULL OR c.id=?2)
    ), activity AS (
        SELECT e.id*2 AS sequence,e.at,c.id,c.name,c.server,'event' AS source,{DROP_EVENT_KIND} AS kind,e.label,e.amount,e.previous,NULL AS status,t.elapsed,
               NULL AS category,NULL AS x,NULL AS y,NULL AS sp,NULL AS version,NULL AS python_version,NULL AS arrival_observed
        FROM visible c JOIN character_events e ON e.character=c.id
        LEFT JOIN character_level_times t ON t.event=e.id
        LEFT JOIN drop_items d ON d.event=e.id
        WHERE ?3 AND (c.owned OR e.account IS c.account_id) AND {EVENT_ACCOUNT} AND e.at>=unixepoch()-86400
          AND e.private_owner IS NULL AND e.kind NOT IN ('bot_start','bot_stop','no_progress','stall_sale','entitlement_ending','party_loot')
        UNION ALL
        SELECT g.rowid*2+1,coalesce(g.completed,g.created),c.id,c.name,c.server,'command',g.action,NULL,NULL,NULL,
        {receipt_status},NULL,NULL,NULL,NULL,NULL,NULL,NULL,g.arrival_observed
        FROM visible c JOIN gameplay_commands g ON g.target=c.id LEFT JOIN command_accounts a ON a.command=g.id
        WHERE ?4 AND (c.owned OR (a.command IS NOT NULL AND a.account IS c.account_id))
          AND (NOT {SHARED_PICK_RECEIPT} OR (c.owned AND g.actor=?1))
          AND coalesce(g.completed,g.created)>=unixepoch()-86400
        UNION ALL
        SELECT n.id-4503599627370496,n.at,c.id,c.name,c.server,'log',n.kind,n.label,n.amount,NULL,NULL,NULL,
            n.category,n.x,n.y,n.sp,n.version,n.python_version,NULL
        FROM visible c JOIN native_console_log n ON n.character=c.id AND n.owner=c.owner_id
            AND n.installation=c.installation_id AND n.account IS c.account_id
        JOIN sroster_installation i ON i.id=n.installation AND i.revoked_at IS NULL
        WHERE n.at>=unixepoch()-86400 AND n.category IN (SELECT value FROM json_each(?7))
    )
    SELECT * FROM activity WHERE (at,sequence)>(?5,?6) AND (?8 IS NULL OR
        CASE
          WHEN source='event' AND kind='rare_drop' THEN 'rare_items'
          WHEN source='event' AND kind IN ('drop','item_pickup') THEN 'items'
          WHEN (source='event' AND kind IN ('level_up','level_down','job_level_up','job_level_down','job_reset'))
            OR (source='log' AND kind='character_level_up') THEN 'levels'
          WHEN source='event' AND kind IN ('death','transport_death') THEN 'deaths'
          WHEN (source='command' AND kind='return_to_town') OR
               (source='log' AND kind IN ('return_to_town_plugin','return_to_town_native')) THEN 'returns'
          WHEN source='event' AND kind IN ('first_report','reconnected','offline','game_disconnect','back_in_game','login_queue') THEN 'connections'
          ELSE 'other'
        END IN (SELECT value FROM json_each(?8))) ORDER BY at DESC,sequence DESC LIMIT 50");
    app.db(move|db|{
        let tx=db.transaction()?;
        let mut statement=tx.prepare(&sql)?;
        let rows=statement.query_map(params![viewer,character,events,commands,at,sequence,log_categories,topics], |r| {
            let mut row = json!({
                "id":r.get::<_,i64>(0)?,"at":r.get::<_,i64>(1)?,"character_id":r.get::<_,i64>(2)?,
                "character":r.get::<_,String>(3)?,"server":r.get::<_,String>(4)?,"source":r.get::<_,String>(5)?,
                "kind":r.get::<_,String>(6)?,"label":r.get::<_,Option<String>>(7)?,"amount":r.get::<_,Option<i64>>(8)?,
                "previous":r.get::<_,Option<i64>>(9)?,"status":r.get::<_,Option<String>>(10)?,"elapsed_seconds":r.get::<_,Option<i64>>(11)?
            });
            if let Some(category) = r.get::<_,Option<String>>(12)? {
                row["category"] = json!(category);
                row["x"] = json!(r.get::<_,Option<i64>>(13)?);
                row["y"] = json!(r.get::<_,Option<i64>>(14)?);
                if let Some(sp) = r.get::<_,Option<i64>>(15)? { row["sp"] = json!(sp); }
                if let Some(version) = r.get::<_,Option<String>>(16)? { row["version"] = json!(version); }
                if let Some(python) = r.get::<_,Option<String>>(17)? { row["python_version"] = json!(python); }
            }
            if let Some(observed) = r.get::<_,Option<bool>>(18)? { row["arrival_observed"] = json!(observed); }
            Ok(row)
        })?;
        let mut snapshot = json!({"events": rows.collect::<rusqlite::Result<Vec<_>>>()?});
        if log_categories != "[]" {
            snapshot["native_log_status"] = json!(native_log::availability(&tx, viewer, character)?);
        }
        Ok(snapshot)
    }).await
}

pub async fn upgrade(
    State(app): State<App>, headers: HeaderMap, Query(mut filter): Query<Filter>, ws: WebSocketUpgrade,
) -> Result<Response> {
    if headers.get(header::ORIGIN).map(|value| value.as_bytes()) != Some(app.origin.as_bytes()) {
        return Err(ApiError(StatusCode::FORBIDDEN, "WebSocket origin rejected."));
    }
    auth::user_with_scope(&app, &headers, filter.cache_scope.take()).await?;
    let filter = FilterQuery::try_from(filter)?;
    Ok(ws.max_message_size(1024).max_frame_size(1024)
        .on_upgrade(move |socket| stream(socket, app, headers, filter)).into_response())
}

async fn stream(mut socket: WebSocket, app: App, headers: HeaderMap, filter: FilterQuery) {
    let mut reports = app.changes.subscribe();
    let mut changes = app.view_changes.subscribe();
    let mut recheck = tokio::time::interval(Duration::from_secs(5));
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
        let Ok(next) = entries(&app, viewer.id, filter.clone()).await else { return; };
        if previous.as_ref() != Some(&next) {
            if !send(&mut socket, Message::Text(next.to_string().into())).await { return; }
            previous = Some(next);
        }
        loop {
            tokio::select! {
                _ = recheck.tick() => break,
                result = reports.changed() => {
                    if result.is_err() { return; }
                    break;
                }
                change = changes.recv() => match change {
                    Ok(change) if filter.affected(change) => break,
                    Err(RecvError::Lagged(_)) => break,
                    Err(RecvError::Closed) => return,
                    Ok(_) => (),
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
mod tests {
    use super::*;
    use crate::{router, tests::fixture};
    use axum::{
        body::{Body, to_bytes},
        http::Request,
    };
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::{connect_async, tungstenite::{Message as ClientMessage, client::IntoClientRequest}};
    use tower::ServiceExt;

    #[tokio::test]
    async fn console_stream_updates_for_events_batch_receipts_and_scheduled_cancellation() {
        use tokio::net::{TcpListener, TcpStream};
        use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};
        use uuid::Uuid;

        type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
        async fn frame(socket: &mut Socket) -> Value {
            let message = tokio::time::timeout(Duration::from_secs(2), socket.next())
                .await.unwrap().unwrap().unwrap();
            serde_json::from_str(message.to_text().unwrap()).unwrap()
        }
        async fn entries(socket: &mut Socket) -> Value {
            let frame = frame(socket).await;
            assert!(frame["events"].is_array());
            frame["events"].clone()
        }

        let (_tmp, app, viewer) = fixture().await;
        let credential = format!("sroster_{}", auth::random());
        let digest = auth::digest(&credential);
        let at = chrono::Utc::now().timestamp() - 2;
        app.db(move |db| {
            db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
            db.execute("UPDATE sroster_character SET reported_at=?1,latest=json_object('bot_controls',json('true')) WHERE id=1", [at])?;
            db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
            db.execute("INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(2,'Private','Legion',1,1,CURRENT_TIMESTAMP,?1,'{}','[]')", [at])?;
            Ok(())
        }).await.unwrap();
        let api = router(app.clone());
        let browser = async |method: &str, path: &str, body: Value| {
            api.clone().oneshot(Request::builder().method(method).uri(path)
                .header("cookie", format!("sroster_session={viewer}"))
                .header("x-csrf-token", "fixture-csrf").header("content-type", "application/json")
                .body(Body::from(body.to_string())).unwrap()).await.unwrap()
        };
        let publish = async |path: &str, body: Value| {
            api.clone().oneshot(Request::post(path)
                .header("authorization", format!("Bearer {credential}"))
                .header("content-type", "application/json")
                .body(Body::from(body.to_string())).unwrap()).await.unwrap()
        };
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let service = api.clone();
        let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
        let open = async |query: &str| {
            let mut request = format!("ws://{address}/api/console/live?{query}").into_client_request().unwrap();
            request.headers_mut().insert("origin", app.origin.parse().unwrap());
            request.headers_mut().insert("cookie", format!("sroster_session={viewer}").parse().unwrap());
            connect_async(request).await.unwrap().0
        };
        let mut activity = open("source=events").await;
        let mut commands = open("source=commands&character=1").await;
        assert_eq!(entries(&mut activity).await, json!([]));
        assert_eq!(entries(&mut commands).await, json!([]));
        commands.send(ClientMessage::Text(r#"{"type":"heartbeat"}"#.into())).await.unwrap();
        assert_eq!(frame(&mut commands).await, json!({"type":"heartbeat"}));

        let native = |name: &str, label: &str| json!({"server":"Legion","name":name,"at":at,
            "events":[{"id":Uuid::new_v4(),"at":at,"kind":"unique","label":label}]});
        let event = native("Blade", "Tiger Girl");
        assert_eq!(publish("/v1/events", event.clone()).await.status(), StatusCode::NO_CONTENT);
        let events = entries(&mut activity).await;
        assert_eq!(events[0]["label"], "Tiger Girl");
        assert_eq!(publish("/v1/events", event).await.status(), StatusCode::NO_CONTENT);
        assert_eq!(publish("/v1/events", native("Private", "Private sighting")).await.status(), StatusCode::NO_CONTENT);
        assert!(tokio::time::timeout(Duration::from_millis(150), commands.next()).await.is_err());

        let batch = json!({"action":"start_bot","targets":[{"character":1,"request_id":Uuid::new_v4()}]});
        let response = browser("POST", "/api/commands/batch", batch.clone()).await;
        assert_eq!(response.status(), StatusCode::ACCEPTED);
        let receipt: Value = serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap();
        let command = receipt["commands"][0]["id"].as_str().unwrap();
        let queued = entries(&mut commands).await;
        assert_eq!(queued.as_array().unwrap().len(), 1);
        assert_eq!(queued[0]["status"], "queued");
        assert_eq!(browser("POST", "/api/commands/batch", batch).await.status(), StatusCode::ACCEPTED);
        let target = json!({"server":"Legion","name":"Blade"});
        assert_eq!(publish("/v1/commands/next", target.clone()).await.status(), StatusCode::OK);
        assert_eq!(entries(&mut commands).await[0]["status"], "dispatched");
        let mut acknowledged = target;
        acknowledged["success"] = json!(true);
        assert_eq!(publish(&format!("/v1/commands/{command}/ack"), acknowledged).await.status(), StatusCode::NO_CONTENT);
        assert_eq!(entries(&mut commands).await[0]["status"], "done");
        assert!(tokio::time::timeout(Duration::from_millis(150), activity.next()).await.is_err());

        let schedule = Uuid::new_v4();
        let now = chrono::Utc::now().timestamp();
        let targets = app.db(move |db| {
            db.execute("INSERT INTO schedules VALUES(?1,2,1,'stop_bot',0,127,'UTC',1,1,?2,NULL,NULL)",
                params![schedule.to_string(), now])?;
            let targets = crate::schedules::tick(db, now)?;
            assert!(crate::schedules::tick(db, now)?.targets.is_empty());
            Ok(targets)
        }).await.unwrap();
        assert_eq!(targets.targets.iter().copied().collect::<Vec<_>>(), [1]);
        targets.notify(&app);
        let scheduled = entries(&mut commands).await;
        assert!(scheduled.as_array().unwrap().iter().any(|row| row["kind"] == "stop_bot" && row["status"] == "queued"));
        let paused = browser("PATCH", &format!("/api/schedules/{schedule}"), json!({"revision":1,"enabled":false})).await;
        assert_eq!(paused.status(), StatusCode::OK);
        let updated = entries(&mut commands).await;
        assert!(updated.as_array().unwrap().iter().any(|row| row["kind"] == "stop_bot" && row["status"] == "cancelled"));

        let ordinary = browser("GET", "/api/console?source=commands&character=1", Value::Null).await;
        let body: Value = serde_json::from_slice(&to_bytes(ordinary.into_body(), 8192).await.unwrap()).unwrap();
        assert_eq!(body["events"], updated);
        let mut reconnected = open("source=commands&character=1").await;
        assert_eq!(entries(&mut reconnected).await, updated);
        app.db(|db| {
            db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?;
            Ok(())
        }).await.unwrap();
        app.notify();
        assert_eq!(entries(&mut activity).await, json!([]));
        assert_eq!(entries(&mut commands).await, json!([]));
        assert_eq!(entries(&mut reconnected).await, json!([]));
        let session_digest = auth::digest(&viewer);
        app.db(move |db| {
            db.execute("DELETE FROM web_sessions WHERE digest=?1", [session_digest])?;
            Ok(())
        }).await.unwrap();
        app.notify();
        let closed = tokio::time::timeout(Duration::from_secs(2), reconnected.next())
            .await.unwrap().unwrap().unwrap();
        assert!(matches!(closed, ClientMessage::Close(Some(close))
            if close.code == tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode::Policy));
        assert_eq!(browser("GET", "/api/console?source=commands&character=1", Value::Null).await.status(),
            StatusCode::UNAUTHORIZED);
        server.abort();
    }

    #[tokio::test]
    async fn fast_native_batches_retry_across_report_rollover_and_keep_console_access_and_cursors() {
        let (_temp, app, reader) = fixture().await;
        let token = format!("sroster_{}", auth::random());
        let hash = auth::digest(&token);
        let at = chrono::Utc::now().timestamp() - 15;
        let session = "a".repeat(32);
        app.db(move |db| {
            db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [hash])?;
            db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
            db.execute("INSERT INTO sroster_character
                (id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(2,'Bard','Legion',1,1,CURRENT_TIMESTAMP,?1,'{}','[]')", [at])?;
            Ok(())
        }).await.unwrap();
        let api = router(app.clone());
        let post = async |path: &str, body: Value| {
            api.clone().oneshot(Request::post(path)
                .header("authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(Body::from(body.to_string())).unwrap()).await.unwrap()
        };
        let read_snapshot = async |query: &str| {
            let response = api.clone().oneshot(Request::get(format!("/api/console?{query}"))
                .header("cookie", format!("sroster_session={reader}"))
                .body(Body::empty()).unwrap()).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 16_384).await.unwrap()).unwrap()
        };
        let read = async |query: &str| {
            read_snapshot(query).await["events"].as_array().unwrap().clone()
        };
        let report = |anchor| json!({"version":1,"server":"Legion","name":"Blade","level":114,
            "at":anchor,"game_session":session,"game_account_id":17,"native_log_available":true});
        let now = post("/v1/report", report(at)).await;
        assert_eq!(now.status(), StatusCode::NO_CONTENT);
        assert_eq!(now.headers().get(native_log::CAPABILITY_HEADER).unwrap(), "1");
        assert_eq!(now.headers().get(native_log::NAVIGATION_HEADER).unwrap(), "1");
        assert_eq!(now.headers().get(native_log::SCRIPT_TELEPORT_HEADER).unwrap(), "1");
        let activity = read("source=all").await;
        assert!(read_snapshot("source=all").await.get("native_log_status").is_none());
        assert!(read_snapshot("source=log&log_categories=").await.get("native_log_status").is_none());
        assert_eq!(read_snapshot("source=log").await, json!({"events":[],"native_log_status":"available"}));
        assert_eq!(read_snapshot("source=log&character=2").await,
            json!({"events":[],"native_log_status":"unavailable"}));
        app.db(|db| {
            db.execute("INSERT INTO sroster_friendgrant(access,character_id,grantee_id) VALUES('read',2,2)", [])?;
            Ok(())
        }).await.unwrap();
        assert_eq!(read_snapshot("source=log").await, json!({"events":[],"native_log_status":"partial"}));
        assert_eq!(read_snapshot("source=log&character=2").await,
            json!({"events":[],"native_log_status":"unconfirmed"}));
        app.db(|db| {
            db.execute("DELETE FROM sroster_friendgrant WHERE character_id=2 AND grantee_id=2", [])?;
            Ok(())
        }).await.unwrap();

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(axum::serve(listener, router(app.clone())).into_future());
        let mut request = format!("ws://127.0.0.1:{port}/api/console/live?source=log&character=1&log_categories=walking")
            .into_client_request().unwrap();
        request.headers_mut().insert("origin", app.origin.parse().unwrap());
        request.headers_mut().insert("cookie", format!("sroster_session={reader}").parse().unwrap());
        let (mut stream, _) = connect_async(request).await.unwrap();
        async fn snapshot<S>(stream: &mut S) -> Value
        where S: futures_util::Stream<Item = std::result::Result<tokio_tungstenite::tungstenite::Message,
            tokio_tungstenite::tungstenite::Error>> + Unpin {
            let message = tokio::time::timeout(Duration::from_secs(1), stream.next()).await.unwrap().unwrap().unwrap();
            serde_json::from_str(message.to_text().unwrap()).unwrap()
        }
        let filter = "source=log&character=1&log_categories=walking";
        assert_eq!(snapshot(&mut stream).await, json!({"events":[],"native_log_status":"available"}));

        let mut batch = json!({"server":"Legion","name":"Blade","at":at,"game_session":session,
            "batch_id":"b".repeat(32),"entries":[{"kind":"walk","x":9,"y":-2},{"kind":"gold_pickup","amount":21}]});
        let path = "/v1/telemetry/console";
        let mut wrong = batch.clone();
        wrong["game_session"] = json!("c".repeat(32));
        assert_eq!(post(path, wrong).await.status(), StatusCode::CONFLICT);
        let mut invalid = batch.clone();
        invalid["entries"][1]["amount"] = json!(0);
        assert_eq!(post(path, invalid).await.status(), StatusCode::BAD_REQUEST);
        assert!(read("source=log").await.is_empty());
        assert_eq!(post(path, batch.clone()).await.status(), StatusCode::NO_CONTENT);
        let rows = read("source=log&character=1").await;
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["kind"], "gold_pickup");
        assert_eq!(rows[1]["x"], 9);
        assert!(rows[0]["at"].as_i64().unwrap() > at);
        assert_eq!(snapshot(&mut stream).await, json!({"events":[rows[1].clone()],"native_log_status":"available"}));
        let mut with_walking = vec![rows[1].clone()];
        with_walking.extend_from_slice(&activity);
        assert_eq!(read("source=all&log_categories=walking").await, with_walking);
        assert_eq!(read("source=all").await, activity);

        assert_eq!(post("/v1/report", report(at + 1)).await.status(), StatusCode::NO_CONTENT);
        assert_eq!(post(path, batch.clone()).await.status(), StatusCode::CONFLICT);
        batch["at"] = json!(at + 1);
        let mut replay = batch.clone();
        replay["entries"][1]["amount"] = json!(99);
        assert_eq!(post(path, replay).await.status(), StatusCode::NO_CONTENT);
        assert_eq!(read("source=log").await, rows);

        batch["batch_id"] = json!("c".repeat(32));
        batch["entries"] = json!([{"kind":"experience_gain","amount":107,"sp":0}]);
        assert_eq!(post(path, batch.clone()).await.status(), StatusCode::NO_CONTENT);
        let after = format!("source=log&after={}.{}", rows[0]["at"], rows[0]["id"]);
        let new_rows = read(&after).await;
        assert_eq!(new_rows.len(), 1);
        assert_eq!(new_rows[0]["sp"], 0);

        batch["batch_id"] = json!("d".repeat(32));
        batch["entries"] = json!([{"kind":"movement_obstacle","text":"unqualified text"}]);
        assert_eq!(post(path, batch.clone()).await.status(), StatusCode::UNPROCESSABLE_ENTITY);
        batch["entries"] = json!([{"kind":"script_teleport","label":"Unverified destination"}]);
        assert_eq!(post(path, batch.clone()).await.status(), StatusCode::UNPROCESSABLE_ENTITY);
        batch["entries"] = json!([{"kind":"movement_obstacle"},{"kind":"script_teleport"}]);
        assert_eq!(post(path, batch.clone()).await.status(), StatusCode::NO_CONTENT);
        assert_eq!(post(path, batch.clone()).await.status(), StatusCode::NO_CONTENT);
        let walking = read("source=log&character=1&log_categories=walking").await;
        assert_eq!(walking.len(), 3);
        assert_eq!(walking[0]["kind"], "script_teleport");
        assert!(walking[0]["label"].is_null());
        assert!(walking[0]["x"].is_null());
        assert!(walking[0]["y"].is_null());
        assert_eq!(walking[1]["kind"], "movement_obstacle");
        assert_eq!(walking[2]["kind"], "walk");
        assert_eq!(read("source=log&character=1&log_categories=gold").await, vec![rows[0].clone()]);
        assert_eq!(snapshot(&mut stream).await, json!({"events":walking,"native_log_status":"available"}));

        let mut unavailable = report(at + 2);
        unavailable["native_log_available"] = json!(false);
        assert_eq!(post("/v1/report", unavailable).await.status(), StatusCode::NO_CONTENT);
        let retained = snapshot(&mut stream).await;
        assert_eq!(retained, json!({"events":walking,"native_log_status":"unavailable"}));
        assert_eq!(read_snapshot(filter).await, retained);
        assert_eq!(post("/v1/report", report(at + 3)).await.status(), StatusCode::NO_CONTENT);
        assert_eq!(snapshot(&mut stream).await, json!({"events":walking,"native_log_status":"available"}));
        app.db(|db| {
            assert_eq!(db.execute("UPDATE social_frames SET game_disconnected_at=unixepoch() WHERE character=1", [])?, 1);
            Ok(())
        }).await.unwrap();
        app.notify();
        assert_eq!(snapshot(&mut stream).await, retained);
        let mut reconnected = report(at + 4);
        reconnected["game_session"] = json!("e".repeat(32));
        assert_eq!(post("/v1/report", reconnected).await.status(), StatusCode::NO_CONTENT);
        assert_eq!(snapshot(&mut stream).await, json!({"events":walking,"native_log_status":"available"}));
        app.db(|db| {
            db.execute("UPDATE sroster_character SET received_at=datetime('now','-91 seconds') WHERE id=1", [])?;
            Ok(())
        }).await.unwrap();
        app.notify();
        assert_eq!(snapshot(&mut stream).await, retained);

        app.db(|db| {
            db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
            Ok(())
        }).await.unwrap();
        app.notify();
        assert_eq!(snapshot(&mut stream).await, json!({"events":[],"native_log_status":"unavailable"}));
        assert!(read("source=log").await.is_empty());
        app.db(|db| {
            db.execute("UPDATE sroster_installation SET revoked_at=CURRENT_TIMESTAMP WHERE id=1", [])?;
            Ok(())
        }).await.unwrap();
        assert_eq!(post(path, batch).await.status(), StatusCode::UNAUTHORIZED);
        server.abort();
    }

    #[tokio::test]
    async fn native_logs_follow_report_scope_source_categories_and_clear_cursor() {
        let (_tmp, app, friend) = fixture().await;
        let owner = auth::random();
        let owner_hash = auth::digest(&owner);
        let credential = format!("sroster_{}", auth::random());
        let hash = auth::digest(&credential);
        let at = chrono::Utc::now().timestamp() - 10;
        app.db(move |db| {
            db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [owner_hash])?;
            db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [hash])?;
            db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 20])?;
            Ok(())
        }).await.unwrap();
        let server = router(app.clone());
        let publish = async |at, native_log: Value| {
            let body = json!({"version":1,"server":"Legion","name":"Blade","level":114,"at":at,"native_log":native_log});
            server.clone().oneshot(Request::post("/v1/report")
                .header("authorization", format!("Bearer {credential}"))
                .header("content-type", "application/json")
                .body(Body::from(body.to_string())).unwrap()).await.unwrap().status()
        };
        let read = async |session: &str, path: &str| {
            let response = server.clone().oneshot(Request::get(path)
                .header("cookie", format!("sroster_session={session}"))
                .body(Body::empty()).unwrap()).await.unwrap();
            let status = response.status();
            let bytes = to_bytes(response.into_body(), 65536).await.unwrap();
            (status, serde_json::from_slice::<Value>(&bytes).unwrap())
        };
        let valid = json!([
            {"kind":"gold_pickup","amount":125},
            {"kind":"walk","x":-232,"y":107},
            {"kind":"gold_deposit","amount":240}
        ]);
        assert_eq!(publish(at, valid.clone()).await, 204);
        assert_eq!(publish(at, valid).await, 204);
        assert_eq!(publish(at + 1, json!([
            {"kind":"gold_pickup","amount":100},
            {"kind":"walk","x":-232,"y":107,"text":"synthetic credential"}
        ])).await, 204);
        let route = "/api/console?source=log";
        assert_eq!(read("", route).await.0, 401);
        assert_eq!(read(&friend, "/api/console?log_categories=gold,gold").await.0, 400);
        assert!(read(&owner, "/api/console").await.1["events"].as_array().unwrap().iter()
            .all(|row| row["source"] != "log"));
        let all = read(&friend, route).await.1;
        let rows = all["events"].as_array().unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0]["kind"], "gold_deposit");
        assert_eq!(rows[1]["x"], -232);
        assert_eq!(rows[2]["amount"], 125);
        let after = format!("/api/console?source=log&after={}.{}", rows[1]["at"], rows[1]["id"]);
        assert_eq!(read(&friend, &after).await.1["events"], json!([rows[0]]));
        assert_eq!(read(&friend, "/api/console?source=log&log_categories=walking").await.1["events"], json!([rows[1]]));
        assert_eq!(read(&friend, "/api/console?source=log&log_categories=").await.1["events"], json!([]));
        let progress = json!([
            {"kind":"experience_gain","amount":12345678,"sp":0},
            {"kind":"character_level_up"},
            {"kind":"mastery_level_up","label":"Cold","amount":112},
            {"kind":"skill_level_up"},
            {"kind":"return_to_town_plugin"},
            {"kind":"town_loaded"},
            {"kind":"plugin_loaded","label":"DiskPlugin","version":"1.2.03","python_version":"3.8.10"},
            {"kind":"plugin_connected"}
        ]);
        assert_eq!(publish(at + 2, progress.clone()).await, 204);
        assert_eq!(publish(at + 2, progress).await, 204);
        assert_eq!(publish(at + 3, json!([{"kind":"character_level_up","text":"unqualified log text"}])).await, 204);
        assert_eq!(publish(at + 4, json!([{"kind":"experience_gain","amount":5,"sp":9007199254740992i64}])).await, 204);
        assert_eq!(publish(at + 5, json!([{"kind":"skill_level_up","label":"Invalid\nlabel"}])).await, 204);
        assert_eq!(publish(at + 6, json!([{"kind":"plugin_connected","label":"relative/path"}])).await, 204);
        assert_eq!(publish(at + 7, json!([{"kind":"plugin_loaded","version":"1.2-preview","python_version":"3.8.10"}])).await, 204);
        assert_eq!(publish(at + 8, json!([{"kind":"plugin_connected","server":"Legion","name":"Another"}])).await, 204);
        let maintenance = json!([
            {"kind":"blacksmith_enter"},
            {"kind":"repair_item","label":"Jade bow"},
            {"kind":"storage_enter"},
            {"kind":"store_item"}
        ]);
        assert_eq!(publish(at + 9, maintenance.clone()).await, 204);
        assert_eq!(publish(at + 9, maintenance).await, 204);
        assert_eq!(publish(at + 10, json!([
            {"kind":"store_item","label":"Invalid\ntext"}
        ])).await, 204);
        let activity = read(&friend, "/api/console?source=log&log_categories=experience,skills").await.1;
        let activity = activity["events"].as_array().unwrap();
        assert_eq!(activity.len(), 4);
        assert_eq!(activity[0]["kind"], "skill_level_up");
        assert!(activity[0]["label"].is_null());
        assert_eq!(activity[1]["label"], "Cold");
        assert_eq!(activity[1]["amount"], 112);
        assert_eq!(activity[2]["kind"], "character_level_up");
        assert_eq!(activity[3]["amount"], 12345678);
        assert_eq!(activity[3]["sp"], 0);
        let town = read(&friend, "/api/console?source=log&log_categories=town").await.1;
        let town = town["events"].as_array().unwrap();
        assert_eq!(town.len(), 1);
        assert_eq!(town[0]["kind"], "return_to_town_plugin");
        let other = read(&friend, "/api/console?source=log&log_categories=other").await.1;
        let other = other["events"].as_array().unwrap();
        let kinds = other.iter().map(|row| row["kind"].as_str().unwrap()).collect::<Vec<_>>();
        assert_eq!(kinds, ["store_item", "storage_enter", "repair_item", "blacksmith_enter", "town_loaded"]);
        assert!(other[0]["label"].is_null());
        assert_eq!(other[2]["label"], "Jade bow");
        let plugins = read(&friend, "/api/console?source=log&log_categories=plugins").await.1;
        let plugins = plugins["events"].as_array().unwrap();
        assert_eq!(plugins.len(), 2);
        assert_eq!(plugins[0]["kind"], "plugin_connected");
        assert!(plugins[0]["label"].is_null());
        assert!(plugins[0].get("version").is_none());
        assert_eq!(plugins[1]["label"], "DiskPlugin");
        assert_eq!(plugins[1]["version"], "1.2.03");
        assert_eq!(plugins[1]["python_version"], "3.8.10");
        app.db(|db| {
            let latest: String = db.query_row("SELECT latest FROM sroster_character WHERE id=1", [], |r| r.get(0))?;
            assert!(!latest.contains("native_log"));
            assert!(!latest.contains("synthetic credential"));
            db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?;
            Ok(())
        }).await.unwrap();
        assert_eq!(read(&friend, route).await.1["events"], json!([]));
        app.db(|db| {
            db.execute("UPDATE sroster_installation SET revoked_at=CURRENT_TIMESTAMP WHERE id=1", [])?;
            Ok(())
        }).await.unwrap();
        assert_eq!(read(&owner, route).await.1["events"], json!([]));
    }

    #[tokio::test]
    async fn unique_announcements_group_current_visible_sightings_by_server_and_occurrence() {
        let (_tmp, app, friend) = fixture().await;
        let owner = auth::random();
        let hash = auth::digest(&owner);
        let at = chrono::Utc::now().timestamp() - 30;
        app.db(move |db| {
            db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [hash])?;
            db.execute_batch("INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples) VALUES
                (2,'Bard','Legion',1,1,CURRENT_TIMESTAMP,unixepoch(),'{}','[]'),
                (3,'Pilot','Other',1,1,CURRENT_TIMESTAMP,unixepoch(),'{}','[]');
                INSERT INTO sroster_friendgrant(access,character_id,grantee_id) VALUES('read',2,2);")?;
            db.execute("INSERT INTO character_events(character,event_key,at,kind,label) VALUES
                (1,'u1',?1,'unique','Tiger Girl'),(2,'u2',?1+1,'unique','Tiger Girl'),
                (3,'u3',?1+1,'unique','Tiger Girl'),(1,'u4',?1+1,'unique','Tiger Girl'),
                (2,'u5',?1+2,'unique','Tiger Girl'),(1,'u6',?1+8,'unique','Tiger Girl'),
                (1,'ignore',?1+8,'death','Tiger Girl')", [at])?;
            Ok(())
        }).await.unwrap();
        let api = router(app.clone());
        let read = async |session: &str, suffix: &str| {
            let response = api.clone().oneshot(Request::get(format!("/api/console/uniques{suffix}"))
                .header("cookie", format!("sroster_session={session}"))
                .body(Body::empty()).unwrap()).await.unwrap();
            assert_eq!(response.status(), 200);
            serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap()
        };
        let owned = read(&owner, "").await;
        assert_eq!(owned["announcements"].as_array().unwrap().len(), 4);
        assert_eq!(owned["announcements"][0]["at"], at + 8);
        let shared = read(&friend, "").await;
        let rows = shared["announcements"].as_array().unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[1]["reporters"].as_array().unwrap().len(), 2);
        assert_eq!(rows[2]["reporters"], json!([{"id":1,"name":"Blade"},{"id":2,"name":"Bard"}]));
        assert!(read(&friend, "?character=3").await["announcements"].as_array().unwrap().is_empty());
        app.db(|db| {
            db.execute("DELETE FROM sroster_friendgrant WHERE character_id=2", [])?;
            Ok(())
        }).await.unwrap();
        let after = read(&friend, "").await;
        assert!(after["announcements"].as_array().unwrap().iter().all(|row|
            row["reporters"] == json!([{"id":1,"name":"Blade"}])));
    }

    #[tokio::test]
    async fn console_merges_receipts_and_events_and_rechecks_scope_at_each_cursor() {
        let (_tmp, app, friend) = fixture().await;
        let server = router(app.clone());
        let owner = auth::random();
        let hash = auth::digest(&owner);
        app.db(move|db|{
            db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)",[hash])?;
            db.execute_batch("INSERT INTO character_events(character,event_key,at,kind) VALUES
                (1,'event',unixepoch(),'rare_drop'),(1,'command:cmd',unixepoch(),'bot_start');
                INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
                VALUES('cmd','key',1,1,1,'start_bot','done',unixepoch(),unixepoch()+60),('old','prior',1,1,1,'stop_bot','done',unixepoch(),unixepoch()+60);
                DELETE FROM command_accounts WHERE command='old'")?;
            Ok(())
        }).await.unwrap();
        let read = async |session: &str, path: &str| {
            let reply = server
                .clone()
                .oneshot(
                    Request::get(path)
                        .header("cookie", format!("sroster_session={session}"))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(reply.status(), 200);
            serde_json::from_slice::<Value>(&to_bytes(reply.into_body(), 65536).await.unwrap())
                .unwrap()
        };
        assert_eq!(
            read(&owner, "/api/console?source=commands").await["events"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        let page = read(&friend, "/api/console?character=1").await;
        let rows = page["events"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        let latest = &rows[0];
        let next = format!("/api/console?after={}.{}", latest["at"], latest["id"]);
        assert_eq!(read(&friend, &next).await["events"], json!([]));
        assert_eq!(
            read(&friend, "/api/console?source=commands").await["events"][0]["kind"],
            "start_bot"
        );
        assert_eq!(
            read(&friend, "/api/console?source=events").await["events"][0]["kind"],
            "rare_drop"
        );
        app.db(|db| {
            db.execute_batch("INSERT INTO sroster_gameaccount(id,server,number,owner_id) VALUES(6,'Legion',17,1);
             UPDATE sroster_character SET account_id=6 WHERE id=1;
             INSERT INTO character_events(character,account,event_key,at,kind,amount)
             VALUES(1,6,'queue:fixture',unixepoch(),'login_queue',60);")?;
            Ok(())
        }).await.unwrap();
        for viewer in [&owner, &friend] {
            assert_eq!(read(viewer, "/api/console?source=events").await["events"][0]["kind"], "login_queue");
        }
        app.db(|db|{db.execute_batch("INSERT INTO sroster_gameaccount(id,server,number,owner_id) VALUES (7,'Legion',8,1);
             UPDATE sroster_character SET account_id=7 WHERE id=1")?;Ok(())}).await.unwrap();
        assert_eq!(read(&friend, "/api/console").await["events"], json!([]));
        let owner_events = read(&owner, "/api/console?source=events").await;
        assert_eq!(owner_events["events"].as_array().unwrap().len(), 1);
        assert_eq!(owner_events["events"][0]["kind"], "rare_drop");
        assert_eq!(
            read(&friend, "/api/characters/1/commands").await["commands"],
            json!([])
        );
        assert_eq!(
            read(&owner, "/api/characters/1/commands").await["commands"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
    }
    #[tokio::test]
    async fn a_command_cannot_follow_a_character_to_a_different_game_account() {
        let (_tmp, app, _) = fixture().await;
        let credential = format!("sroster_{}", auth::random());
        let hash = auth::digest(&credential);
        app.db(move|db|{
            db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1",[hash])?;
            db.execute_batch("INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
                VALUES('pending','queued',1,1,1,'stop_bot','queued',unixepoch(),unixepoch()+60);
                INSERT INTO sroster_gameaccount(id,server,number,owner_id) VALUES (7,'Legion',8,1);
                UPDATE sroster_character SET account_id=7,latest=json_object('bot_controls',json('true')) WHERE id=1;")?;
            Ok(())
        }).await.unwrap();
        let req = Request::post("/v1/commands/next")
            .header("content-type", "application/json")
            .header("authorization", format!("Bearer {credential}"))
            .body(Body::from(
                json!({"server":"Legion","name":"Blade"}).to_string(),
            ))
            .unwrap();
        let reply = router(app.clone()).oneshot(req).await.unwrap();
        assert_eq!(reply.status(), 200);
        let payload: Value =
            serde_json::from_slice(&to_bytes(reply.into_body(), 1024).await.unwrap()).unwrap();
        assert!(payload["command"].is_null());
        app.db(|db| {
            assert_eq!(
                db.query_row(
                    "SELECT status FROM gameplay_commands WHERE id='pending'",
                    [],
                    |r| r.get::<_, String>(0)
                )?,
                "cancelled"
            );
            Ok(())
        })
        .await
        .unwrap();
    }
}
