use crate::{
    auth,
    db::{ApiError, App, Result},
    live::Change,
    live_measurements::MAX_AGE,
    roster::{ONLINE_SECONDS, VISIBLE},
    social::valid_session,
    telemetry::{REPORT_CLOCK_SKEW, ReportTarget, installation_hash, label},
};
use axum::{Json, extract::{Path, State}, http::{HeaderMap, StatusCode}};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::HashMap, sync::Mutex, time::{Duration, Instant}};

pub(crate) const PAYLOAD_LIMIT: usize = 65_536;
const ENCOUNTER_LIMIT: usize = 64;
const MAX_VALUE: u64 = 9_007_199_254_740_991;

#[derive(Clone, Copy, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum End {
    FatalHit,
    Despawned,
    LeftView,
    ModelChanged,
    SceneChanged,
    LoginChanged,
}

#[derive(Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct Encounter {
    id: u64,
    model: u32,
    name: Option<String>,
    first_hit_ms: u64,
    last_hit_ms: u64,
    end_ms: Option<u64>,
    outcome: Option<End>,
    hits: u64,
    damage: u64,
}

#[derive(Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct Reading {
    hits: u64,
    damage: u64,
    unmatched_hits: u64,
    omitted_hits: u64,
    encounters: Vec<Encounter>,
}

impl Reading {
    fn valid(&self) -> bool {
        if self.hits > MAX_VALUE || self.damage > MAX_VALUE || self.damage < self.hits
            || (self.hits == 0 && self.damage != 0) || self.encounters.len() > ENCOUNTER_LIMIT
            || self.unmatched_hits > self.hits || self.omitted_hits > self.hits
        {
            return false;
        }
        let mut last_id = 0;
        let mut hits = self.unmatched_hits + self.omitted_hits;
        let mut damage = 0;
        for row in &self.encounters {
            if row.id <= last_id || row.id > MAX_VALUE || row.model == 0 || row.hits == 0
                || row.hits > self.hits || row.damage < row.hits || row.damage > self.damage
                || row.first_hit_ms > row.last_hit_ms || row.last_hit_ms > MAX_VALUE
                || row.end_ms.is_some_and(|end| end < row.last_hit_ms || end > MAX_VALUE)
                || row.end_ms.is_some() != row.outcome.is_some()
                || (row.outcome == Some(End::FatalHit) && row.end_ms != Some(row.last_hit_ms))
                || row.name.as_deref().is_some_and(|name| !label(name, 120) || name.trim() != name)
            {
                return false;
            }
            last_id = row.id;
            hits += row.hits;
            damage += row.damage;
        }
        let unclassified = self.unmatched_hits + self.omitted_hits;
        hits == self.hits && damage <= self.damage
            && if unclassified == 0 { damage == self.damage } else { self.damage - damage >= unclassified }
    }
}

#[derive(Deserialize)]
pub(crate) struct Upload {
    #[serde(flatten)]
    target: ReportTarget,
    game_session: String,
    observed_at: i64,
    sequence: u64,
    reading: Reading,
}

#[derive(PartialEq)]
struct Source {
    at: i64,
    installation: i64,
    account: Option<i64>,
    credential: String,
    session: String,
}

struct Sample {
    source: Source,
    sequence: u64,
    reading: Reading,
    received: Instant,
}

#[derive(Default)]
pub(crate) struct Combat {
    latest: Mutex<HashMap<i64, Sample>>,
}

pub(crate) async fn ingest(State(app): State<App>, headers: HeaderMap, Json(upload): Json<Upload>) -> Result<StatusCode> {
    let hash = installation_hash(&headers)?;
    if !valid_session(&upload.game_session) || upload.sequence == 0 || !upload.reading.valid() {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid live measurements."));
    }
    let combat = app.combat.clone();
    let (id, changed) = app.db(move |db| {
        let tx = db.transaction()?;
        let (id, installation, account) = upload.target.resolve(&tx, &hash)?;
        let received_at: Option<i64> = tx.query_row(
            "SELECT unixepoch(c.received_at) FROM sroster_character c
             JOIN social_frames f ON f.character=c.id AND f.installation=?2 AND f.account IS ?3
             WHERE c.id=?1 AND c.account_id IS NOT NULL AND c.latest->>'combat_live'=1
               AND f.session=?4 AND f.game_disconnected_at IS NULL",
            params![id, installation, account, upload.game_session], |row| row.get(0),
        ).optional()?;
        let now = chrono::Utc::now().timestamp();
        let at = upload.target.at;
        let fresh = received_at.is_some_and(|received_at| {
            let publisher_now = at + (now - received_at).max(0);
            (0..=ONLINE_SECONDS).contains(&upload.observed_at.saturating_sub(at))
                && upload.observed_at.abs_diff(now) <= REPORT_CLOCK_SKEW as u64
                && upload.observed_at.abs_diff(publisher_now) <= MAX_AGE.as_secs()
        });
        if !fresh {
            return Err(ApiError(StatusCode::CONFLICT, "Measurements do not match the accepted game session."));
        }
        let source = Source { at, installation, account, credential: hash, session: upload.game_session };
        let mut samples = combat.latest.lock().unwrap();
        samples.retain(|_, sample| sample.received.elapsed() < Duration::from_secs((2 * REPORT_CLOCK_SKEW + 1) as u64));
        let previous = samples.get(&id);
        // A parallel upload for an older report may have resolved shortly before the new report committed.
        if previous.is_some_and(|p| p.source.at > at || (p.source == source && p.sequence >= upload.sequence)) {
            return Ok((id, false));
        }
        let changed = previous.is_none_or(|p| p.source != source || p.received.elapsed() >= MAX_AGE || p.reading != upload.reading);
        samples.insert(id, Sample { source, sequence: upload.sequence, reading: upload.reading, received: Instant::now() });
        Ok((id, changed))
    }).await?;
    if changed {
        let _ = app.view_changes.send(Change::Combat(id));
    }
    Ok(StatusCode::NO_CONTENT)
}

pub(crate) fn snapshot(db: &Connection, app: &App, viewer: i64, id: i64) -> Result<Value> {
    let (enabled, online, at, installation, account, credential, session) = db.query_row(&format!(
        "SELECT coalesce(c.latest->>'combat_live'=1,0), unixepoch(c.received_at)>=unixepoch()-{ONLINE_SECONDS},
                c.reported_at,i.id,c.account_id,i.credential_digest,f.session
         FROM sroster_character c
         LEFT JOIN sroster_installation i ON i.id=c.installation_id AND i.revoked_at IS NULL
         LEFT JOIN social_frames f ON f.character=c.id AND f.installation=i.id AND f.account IS c.account_id
                                   AND f.game_disconnected_at IS NULL
         WHERE c.id=?2 AND {VISIBLE}"
    ), params![viewer, id], |row| Ok((row.get::<_, bool>(0)?, row.get::<_, bool>(1)?, row.get::<_, i64>(2)?,
        row.get::<_, Option<i64>>(3)?, row.get::<_, Option<i64>>(4)?, row.get::<_, Option<String>>(5)?,
        row.get::<_, Option<String>>(6)?))).optional()?.ok_or(ApiError(StatusCode::NOT_FOUND, "Character unavailable."))?;
    let samples = app.combat.latest.lock().unwrap();
    let reading = samples.get(&id).filter(|sample| {
        let source = &sample.source;
        enabled && online && sample.received.elapsed() < MAX_AGE && source.at == at
            && Some(source.installation) == installation && source.account == account
            && Some(source.credential.as_str()) == credential.as_deref() && Some(source.session.as_str()) == session.as_deref()
    }).map(|sample| &sample.reading);
    Ok(json!({"enabled":enabled,"reported_at":at,"reading":reading}))
}

pub(crate) async fn get(State(app): State<App>, headers: HeaderMap, Path(id): Path<i64>) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    let state = app.clone();
    app.db(move |db| snapshot(db, &state, viewer, id).map(Json)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::{Body, to_bytes}, http::Request};
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::{connect_async, tungstenite::{Message, client::IntoClientRequest}};
    use tower::ServiceExt;

    #[tokio::test]
    async fn private_combat_frames_follow_the_accepted_source_and_viewer_access() {
        let (_temp, app, viewer) = crate::tests::fixture().await;
        let credential = format!("sroster_{}", auth::random());
        let hash = auth::digest(&credential);
        let at = chrono::Utc::now().timestamp() - 4;
        app.db(move |db| {
            db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [hash])?;
            db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
            Ok(())
        }).await.unwrap();
        let api = crate::router(app.clone());
        let post = async |path: &str, payload: Value| api.clone().oneshot(Request::post(path)
            .header("content-type", "application/json").header("authorization", format!("Bearer {credential}"))
            .body(Body::from(payload.to_string())).unwrap()).await.unwrap().status().as_u16();
        let read = async |sign_in: bool| {
            let mut request = Request::get("/api/characters/1/combat");
            if sign_in { request = request.header("cookie", format!("sroster_session={viewer}")); }
            let response = api.clone().oneshot(request.body(Body::empty()).unwrap()).await.unwrap();
            let status = response.status().as_u16();
            let bytes = to_bytes(response.into_body(), 16_384).await.unwrap();
            (status, serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null))
        };
        let session = "a".repeat(32);
        let report = |time, session: &str, enabled| json!({"version":1,"server":"Legion","name":"Blade",
            "at":time,"game_account_id":17,"game_session":session,"game_locale":22,"level":114,"combat_live":enabled});
        let sample = |time, session: &str, sequence, reading: Value| json!({"server":"Legion","name":"Blade",
            "at":time,"game_session":session,"sequence":sequence,"observed_at":chrono::Utc::now().timestamp(),"reading":reading});
        let empty = json!({"hits":0,"damage":0,"unmatched_hits":0,"omitted_hits":0,"encounters":[]});
        let observed = json!({"hits":2,"damage":825,"unmatched_hits":0,"omitted_hits":0,"encounters":[{
            "id":14,"model":1933,"name":"Native monster","first_hit_ms":0,"last_hit_ms":2000,"end_ms":2000,
            "outcome":"fatal_hit","hits":2,"damage":825
        }]});
        let upload = "/v1/telemetry/combat";

        assert_eq!(read(false).await.0, 401);
        assert_eq!(post("/v1/report", report(at, &session, false)).await, 204);
        assert_eq!(post(upload, sample(at, &session, 1, observed.clone())).await, 409);
        assert_eq!(read(true).await.1["enabled"], false);
        assert_eq!(post("/v1/report", report(at + 1, &session, true)).await, 204);
        assert!(read(true).await.1["reading"].is_null());
        assert_eq!(post(upload, sample(at + 1, &session, 2, empty.clone())).await, 204);
        assert_eq!(read(true).await.1["reading"], empty);
        let mut malformed = observed.clone();
        malformed["encounters"][0]["last_hit_ms"] = json!(5000);
        assert_eq!(post(upload, sample(at + 1, &session, 3, malformed)).await, 400);
        assert_eq!(post(upload, sample(at + 1, &session, 4, observed.clone())).await, 204);
        assert_eq!(post(upload, sample(at + 1, &session, 3, empty)).await, 204);
        assert_eq!(read(true).await.1["reading"], observed);

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let router = api.clone();
        let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
        request.headers_mut().insert("origin", app.origin.parse().unwrap());
        request.headers_mut().insert("cookie", format!("sroster_session={viewer}").parse().unwrap());
        let (mut socket, _) = connect_async(request).await.unwrap();
        socket.send(Message::Text(r#"{"type":"subscribe","views":[{"topic":"combat","character":1}]}"#.into())).await.unwrap();
        let mut frame = async || tokio::time::timeout(Duration::from_secs(3), async {
            while let Some(Ok(message)) = socket.next().await {
                if let Ok(value) = serde_json::from_str::<Value>(message.to_text().unwrap_or_default()) {
                    if value["type"] == "view" && value["view"]["topic"] == "combat" { return value["data"].clone(); }
                }
            }
            panic!("Combat subscription ended");
        }).await.unwrap();
        assert_eq!(frame().await, read(true).await.1);
        let mut request = format!("ws://{address}/v1/telemetry/socket").into_client_request().unwrap();
        request.headers_mut().insert("authorization", format!("Bearer {credential}").parse().unwrap());
        let (mut publisher, _) = connect_async(request).await.unwrap();
        let update = json!({"hits":3,"damage":1025,"unmatched_hits":1,"omitted_hits":0,
            "encounters":observed["encounters"]});
        let message = json!({"kind":"combat","payload":sample(at + 1, &session, 5, update.clone())});
        publisher.send(Message::Text(message.to_string().into())).await.unwrap();
        let ack = tokio::time::timeout(Duration::from_secs(2), publisher.next()).await.unwrap().unwrap().unwrap();
        assert_eq!(serde_json::from_str::<Value>(ack.to_text().unwrap()).unwrap()["status"], 204);
        assert_eq!(frame().await["reading"], update);
        assert_eq!(read(true).await.1["reading"], update);
        app.combat.latest.lock().unwrap().get_mut(&1).unwrap().received = Instant::now() - MAX_AGE;
        assert!(read(true).await.1["reading"].is_null());
        assert_eq!(frame().await, read(true).await.1);

        let replacement = "b".repeat(32);
        assert_eq!(post("/v1/report", report(at + 2, &replacement, true)).await, 204);
        assert_eq!(post(upload, sample(at + 2, &session, 5, observed.clone())).await, 409);
        assert_eq!(post(upload, sample(at + 2, &replacement, 1, observed.clone())).await, 204);
        assert_eq!(read(true).await.1["reading"], observed);
        app.db(|db| {
            db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?;
            Ok(())
        }).await.unwrap();
        app.notify();
        assert_eq!(read(true).await.0, 404);
        for _ in 0..4 {
            if frame().await.is_null() {
                server.abort();
                return;
            }
        }
        panic!("Revoked combat view retained its reading");
    }
}
