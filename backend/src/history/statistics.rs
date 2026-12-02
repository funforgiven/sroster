use super::marks;
use crate::{
    auth,
    db::{ApiError, App, Result},
    items::DROP_EVENT_KIND,
    live_measurements::Measurements,
    progress::provisional_interval,
    roster::VISIBLE,
};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
};
use chrono::{NaiveTime, Utc};
use rusqlite::{Connection, OptionalExtension, named_params, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

#[derive(Deserialize)]
pub struct Filter {
    range: Option<String>,
    mark: Option<Uuid>,
    timezone: Option<String>,
}

#[derive(Clone, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum HistorySelection {
    Range { range: String },
    Mark { mark: Uuid },
}

impl HistorySelection {
    pub(crate) fn valid(&self) -> bool {
        match self {
            Self::Range { range } => history_window(range, 0).is_some(),
            Self::Mark { .. } => true,
        }
    }
}

struct Window {
    start: i64,
    end: i64,
    step: i64,
    current_account_only: bool,
}

fn window(range: &str, timezone: Option<&str>, instant: chrono::DateTime<Utc>) -> Result<Window> {
    let end = instant.timestamp();
    if range == "today" {
        let tz = timezone.unwrap_or("UTC").parse::<chrono_tz::Tz>()
            .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "Invalid time zone."))?;
        let start = crate::progress::day_start(instant.with_timezone(&tz).date_naive(), NaiveTime::MIN, tz)?;
        return Ok(Window { start, end, step: 3600, current_account_only: true });
    }
    history_window(range, end)
        .ok_or(ApiError(StatusCode::BAD_REQUEST, "Choose today, 6 hours, 24 hours, 7 days or 30 days."))
}

fn history_window(range: &str, end: i64) -> Option<Window> {
    let (seconds, step) = match range {
        "6h" => (6 * 3600, 300),
        "24h" => (86400, 900),
        "7d" => (7 * 86400, 7200),
        "30d" => (30 * 86400, 21600),
        _ => return None,
    };
    Some(Window { start: end - seconds + 1, end, step, current_account_only: false })
}

const COUNTED_EVENTS: &str = "e.character=:character AND e.at BETWEEN :start AND :end
    AND (:all_accounts OR e.account IS :account) AND e.kind IN ('drop','rare_drop','death')
    AND (:mark IS NULL OR NOT EXISTS (SELECT 1 FROM history_mark_existing x WHERE x.mark=:mark AND x.event=e.id))";

#[derive(Default, Serialize)]
struct Bucket {
    at: i64,
    samples: i64,
    level: Option<i64>,
    xp_percent_per_hour: Option<f64>,
    sp_per_hour: Option<f64>,
    gold: Option<i64>,
    kills: Option<i64>,
    drops: Option<i64>,
    rare_drops: Option<i64>,
    deaths: Option<i64>,
    ping_ms: Option<f64>,
    ping_max_ms: Option<u16>,
    ping_samples: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    observed_at: Option<i64>,
}

pub async fn series(
    State(app): State<App>,
    Path(character): Path<i64>,
    headers: HeaderMap,
    Query(f): Query<Filter>,
) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    let window = window(f.range.as_deref().unwrap_or("24h"), f.timezone.as_deref(), Utc::now())?;
    let measurements = app.live_measurements.clone();
    let value = app.db(move |db| {
        let tx = db.transaction()?;
        read_series(&tx, &measurements, viewer, character, f.mark, window)
    }).await?;
    Ok(Json(value))
}

pub(crate) fn today_snapshot(
    db: &Connection, measurements: &Measurements, viewer: i64, character: i64, timezone: &str,
) -> Result<Value> {
    let window = window("today", Some(timezone), Utc::now())?;
    read_series(db, measurements, viewer, character, None, window)
}

struct Scope {
    start: i64,
    step: i64,
    last_report: i64,
    all_accounts: bool,
    account: Option<i64>,
    reported_at: i64,
    latest: Option<String>,
    mark: Option<String>,
}

fn scope(
    tx: &Connection,
    viewer: i64,
    character: i64,
    mark: Option<Uuid>,
    window: &Window,
) -> Result<Scope> {
    let live = window.current_account_only && mark.is_none();
    let (owned, account, reported_at, latest) = tx.query_row(
        &format!("SELECT c.owner_id=?1,c.account_id,c.reported_at,CASE WHEN ?3 THEN c.latest END
                  FROM sroster_character c WHERE {VISIBLE} AND c.id=?2"),
        params![viewer, character, live],
        |r| Ok((r.get::<_, bool>(0)?, r.get::<_, Option<i64>>(1)?, r.get::<_, i64>(2)?, r.get::<_, Option<String>>(3)?)),
    ).optional()?.ok_or(ApiError(StatusCode::NOT_FOUND, "Character unavailable."))?;
    let mark = mark.map(|id| id.to_string());
    let (start, step, last_report) = if let Some(id) = &mark {
        let at = marks::start(tx, viewer, id)?;
        let last_report: Option<i64> = tx
            .query_row(
                "SELECT last_report FROM history_mark_targets
                WHERE mark=?1 AND character=?2 AND account IS ?3",
                params![id, character, account],
                |r| r.get(0),
            )
            .optional()?
            .ok_or(ApiError(
                StatusCode::NOT_FOUND,
                "Mark unavailable for this character.",
            ))?;
        // Keep long-running marks bounded to at most 120 points.
        let minutes = ((window.end - at + 1).max(1) + 7199) / 7200;
        (at, minutes * 60, last_report.unwrap_or(0))
    } else {
        (window.start, window.step, 0)
    };
    let all_accounts = owned && mark.is_none() && !window.current_account_only;
    Ok(Scope { start, step, last_report, all_accounts, account, reported_at, latest, mark })
}

pub(crate) fn history_marker(db: &Connection, viewer: i64, character: i64, selection: &HistorySelection) -> Result<Value> {
    let (range, mark) = match selection {
        HistorySelection::Range { range } => (range.as_str(), None),
        HistorySelection::Mark { mark } => ("24h", Some(*mark)),
    };
    let now = Utc::now().timestamp();
    let window = history_window(range, now)
        .ok_or(ApiError(StatusCode::BAD_REQUEST, "Choose today, 6 hours, 24 hours, 7 days or 30 days."))?;
    let Scope { start, all_accounts, account, last_report, mark, .. } = scope(db, viewer, character, mark, &window)?;
    let sample_at: Option<i64> = db.query_row("SELECT at FROM progress_intervals
        WHERE character=?1 AND at BETWEEN ?2 AND ?3 AND at>?6 AND (?4 OR account IS ?5)
        ORDER BY at DESC LIMIT 1", params![character, start, now, all_accounts, account, last_report], |row| row.get(0))
        .optional()?;
    let latest_event: Option<i64> = db.query_row(&format!("SELECT e.id FROM character_events e WHERE {COUNTED_EVENTS}
        ORDER BY e.id DESC LIMIT 1"), named_params! { ":character": character, ":start": start, ":end": now,
        ":all_accounts": all_accounts, ":account": account, ":mark": mark }, |row| row.get(0)).optional()?;
    Ok(json!({"sample_at":sample_at,"latest_event":latest_event,"mark_at":mark.map(|_| start)}))
}

fn read_series(
    tx: &Connection,
    measurements: &Measurements,
    viewer: i64,
    character: i64,
    mark: Option<Uuid>,
    window: Window,
) -> Result<Value> {
    let now = window.end;
    let Scope { start, step, last_report, all_accounts, account, reported_at, latest, mark } =
        scope(tx, viewer, character, mark, &window)?;
    let observation = if let Some(latest) = latest {
        provisional_interval(tx, measurements, character, reported_at, &latest, start..now + 1)?
            .map(|interval| json!(interval).to_string())
    } else {
        None
    };
    let mut buckets: Vec<Bucket> = (start..=now)
        .step_by(step as usize)
        .map(|at| Bucket {
            at,
            ..Bucket::default()
        })
        .collect();
    let mut intervals = tx.prepare("WITH observations AS (
            SELECT at,since,levels_gain,sp_change,kills,1 AS committed
            FROM progress_intervals WHERE character=?1 AND at BETWEEN ?2 AND ?3 AND at>?7 AND (?5 OR account IS ?6)
            UNION ALL
            SELECT ?8->>'at',?8->>'since',?8->>'levels_gain',?8->>'sp_change',?8->>'kills',0
            WHERE ?8 IS NOT NULL
        ), grouped AS (
            SELECT (at-?2)/?4 AS bucket,sum(committed) AS samples,max(at) AS last_at,
                sum(levels_gain) FILTER(WHERE since>=?2) AS levels,
                sum(at-since) FILTER(WHERE since>=?2 AND levels_gain IS NOT NULL) AS level_seconds,
                sum(sp_change) FILTER(WHERE since>=?2) AS sp,
                sum(at-since) FILTER(WHERE since>=?2 AND sp_change IS NOT NULL) AS sp_seconds,
                sum(kills) FILTER(WHERE since>=?2) AS kills,
                max(at) FILTER(WHERE NOT committed) AS observed_at
            FROM observations GROUP BY bucket
        )
        SELECT b.bucket,b.samples,
            CASE WHEN b.last_at=b.observed_at THEN ?8->>'level' ELSE p.level END,
            CASE WHEN b.level_seconds>=60 THEN 360000.0*b.levels/b.level_seconds END,
            CASE WHEN b.sp_seconds>=60 THEN 3600.0*b.sp/b.sp_seconds END,
            b.kills,b.observed_at
        FROM grouped b LEFT JOIN progress_intervals p ON p.character=?1 AND p.at=b.last_at")?;
    let mut rows = intervals.query(params![
        character,
        start,
        now,
        step,
        all_accounts,
        account,
        last_report,
        observation,
    ])?;
    while let Some(row) = rows.next()? {
        let b = &mut buckets[row.get::<_, u32>(0)? as usize];
        b.samples = row.get(1)?;
        b.level = row.get(2)?;
        b.xp_percent_per_hour = row.get(3)?;
        b.sp_per_hour = row.get(4)?;
        b.kills = row.get(5)?;
        b.observed_at = row.get(6)?;
        if b.samples > 0 {
            b.drops = Some(0);
            b.rare_drops = Some(0);
            b.deaths = Some(0);
        }
    }
    let mut balances = tx.prepare("WITH latest AS (
            SELECT (at-?2)/?4 AS bucket,max(at) AS last_at FROM gold_samples
            WHERE character=?1 AND at BETWEEN ?2 AND ?3 AND at>?7 AND (?5 OR account IS ?6) GROUP BY bucket
        )
        SELECT latest.bucket,g.balance FROM latest JOIN gold_samples g ON g.character=?1 AND g.at=latest.last_at")?;
    let mut rows = balances.query(params![
        character,
        start,
        now,
        step,
        all_accounts,
        account,
        last_report
    ])?;
    while let Some(row) = rows.next()? {
        buckets[row.get::<_, u32>(0)? as usize].gold = Some(row.get(1)?);
    }
    let mut pings = tx.prepare("SELECT (at-?2)/?4 AS bucket,avg(ms),max(ms),count(*)
        FROM game_ping_samples WHERE character=?1 AND at BETWEEN ?2 AND ?3 AND at>?7
        AND (?5 OR account IS ?6) GROUP BY bucket")?;
    let mut rows = pings.query(params![character,start,now,step,all_accounts,account,last_report])?;
    while let Some(row) = rows.next()? {
        let bucket = &mut buckets[row.get::<_, u32>(0)? as usize];
        bucket.ping_ms = row.get(1)?;
        bucket.ping_max_ms = row.get(2)?;
        bucket.ping_samples = row.get(3)?;
    }
    let mut counts=tx.prepare(&format!("SELECT (e.at-:start)/:step AS bucket,sum(e.kind IN ('drop','rare_drop')),
            sum({DROP_EVENT_KIND}='rare_drop'),sum(e.kind='death')
            FROM character_events e LEFT JOIN drop_items d ON d.event=e.id
            WHERE {COUNTED_EVENTS} GROUP BY bucket"))?;
    let mut rows = counts.query(named_params! { ":character": character, ":start": start, ":end": now,
        ":step": step, ":all_accounts": all_accounts, ":account": account, ":mark": mark })?;
    while let Some(row) = rows.next()? {
        let b = &mut buckets[row.get::<_, u32>(0)? as usize];
        b.drops = Some(row.get(1)?);
        b.rare_drops = Some(row.get(2)?);
        b.deaths = Some(row.get(3)?);
    }
    Ok(json!({"start":start,"end":now,"bucket_seconds":step,"buckets":buckets}))
}

#[cfg(test)]
mod tests;
