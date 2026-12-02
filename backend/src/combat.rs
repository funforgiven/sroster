use crate::{
    auth,
    db::{ApiError, App, Result},
    live::Change,
    live_measurements::MAX_AGE,
    roster::{ONLINE_SECONDS, VISIBLE},
    social::valid_session,
    telemetry::{REPORT_CLOCK_SKEW, ReportTarget, installation_hash, label},
};
use axum::{Json, extract::{Path, Query, State}, http::{HeaderMap, StatusCode}};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::HashMap, sync::Mutex, time::{Duration, Instant}};

pub(crate) const PAYLOAD_LIMIT: usize = 65_536;
const ENCOUNTER_LIMIT: usize = 64;
const ARCHIVE_BATCH: usize = 16;
const ARCHIVE_PAGE: usize = 40;
const RECENT_FIGHTS: i64 = 5;
const MAX_VALUE: u64 = 9_007_199_254_740_991;
const NATIVE_HIT_MAX: u64 = 0xff_ffff;
const DIRECT_DPS_WINDOW_MS: u64 = 10_000;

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

impl Encounter {
    fn valid(&self) -> bool {
        (1..=MAX_VALUE).contains(&self.id) && self.model > 0 && self.hits > 0
            && (self.hits..=MAX_VALUE).contains(&self.damage)
            && self.first_hit_ms <= self.last_hit_ms && self.last_hit_ms <= MAX_VALUE
            && self.end_ms.is_none_or(|end| (self.last_hit_ms..=MAX_VALUE).contains(&end))
            && self.end_ms.is_some() == self.outcome.is_some()
            && (self.outcome != Some(End::FatalHit) || self.end_ms == Some(self.last_hit_ms))
            && self.name.as_deref().is_none_or(|name| label(name, 120) && name.trim() == name)
    }
}

#[derive(Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct HitMetrics {
    highest_hit: u64,
    critical_hits: u64,
    blocked_attacks: u64,
}

impl HitMetrics {
    fn valid(&self, hits: u64, damage: u64) -> bool {
        self.blocked_attacks <= MAX_VALUE && self.critical_hits <= hits && self.highest_hit <= NATIVE_HIT_MAX
            && if hits == 0 { self.highest_hit == 0 }
                else { (damage.div_ceil(hits)..=damage - hits + 1).contains(&self.highest_hit) }
    }
}

#[derive(Deserialize, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
enum TargetObservation {
    None,
    Monster {
        model: u32,
        name: Option<String>,
        hp: Option<u64>,
        max_hp: Option<u64>,
    },
}

impl TargetObservation {
    fn valid(&self) -> bool {
        match self {
            Self::None => true,
            Self::Monster { model, name, hp, max_hp } => *model > 0
                && name.as_deref().is_none_or(|name| label(name, 120) && name.trim() == name)
                && hp.is_none_or(|hp| hp <= MAX_VALUE)
                && max_hp.is_none_or(|max| (1..=MAX_VALUE).contains(&max))
                && hp.zip(*max_hp).is_none_or(|(hp, max)| hp <= max),
        }
    }
}

#[derive(Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct DirectRateWindow {
    elapsed_ms: u64,
    login_damage: u64,
    damage_10s: u64,
}

impl DirectRateWindow {
    fn valid(&self, damage: u64) -> bool {
        self.elapsed_ms <= MAX_VALUE && self.login_damage <= damage
            && self.damage_10s <= self.login_damage
            && (self.elapsed_ms >= DIRECT_DPS_WINDOW_MS || self.damage_10s == self.login_damage)
    }

    fn view(&self) -> Value {
        json!({
            "average": (self.elapsed_ms >= 1000)
                .then(|| self.login_damage as f64 * 1000.0 / self.elapsed_ms as f64),
            "last_10_seconds": (self.elapsed_ms >= DIRECT_DPS_WINDOW_MS)
                .then(|| self.damage_10s as f64 / (DIRECT_DPS_WINDOW_MS as f64 / 1000.0)),
        })
    }
}

#[derive(Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct Reading {
    hits: u64,
    damage: u64,
    unmatched_hits: u64,
    omitted_hits: u64,
    encounters: Vec<Encounter>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hit_metrics: Option<HitMetrics>,
    #[serde(skip_serializing_if = "Option::is_none")]
    target: Option<TargetObservation>,
    #[serde(skip_serializing)]
    direct_rate_window: Option<DirectRateWindow>,
}

impl Reading {
    fn valid(&self) -> bool {
        if self.hits > MAX_VALUE || self.damage > MAX_VALUE || self.damage < self.hits
            || (self.hits == 0 && self.damage != 0) || self.encounters.len() > ENCOUNTER_LIMIT
            || self.unmatched_hits > self.hits || self.omitted_hits > self.hits
            || self.hit_metrics.as_ref().is_some_and(|stats| !stats.valid(self.hits, self.damage))
            || self.target.as_ref().is_some_and(|target| !target.valid())
            || self.direct_rate_window.as_ref().is_some_and(|window| !window.valid(self.damage))
        {
            return false;
        }
        let mut last_id = 0;
        let mut hits = self.unmatched_hits + self.omitted_hits;
        let mut damage = 0;
        for row in &self.encounters {
            if row.id <= last_id || !row.valid() || row.hits > self.hits || row.damage > self.damage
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

    fn view(&self) -> Value {
        let mut view = json!(self);
        if let Some(window) = &self.direct_rate_window {
            view["direct_dps"] = window.view();
        }
        view
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ArchiveUpload {
    run: String,
    rows: Vec<ArchiveRow>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ArchiveRow {
    sequence: u64,
    encounter: Encounter,
}

impl ArchiveUpload {
    fn valid(&self, reading: &Reading) -> bool {
        valid_session(&self.run) && (1..=ARCHIVE_BATCH).contains(&self.rows.len())
            && self.rows.windows(2).all(|pair| pair[0].sequence < pair[1].sequence)
            && self.rows.iter().all(|row| (1..=MAX_VALUE).contains(&row.sequence)
                && row.encounter.valid() && row.encounter.outcome.is_some()
                && row.encounter.hits <= reading.hits && row.encounter.damage <= reading.damage)
    }

    fn store(&self, db: &Connection, id: i64) -> Result<bool> {
        let mut changed = false;
        for row in &self.rows {
            let value = json!(row.encounter).to_string();
            let sequence = row.sequence as i64;
            let encounter = row.encounter.id as i64;
            let inserted = db.execute(
                "INSERT INTO combat_encounters(character,run,sequence,encounter,observation) VALUES (?1,?2,?3,?4,?5)
                 ON CONFLICT DO NOTHING", params![id, self.run, sequence, encounter, value],
            )?;
            if inserted == 0 && !db.prepare(
                "SELECT 1 FROM combat_encounters WHERE character=?1 AND run=?2 AND sequence=?3 AND encounter=?4 AND observation=?5",
            )?.exists(params![id, self.run, sequence, encounter, value])? {
                return Err(ApiError(StatusCode::CONFLICT, "Invalid live measurements."));
            }
            if inserted > 0 {
                store_monster_total(db, id, &self.run, sequence, &row.encounter)?;
                changed = true;
            }
        }
        Ok(changed)
    }
}

fn store_monster_total(db: &Connection, id: i64, run: &str, sequence: i64, row: &Encounter) -> Result<()> {
    let name_sequence = if row.name.is_some() { sequence } else { 0 };
    let changed = db.execute(
        "INSERT INTO combat_monster_totals(character,run,model,name,name_sequence,encounters,hits,damage)
         VALUES (?1,?2,?3,?4,?5,1,?6,?7)
         ON CONFLICT(character,run,model) DO UPDATE SET
             name=CASE WHEN excluded.name_sequence>combat_monster_totals.name_sequence THEN excluded.name ELSE combat_monster_totals.name END,
             name_sequence=max(combat_monster_totals.name_sequence,excluded.name_sequence),
             encounters=combat_monster_totals.encounters+1,
             hits=combat_monster_totals.hits+excluded.hits,
             damage=combat_monster_totals.damage+excluded.damage
         WHERE combat_monster_totals.hits+excluded.hits<=?8 AND combat_monster_totals.damage+excluded.damage<=?8",
        params![id, run, i64::from(row.model), row.name, name_sequence, row.hits as i64, row.damage as i64, MAX_VALUE as i64],
    )?;
    if changed == 0 {
        return Err(ApiError(StatusCode::CONFLICT, "Invalid live measurements."));
    }
    Ok(())
}

pub(crate) fn backfill_monster_totals(db: &Connection) -> Result<()> {
    db.execute_batch(
        "WITH encounters AS (
            SELECT e.character,e.run,e.sequence,e.observation->>'model' AS model,e.observation->>'name' AS name,
                   e.observation->>'hits' AS hits,e.observation->>'damage' AS damage
            FROM combat_encounters e JOIN sroster_character c ON c.id=e.character AND c.latest->>'combat_run'=e.run
         ), totals AS (
            SELECT character,run,model,count(*) AS encounters,sum(hits) AS hits,sum(damage) AS damage,
                   coalesce(max(CASE WHEN name IS NOT NULL THEN sequence END),0) AS name_sequence
            FROM encounters GROUP BY character,run,model
         )
         INSERT INTO combat_monster_totals(character,run,model,name,name_sequence,encounters,hits,damage)
         SELECT t.character,t.run,t.model,e.name,t.name_sequence,t.encounters,t.hits,t.damage
         FROM totals t LEFT JOIN encounters e ON e.character=t.character AND e.run=t.run AND e.sequence=t.name_sequence
         WHERE true ON CONFLICT(character,run,model) DO NOTHING;"
    )?;
    Ok(())
}

#[derive(Deserialize)]
pub(crate) struct Upload {
    #[serde(flatten)]
    target: ReportTarget,
    game_session: String,
    observed_at: i64,
    sequence: u64,
    reading: Reading,
    archive: Option<ArchiveUpload>,
}

#[derive(PartialEq)]
struct Source {
    at: i64,
    installation: i64,
    account: Option<i64>,
    credential: String,
    session: String,
    run: Option<String>,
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
    if !valid_session(&upload.game_session) || upload.sequence == 0 || !upload.reading.valid()
        || upload.archive.as_ref().is_some_and(|archive| !archive.valid(&upload.reading))
    {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid live measurements."));
    }
    let combat = app.combat.clone();
    let (id, changed) = app.db(move |db| {
        let tx = db.transaction_with_behavior(if upload.archive.is_some() { TransactionBehavior::Immediate }
            else { TransactionBehavior::Deferred })?;
        let (id, installation, account) = upload.target.resolve(&tx, &hash)?;
        let binding: Option<(i64, Option<String>)> = tx.query_row(
            "SELECT unixepoch(c.received_at),c.latest->>'combat_run' FROM sroster_character c
             JOIN social_frames f ON f.character=c.id AND f.installation=?2 AND f.account IS ?3
             WHERE c.id=?1 AND c.account_id IS NOT NULL AND c.latest->>'combat_live'=1
               AND f.session=?4 AND f.game_disconnected_at IS NULL",
            params![id, installation, account, upload.game_session], |row| Ok((row.get(0)?, row.get(1)?)),
        ).optional()?;
        let now = chrono::Utc::now().timestamp();
        let at = upload.target.at;
        let fresh = binding.as_ref().is_some_and(|(received_at, run)| {
            let publisher_now = at + (now - *received_at).max(0);
            (0..=ONLINE_SECONDS).contains(&upload.observed_at.saturating_sub(at))
                && upload.observed_at.abs_diff(now) <= REPORT_CLOCK_SKEW as u64
                && upload.observed_at.abs_diff(publisher_now) <= MAX_AGE.as_secs()
                && upload.archive.as_ref().is_none_or(|archive| run.as_deref() == Some(archive.run.as_str()))
        });
        if !fresh {
            return Err(ApiError(StatusCode::CONFLICT, "Measurements do not match the accepted game session."));
        }
        let run = binding.and_then(|(_, run)| run);
        let archive_changed = match upload.archive {
            Some(archive) => archive.store(&tx, id)?,
            None => false,
        };
        tx.commit()?;
        let source = Source { at, installation, account, credential: hash, session: upload.game_session, run };
        let mut samples = combat.latest.lock().unwrap();
        samples.retain(|_, sample| sample.received.elapsed() < Duration::from_secs((2 * REPORT_CLOCK_SKEW + 1) as u64));
        let previous = samples.get(&id);
        // A parallel upload for an older report may have resolved shortly before the new report committed.
        if previous.is_some_and(|p| p.source.at > at || (p.source == source && p.sequence >= upload.sequence)) {
            return Ok((id, archive_changed));
        }
        let changed = previous.is_none_or(|p| p.source != source || p.received.elapsed() >= MAX_AGE || p.reading != upload.reading);
        samples.insert(id, Sample { source, sequence: upload.sequence, reading: upload.reading, received: Instant::now() });
        Ok((id, changed || archive_changed))
    }).await?;
    if changed {
        let _ = app.view_changes.send(Change::Combat(id));
    }
    Ok(StatusCode::NO_CONTENT)
}

struct Visible {
    enabled: bool,
    at: i64,
    source: Option<Source>,
    archive_run: Option<String>,
}

fn visible(db: &Connection, viewer: i64, id: i64) -> Result<Visible> {
    let (enabled, online, at, installation, account, credential, session, run) = db.query_row(&format!(
        "SELECT coalesce(c.latest->>'combat_live'=1,0), unixepoch(c.received_at)>=unixepoch()-{ONLINE_SECONDS},
                c.reported_at,i.id,c.account_id,i.credential_digest,f.session,c.latest->>'combat_run'
         FROM sroster_character c
         LEFT JOIN sroster_installation i ON i.id=c.installation_id AND i.revoked_at IS NULL
         LEFT JOIN social_frames f ON f.character=c.id AND f.installation=i.id AND f.account IS c.account_id
                                   AND f.game_disconnected_at IS NULL
         WHERE c.id=?2 AND {VISIBLE}"
    ), params![viewer, id], |row| Ok((row.get::<_, bool>(0)?, row.get::<_, bool>(1)?, row.get::<_, i64>(2)?,
        row.get::<_, Option<i64>>(3)?, row.get::<_, Option<i64>>(4)?, row.get::<_, Option<String>>(5)?,
        row.get::<_, Option<String>>(6)?, row.get::<_, Option<String>>(7)?)))
        .optional()?.ok_or(ApiError(StatusCode::NOT_FOUND, "Character unavailable."))?;
    let archive_run = run.filter(|_| enabled && installation.is_some() && account.is_some());
    let source = match (enabled, online, installation, credential, session) {
        (true, true, Some(installation), Some(credential), Some(session)) =>
            Some(Source { at, installation, account, credential, session, run: archive_run.clone() }),
        _ => None,
    };
    Ok(Visible { enabled, at, source, archive_run })
}

fn current<'a>(samples: &'a HashMap<i64, Sample>, id: i64, visible: &Visible) -> Option<&'a Sample> {
    samples.get(&id).filter(|sample| visible.source.as_ref() == Some(&sample.source)
        && sample.received.elapsed() < MAX_AGE)
}

pub(crate) fn snapshot(db: &Connection, app: &App, viewer: i64, id: i64) -> Result<Value> {
    let visible = visible(db, viewer, id)?;
    let reading = {
        let samples = app.combat.latest.lock().unwrap();
        current(&samples, id, &visible).map(|sample| sample.reading.view())
    };
    let archive = visible.archive_run.map(|run| -> Result<Value> {
        let rows = archived_rows(db, id, &run, MAX_VALUE as i64 + 1, RECENT_FIGHTS)?;
        let head = rows.first().map(|row| row.0);
        // A delayed closure can change older rows and totals without advancing head.
        let revision: i64 = db.query_row(
            "SELECT coalesce(sum(encounters),0) FROM combat_monster_totals WHERE character=?1 AND run=?2",
            params![id, run], |row| row.get(0),
        )?;
        let recent = rows.iter().map(|row| &row.1).collect::<Vec<_>>();
        Ok(json!({"run":run,"head":head,"revision":revision,"recent":recent}))
    }).transpose()?;
    Ok(json!({"enabled":visible.enabled,"reported_at":visible.at,"reading":reading,"archive":archive}))
}

pub(crate) async fn get(State(app): State<App>, headers: HeaderMap, Path(id): Path<i64>) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    let state = app.clone();
    app.db(move |db| {
        let tx = db.transaction()?;
        snapshot(&tx, &state, viewer, id).map(Json)
    }).await
}

#[derive(Deserialize)]
pub(crate) struct ArchiveQuery {
    run: String,
    before: Option<i64>,
}

fn require_current_run(db: &Connection, viewer: i64, id: i64, run: &str) -> Result<()> {
    let visible = visible(db, viewer, id)?;
    if visible.archive_run.as_deref() != Some(run) {
        return Err(ApiError(StatusCode::NOT_FOUND, "Character unavailable."));
    }
    Ok(())
}

fn archived_rows(db: &Connection, id: i64, run: &str, before: i64, limit: i64) -> Result<Vec<(i64, Encounter)>> {
    let mut sql = db.prepare(
        "SELECT sequence,observation FROM combat_encounters WHERE character=?1 AND run=?2
         AND sequence<?3 ORDER BY sequence DESC LIMIT ?4",
    )?;
    let rows = sql.query_map(params![id, run, before, limit], |row| Ok((
        row.get::<_, i64>(0)?, row.get::<_, String>(1)?,
    )))?;
    rows.map(|result| {
        let (sequence, data) = result?;
        let encounter = serde_json::from_str(&data)
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Invalid live measurements."))?;
        Ok((sequence, encounter))
    }).collect()
}

pub(crate) async fn archive(State(app): State<App>, headers: HeaderMap, Path(id): Path<i64>,
    Query(query): Query<ArchiveQuery>,
) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    let limit = MAX_VALUE as i64;
    if !valid_session(&query.run) || query.before.is_some_and(|before| !(1..=limit).contains(&before)) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid live measurements."));
    }
    app.db(move |db| {
        let tx = db.transaction()?;
        require_current_run(&tx, viewer, id, &query.run)?;
        let entries = archived_rows(&tx, id, &query.run, query.before.unwrap_or(limit + 1), ARCHIVE_PAGE as i64 + 1)?;
        let next_before = (entries.len() > ARCHIVE_PAGE).then(|| entries[ARCHIVE_PAGE - 1].0);
        let rows = entries.into_iter().take(ARCHIVE_PAGE).map(|(_, row)| row).collect::<Vec<_>>();
        Ok(Json(json!({"run":query.run,"rows":rows,"next_before":next_before})))
    }).await
}

#[derive(Deserialize)]
pub(crate) struct MonsterQuery {
    run: String,
    after: Option<u32>,
}

#[derive(Serialize)]
struct MonsterTotal {
    model: u32,
    name: Option<String>,
    encounters: i64,
    hits: i64,
    damage: i64,
}

pub(crate) async fn monsters(State(app): State<App>, headers: HeaderMap, Path(id): Path<i64>,
    Query(query): Query<MonsterQuery>,
) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    if !valid_session(&query.run) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid live measurements."));
    }
    app.db(move |db| {
        let tx = db.transaction()?;
        require_current_run(&tx, viewer, id, &query.run)?;
        let mut sql = tx.prepare(
            "SELECT model,name,encounters,hits,damage FROM combat_monster_totals WHERE character=?1 AND run=?2
             AND model>?3 ORDER BY model LIMIT ?4",
        )?;
        let mut rows = sql.query_map(params![id, query.run, i64::from(query.after.unwrap_or_default()), ARCHIVE_PAGE as i64 + 1], |row| Ok(MonsterTotal {
            model: row.get(0)?, name: row.get(1)?, encounters: row.get(2)?, hits: row.get(3)?, damage: row.get(4)?,
        }))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let next_after = (rows.len() > ARCHIVE_PAGE).then(|| rows[ARCHIVE_PAGE - 1].model);
        rows.truncate(ARCHIVE_PAGE);
        Ok(Json(json!({"run":query.run,"rows":rows,"next_after":next_after})))
    }).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::{Body, to_bytes}, http::Request};
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::{Message, client::IntoClientRequest}};
    use tower::ServiceExt;

    async fn combat_frame(socket: &mut WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>) -> Value {
        tokio::time::timeout(Duration::from_secs(3), async {
            while let Some(Ok(message)) = socket.next().await {
                if let Ok(value) = serde_json::from_str::<Value>(message.to_text().unwrap_or_default())
                    && value["type"] == "view" && value["view"]["topic"] == "combat" {
                    return value["data"].clone();
                }
            }
            panic!("Combat subscription ended");
        }).await.unwrap()
    }

    #[test]
    fn direct_damage_rates_distinguish_warmup_from_zero() {
        let partial = DirectRateWindow { elapsed_ms: 999, login_damage: 100, damage_10s: 100 };
        assert!(partial.valid(100));
        assert_eq!(partial.view(), json!({"average":null,"last_10_seconds":null}));
        let idle = DirectRateWindow { elapsed_ms: 10_000, login_damage: 0, damage_10s: 0 };
        assert!(idle.valid(200)); // Older fights may contribute to the capture total.
        assert_eq!(idle.view(), json!({"average":0.0,"last_10_seconds":0.0}));
    }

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
        let mut blocked = empty.clone();
        blocked["hit_metrics"] = json!({"highest_hit":0,"critical_hits":0,"blocked_attacks":1});
        assert_eq!(post(upload, sample(at + 1, &session, 3, blocked.clone())).await, 204);
        assert_eq!(read(true).await.1["reading"], blocked);
        let mut malformed = observed.clone();
        malformed["encounters"][0]["last_hit_ms"] = json!(5000);
        assert_eq!(post(upload, sample(at + 1, &session, 4, malformed)).await, 400);
        for invalid in [json!({"highest_hit":413,"critical_hits":3,"blocked_attacks":0}),
                        json!({"highest_hit":412,"critical_hits":1,"blocked_attacks":0}),
                        json!({"highest_hit":825,"critical_hits":1,"blocked_attacks":0})] {
            let mut malformed = observed.clone();
            malformed["hit_metrics"] = invalid;
            assert_eq!(post(upload, sample(at + 1, &session, 4, malformed)).await, 400);
        }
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
        let mut frame = async || combat_frame(&mut socket).await;
        assert_eq!(frame().await, read(true).await.1);
        let mut request = format!("ws://{address}/v1/telemetry/socket").into_client_request().unwrap();
        request.headers_mut().insert("authorization", format!("Bearer {credential}").parse().unwrap());
        let (mut publisher, _) = connect_async(request).await.unwrap();
        let update = json!({"hits":3,"damage":1025,"unmatched_hits":1,"omitted_hits":0,
            "encounters":observed["encounters"],"hit_metrics":{"highest_hit":450,"critical_hits":2,"blocked_attacks":1},
            "target":{"state":"monster","model":1933,"name":"Native monster","hp":480,"max_hp":900}});
        let message = json!({"kind":"combat","payload":sample(at + 1, &session, 5, update.clone())});
        publisher.send(Message::Text(message.to_string().into())).await.unwrap();
        let ack = tokio::time::timeout(Duration::from_secs(2), publisher.next()).await.unwrap().unwrap().unwrap();
        assert_eq!(serde_json::from_str::<Value>(ack.to_text().unwrap()).unwrap()["status"], 204);
        assert_eq!(frame().await["reading"], update);
        assert_eq!(read(true).await.1["reading"], update);
        let mut another_block = update.clone();
        another_block["hit_metrics"]["blocked_attacks"] = json!(2);
        another_block["target"]["hp"] = json!(0);
        assert_eq!(post(upload, sample(at + 1, &session, 6, another_block.clone())).await, 204);
        assert_eq!(frame().await["reading"], another_block);
        assert_eq!(read(true).await.1["reading"], another_block);
        let mut bad_target = update.clone();
        bad_target["target"]["hp"] = json!(901);
        assert_eq!(post(upload, sample(at + 1, &session, 7, bad_target)).await, 400);
        let mut cleared = another_block;
        cleared["target"] = json!({"state":"none"});
        assert_eq!(post(upload, sample(at + 1, &session, 7, cleared.clone())).await, 204);
        assert_eq!(frame().await["reading"], cleared);
        assert_eq!(read(true).await.1["reading"], cleared);
        let mut paced = cleared.clone();
        for invalid in [json!({"elapsed_ms":500,"login_damage":600,"damage_10s":100}),
                        json!({"elapsed_ms":15000,"login_damage":1500,"damage_10s":300}),
                        json!({"elapsed_ms":15000,"login_damage":100,"damage_10s":300})] {
            paced["direct_rate_window"] = invalid;
            assert_eq!(post(upload, sample(at + 1, &session, 8, paced.clone())).await, 400);
        }
        paced["direct_rate_window"] = json!({"elapsed_ms":15000,"login_damage":900,"damage_10s":300});
        publisher.send(Message::Text(json!({"kind":"combat","payload":sample(at + 1, &session, 8, paced)})
            .to_string().into())).await.unwrap();
        let ack = tokio::time::timeout(Duration::from_secs(2), publisher.next()).await.unwrap().unwrap().unwrap();
        assert_eq!(serde_json::from_str::<Value>(ack.to_text().unwrap()).unwrap()["status"], 204);
        let mut expected_pace = cleared;
        expected_pace["direct_dps"] = json!({"average":60.0,"last_10_seconds":30.0});
        assert_eq!(frame().await["reading"], expected_pace);
        assert_eq!(read(true).await.1["reading"], expected_pace);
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

    #[tokio::test]
    async fn archive_pages_sealed_encounters_in_close_order_for_the_current_run() {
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
        let post = async |path: &str, body: Value| api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json").body(Body::from(body.to_string())).unwrap())
            .await.unwrap().status().as_u16();
        let read = async |path: &str| {
            let response = api.clone().oneshot(Request::get(path)
                .header("cookie", format!("sroster_session={viewer}"))
                .body(Body::empty()).unwrap()).await.unwrap();
            let status = response.status().as_u16();
            let body = to_bytes(response.into_body(), 65_536).await.unwrap();
            (status, serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null))
        };
        let run = "1".repeat(32);
        let session = "a".repeat(32);
        let report = |time, session: &str, run: &str| json!({"version":1,"server":"Legion","name":"Blade",
            "at":time,"game_account_id":17,"game_session":session,"game_locale":22,"level":114,
            "combat_live":true,"combat_run":run});
        let row = |sequence: u64, id: u64| {
            let model = match sequence { 1..=41 => 1000 + sequence, 44 => 2001, _ => 2000 };
            let name = match sequence { 43 | 44 => Some("Current native"), 45 => None, _ => Some("Earlier native") };
            json!({"sequence":sequence,"encounter":{
                "id":id,"model":model,"name":name,"hits":1,"damage":5,
                "first_hit_ms":sequence,"last_hit_ms":sequence,"end_ms":sequence+10,"outcome":"despawned"
            }})
        };
        let sample = |time, session: &str, sequence, archive: Option<Value>| {
            let mut data = json!({"server":"Legion","name":"Blade","at":time,"game_session":session,
                "observed_at":chrono::Utc::now().timestamp(),"sequence":sequence,"reading":{
                    "hits":100,"damage":1000,"unmatched_hits":0,"omitted_hits":100,"encounters":[]
                }});
            if let Some(archive) = archive { data["archive"] = archive; }
            data
        };
        let upload = "/v1/telemetry/combat";
        let timeline = format!("/api/characters/1/combat/encounters?run={run}");
        let monsters = format!("/api/characters/1/combat/monsters?run={run}");
        let live = "/api/characters/1/combat";

        assert_eq!(post("/v1/report", report(at, &session, &run)).await, 204);
        assert_eq!(read(&timeline).await, (200, json!({"run":run,"rows":[],"next_before":null})));
        assert_eq!(post(upload, sample(at, &session, 1, Some(json!({"run":"2".repeat(32),"rows":[row(1, 45)]})))).await, 409);
        for (sequence, start, stop) in [(2, 1, 16), (3, 17, 32), (4, 33, 45)] {
            let rows = (start..=stop).filter(|&n| n != 20).map(|n| row(n, 46 - n)).collect::<Vec<_>>();
            let body = sample(at, &session, sequence, Some(json!({"run":run,"rows":rows})));
            assert_eq!(post(upload, body.clone()).await, 204);
            assert_eq!(post(upload, body).await, 204);
        }
        let conflict = json!({"run":run,"rows":[row(46, 46), row(47, 1)]});
        assert_eq!(post(upload, sample(at, &session, 5, Some(conflict))).await, 409);
        let snapshot = read(live).await.1;
        assert_eq!(snapshot["archive"]["head"], 45);
        assert_eq!(snapshot["archive"]["revision"], 44);
        let recent_ids = snapshot["archive"]["recent"].as_array().unwrap().iter()
            .map(|row| row["id"].as_i64().unwrap()).collect::<Vec<_>>();
        assert_eq!(recent_ids, [1, 2, 3, 4, 5]);

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let router = api.clone();
        let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
        request.headers_mut().insert("origin", app.origin.parse().unwrap());
        request.headers_mut().insert("cookie", format!("sroster_session={viewer}").parse().unwrap());
        let (mut socket, _) = connect_async(request).await.unwrap();
        socket.send(Message::Text(r#"{"type":"subscribe","views":[{"topic":"combat","character":1}]}"#.into())).await.unwrap();
        assert_eq!(combat_frame(&mut socket).await, snapshot);

        let late = sample(at, &session, 6, Some(json!({"run":run,"rows":[row(20, 26)]})));
        assert_eq!(post(upload, late).await, 204);
        let revised = read(live).await.1;
        assert_eq!(revised["archive"]["head"], 45);
        assert_eq!(revised["archive"]["recent"], snapshot["archive"]["recent"]);
        assert_eq!(revised["archive"]["revision"], 45);
        assert_eq!(combat_frame(&mut socket).await, revised);
        let first_monsters = read(&monsters).await.1;
        assert_eq!(first_monsters["rows"].as_array().unwrap().len(), 40);
        assert_eq!(first_monsters["next_after"], 1040);
        assert_eq!(read(&format!("{monsters}&after=1041")).await.1["rows"], json!([
            {"model":2000,"name":"Current native","encounters":3,"hits":3,"damage":15},
            {"model":2001,"name":"Current native","encounters":1,"hits":1,"damage":5}
        ]));
        let (status, page) = read(&timeline).await;
        assert_eq!(status, 200);
        assert_eq!(page["rows"].as_array().unwrap().len(), 40);
        assert_eq!(page["rows"][0]["id"], 1);
        assert_eq!(page["next_before"], 6);
        let (_, older) = read(&format!("{timeline}&before=6")).await;
        assert_eq!(older["rows"].as_array().unwrap().len(), 5);
        assert_eq!(older["rows"][0]["id"], 41);
        assert!(older["next_before"].is_null());

        app.combat.latest.lock().unwrap().get_mut(&1).unwrap().received = Instant::now() - MAX_AGE;
        let expired = read(live).await.1;
        assert!(expired["reading"].is_null());
        assert_eq!(expired["archive"], revised["archive"]);
        assert_eq!(combat_frame(&mut socket).await, expired);
        assert_eq!(read(&timeline).await.1, page);
        assert_eq!(read(&monsters).await.1, first_monsters);

        // Dropping in-memory samples models the durable result of receiver restart.
        app.combat.latest.lock().unwrap().clear();
        app.db(|db| {
            db.execute("UPDATE social_frames SET game_disconnected_at=unixepoch() WHERE character=1", [])?;
            db.execute("UPDATE sroster_character SET received_at=datetime('now','-120 seconds') WHERE id=1", [])?;
            Ok(())
        }).await.unwrap();
        assert_eq!(read(live).await.1, expired);
        assert_eq!(read(&timeline).await.1, page);
        let relog = "b".repeat(32);
        assert_eq!(post("/v1/report", report(at + 1, &relog, &run)).await, 204);
        assert!(read(live).await.1["reading"].is_null());
        assert_eq!(read(&timeline).await.1, page);
        assert_eq!(read(&monsters).await.1, first_monsters);
        let new_run = "3".repeat(32);
        assert_eq!(post("/v1/report", report(at + 2, &relog, &new_run)).await, 204);
        assert_eq!(read(&timeline).await.0, 404);
        assert_eq!(read(&monsters).await.0, 404);
        let new_timeline = format!("/api/characters/1/combat/encounters?run={new_run}");
        assert_eq!(read(&new_timeline).await.1["rows"], json!([]));
        app.db(|db| {
            let count: i64 = db.query_row("SELECT count(*) FROM combat_encounters", [], |row| row.get(0))?;
            assert_eq!(count, 0);
            let totals: i64 = db.query_row("SELECT count(*) FROM combat_monster_totals", [], |row| row.get(0))?;
            assert_eq!(totals, 0);
            db.execute("UPDATE sroster_installation SET revoked_at=CURRENT_TIMESTAMP WHERE id=1", [])?;
            Ok(())
        }).await.unwrap();
        assert!(read(live).await.1["archive"].is_null());
        assert_eq!(read(&new_timeline).await.0, 404);
        app.db(|db| {
            db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?;
            Ok(())
        }).await.unwrap();
        assert_eq!(read(&new_timeline).await.0, 404);
        assert_eq!(read(live).await.0, 404);
        server.abort();
    }
}
