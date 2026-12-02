use super::marks;
use crate::{
    auth,
    db::{ApiError, App, Result},
    items::DROP_EVENT_KIND,
    roster::VISIBLE,
};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
};
use chrono::{NaiveTime, Utc};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

#[derive(Deserialize)]
pub struct Filter {
    range: Option<String>,
    mark: Option<Uuid>,
    timezone: Option<String>,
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
    let (seconds, step) = match range {
        "6h" => (6 * 3600, 300),
        "24h" => (86400, 900),
        "7d" => (7 * 86400, 7200),
        "30d" => (30 * 86400, 21600),
        _ => return Err(ApiError(StatusCode::BAD_REQUEST, "Choose today, 6 hours, 24 hours, 7 days or 30 days.")),
    };
    Ok(Window { start: end - seconds + 1, end, step, current_account_only: false })
}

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
}

pub async fn series(
    State(app): State<App>,
    Path(character): Path<i64>,
    headers: HeaderMap,
    Query(f): Query<Filter>,
) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    let window = window(f.range.as_deref().unwrap_or("24h"), f.timezone.as_deref(), Utc::now())?;
    app.db(move |db| {
        let tx = db.transaction()?;
        read_series(&tx, viewer, character, f.mark, window)
    })
    .await
}

fn read_series(
    tx: &rusqlite::Connection,
    viewer: i64,
    character: i64,
    mark: Option<Uuid>,
    window: Window,
) -> Result<Json<Value>> {
    let (owned,account):(bool,Option<i64>)=tx.query_row(
            &format!("SELECT c.owner_id=?1,c.account_id FROM sroster_character c WHERE {VISIBLE} AND c.id=?2"),
            params![viewer,character],|r|Ok((r.get(0)?,r.get(1)?))
        ).optional()?.ok_or(ApiError(StatusCode::NOT_FOUND,"Character unavailable."))?;
    let now = window.end;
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
        let minutes = ((now - at + 1).max(1) + 7199) / 7200;
        (at, minutes * 60, last_report.unwrap_or(0))
    } else {
        (window.start, window.step, 0)
    };
    let all_accounts = owned && mark.is_none() && !window.current_account_only;
    let mut buckets: Vec<Bucket> = (start..=now)
        .step_by(step as usize)
        .map(|at| Bucket {
            at,
            ..Bucket::default()
        })
        .collect();
    let mut intervals=tx.prepare("WITH data AS (
            SELECT (at-?2)/?4 AS bucket,at,since,level,levels_gain,sp_change,kills
            FROM progress_intervals WHERE character=?1 AND at BETWEEN ?2 AND ?3 AND at>?7 AND (?5 OR account IS ?6)
        ), ordered AS (SELECT *,row_number() OVER(PARTITION BY bucket ORDER BY at DESC) AS rank FROM data)
        SELECT bucket,count(*),max(CASE WHEN rank=1 THEN level END),
            CASE WHEN sum(CASE WHEN since>=?2 AND levels_gain IS NOT NULL THEN at-since END)>=60
                THEN 360000.0*sum(CASE WHEN since>=?2 THEN levels_gain END)/sum(CASE WHEN since>=?2 AND levels_gain IS NOT NULL THEN at-since END) END,
            CASE WHEN sum(CASE WHEN since>=?2 AND sp_change IS NOT NULL THEN at-since END)>=60
                THEN 3600.0*sum(CASE WHEN since>=?2 THEN sp_change END)/sum(CASE WHEN since>=?2 AND sp_change IS NOT NULL THEN at-since END) END,
            sum(CASE WHEN since>=?2 THEN kills END)
        FROM ordered GROUP BY bucket")?;
    let mut rows = intervals.query(params![
        character,
        start,
        now,
        step,
        all_accounts,
        account,
        last_report
    ])?;
    while let Some(row) = rows.next()? {
        let b = &mut buckets[row.get::<_, u32>(0)? as usize];
        b.samples = row.get(1)?;
        b.level = row.get(2)?;
        b.xp_percent_per_hour = row.get(3)?;
        b.sp_per_hour = row.get(4)?;
        b.kills = row.get(5)?;
        b.drops = Some(0);
        b.rare_drops = Some(0);
        b.deaths = Some(0);
    }
    let mut balances=tx.prepare("SELECT (at-?2)/?4 AS bucket,balance FROM gold_samples
            WHERE character=?1 AND at BETWEEN ?2 AND ?3 AND at>?7 AND (?5 OR account IS ?6) ORDER BY at")?;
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
    let mut counts=tx.prepare(&format!("SELECT (e.at-?2)/?4 AS bucket,sum(e.kind IN ('drop','rare_drop')),
            sum({DROP_EVENT_KIND}='rare_drop'),sum(e.kind='death')
            FROM character_events e LEFT JOIN drop_items d ON d.event=e.id
            WHERE e.character=?1 AND e.at BETWEEN ?2 AND ?3 AND (?5 OR e.account IS ?6)
            AND e.kind IN ('drop','rare_drop','death') AND (?7 IS NULL OR NOT EXISTS
                (SELECT 1 FROM history_mark_existing x WHERE x.mark=?7 AND x.event=e.id)) GROUP BY bucket"))?;
    let mut rows = counts.query(params![
        character,
        start,
        now,
        step,
        all_accounts,
        account,
        mark
    ])?;
    while let Some(row) = rows.next()? {
        let b = &mut buckets[row.get::<_, u32>(0)? as usize];
        b.drops = Some(row.get(1)?);
        b.rare_drops = Some(row.get(2)?);
        b.deaths = Some(row.get(3)?);
    }
    Ok(Json(
        json!({"start":start,"end":now,"bucket_seconds":step,"buckets":buckets}),
    ))
}

#[cfg(test)]
mod tests;
