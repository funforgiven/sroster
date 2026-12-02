use crate::{
    auth,
    db::{ApiError, App, Result},
    items::DROP_EVENT_KIND,
    live_measurements::{Measurements, ProgressObservation},
    roster::{ONLINE_SECONDS, VISIBLE},
    telemetry::Previous,
};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
};
use chrono::{DateTime, Days, Duration, NaiveDate, NaiveTime, TimeZone, Utc};
use chrono_tz::Tz;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub(crate) mod live;

pub(crate) type BottingSpans = Vec<(i64, i64)>;

fn bot_seconds(since: i64, at: i64, running: Option<bool>, spans: Option<&[(i64, i64)]>) -> Option<i64> {
    spans.map(|spans| spans.iter().map(|(from, to)| to - from).sum())
        .or_else(|| running.map(|running| if running { at - since } else { 0 }))
}

pub(crate) fn record(
    db: &Connection,
    id: i64,
    account: Option<i64>,
    at: i64,
    prior: Option<&Previous>,
    values: &Value,
    job_progress: Option<JobProgress>,
    botting_spans: Option<&[(i64, i64)]>,
) -> Result<()> {
    let level = values["level"].as_i64().unwrap_or_default();
    let prior = prior.filter(|p| (1..=ONLINE_SECONDS).contains(&(at - p.at)));
    let change = IntervalChange::measure(prior, values, job_progress);
    let botting_spans = botting_spans.filter(|_| prior.is_some());
    let bot_seconds = prior.and_then(|p| bot_seconds(p.at, at, p.botting, botting_spans));
    db.execute("INSERT INTO progress_intervals(character,account,at,since,from_level,level,xp_gain,levels_gain,sp_change,gold_change,kills,bot_seconds,job_xp_gain,job_levels_gain,botting_spans)
        VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)",params![id,account,at,prior.map(|p|p.at),prior.and_then(|p|p.level),level,
            change.xp_gain,change.levels_gain,change.sp_change,change.gold_change,change.kills,bot_seconds,change.job_xp_gain,change.job_levels_gain,
            botting_spans.map(|spans| json!(spans).to_string())])?;
    Ok(())
}

#[derive(Serialize)]
struct IntervalChange {
    xp_gain: Option<f64>,
    levels_gain: Option<f64>,
    sp_change: Option<f64>,
    gold_change: Option<i64>,
    kills: Option<i64>,
    job_xp_gain: Option<i64>,
    job_levels_gain: Option<f64>,
}

impl IntervalChange {
    fn measure(prior: Option<&Previous>, values: &Value, job_progress: Option<JobProgress>) -> Self {
        let level = values["level"].as_i64();
        let xp = values["xp"].as_f64();
        let xp_gain = prior.and_then(|p| {
            if p.level? == level? {
                Some(xp? - p.xp?)
            } else if p.level?.checked_add(1) == level {
                Some(p.max_xp.filter(|n| *n > 0.0)? - p.xp? + xp?)
            } else {
                None
            }
        });
        let levels_gain = prior.and_then(|p| {
            let current = fraction(xp, values["max_xp"].as_f64())?;
            let previous = fraction(p.xp, p.max_xp)?;
            Some((level? - p.level?) as f64 + current - previous)
        });
        Self {
            xp_gain, levels_gain,
            sp_change: prior.and_then(|p| Some(values["sp"].as_f64()? - p.sp?)),
            gold_change: prior.and_then(|p| values["gold"].as_i64()?.checked_sub(p.gold?)),
            kills: prior.and_then(|p| values["kill_count"].as_i64()?.checked_sub(p.kills?)).filter(|n| *n >= 0),
            job_xp_gain: job_progress.as_ref().map(|p| p.xp),
            job_levels_gain: job_progress.and_then(|p| p.levels),
        }
    }
}

pub(crate) fn live_combat_gains(report_at: i64, baseline: &Value, values: &Value) -> (Option<f64>, Option<i64>) {
    let prior = Previous::measured(report_at, baseline);
    let measured = IntervalChange::measure(Some(&prior), values, None);
    (measured.xp_gain, measured.kills)
}

pub(crate) struct JobProgress {
    xp: i64,
    levels: Option<f64>,
}

fn fraction(value: Option<f64>, maximum: Option<f64>) -> Option<f64> {
    let value = value?;
    let max = maximum.filter(|&max| max > 0.0 && (0.0..=max).contains(&value))?;
    Some(value / max)
}

pub(crate) fn job_progress(prior: Option<&Previous>, next: &Value) -> Option<JobProgress> {
    let prior = prior?;
    let job = next["job_type"].as_str()?;
    if job.eq_ignore_ascii_case("none") || Some(job) != prior.job_type.as_deref() {
        return None;
    }
    let (level, old_level) = (next["job_level"].as_i64()?, prior.job_level?);
    let (xp, old_xp) = (next["job_xp"].as_i64()?, prior.job_xp?);
    let gain = if level == old_level {
        xp.checked_sub(old_xp)?
    } else if old_level.checked_add(1) == Some(level) {
        let max = prior.job_max_xp.filter(|max| *max > 0 && *max >= old_xp)?;
        (max - old_xp).checked_add(xp)?
    } else {
        return None;
    };
    let levels = fraction(Some(xp as f64), next["job_max_xp"].as_f64())
        .zip(fraction(Some(old_xp as f64), prior.job_max_xp.map(|max| max as f64)))
        .map(|(after, before)| (level - old_level) as f64 + after - before)
        .filter(|&levels| levels >= 0.0);
    (gain >= 0).then_some(JobProgress { xp: gain, levels })
}

/// Project measured changes onto an hour using complete intervals from the
/// current reporting run. Each metric needs at least a minute of observations.
pub fn hourly(db: &Connection, id: i64, account: Option<i64>, at: i64) -> Result<()> {
    db.execute("WITH recent AS (
        SELECT at-since AS seconds,gold_change,sp_change,kills,
               CASE WHEN levels_gain BETWEEN -255 AND 255 THEN levels_gain END AS levels FROM progress_intervals
        WHERE character=?1 AND account IS ?2 AND at BETWEEN ?3-330 AND ?3 AND since>=max(?3-330,
            coalesce((SELECT max(at) FROM progress_intervals WHERE character=?1 AND at BETWEEN ?3-330 AND ?3 AND since IS NULL),?3-330))
    ), measured AS (
        SELECT sum(seconds) FILTER(WHERE gold_change IS NOT NULL) AS gold_secs, sum(gold_change) AS gold,
               sum(seconds) FILTER(WHERE sp_change IS NOT NULL) AS sp_secs, sum(sp_change) AS sp,
               sum(seconds) FILTER(WHERE kills IS NOT NULL) AS kill_secs, sum(kills) AS kills,
               sum(seconds) FILTER(WHERE levels IS NOT NULL) AS level_secs, sum(levels) AS levels FROM recent
    )
    UPDATE sroster_character SET latest=json_patch(latest,(SELECT json_object(
        'gold_per_hour',CASE WHEN gold_secs>=60 THEN 3600.0*gold/gold_secs END,
        'sp_per_hour',CASE WHEN sp_secs>=60 THEN 3600.0*sp/sp_secs END,
        'kills_per_hour',CASE WHEN kill_secs>=60 THEN 3600.0*kills/kill_secs END,
        'xp_percent_per_hour',CASE WHEN level_secs>=60 THEN 360000.0*levels/level_secs END) FROM measured)) WHERE id=?1",
        params![id,account,at])?;
    Ok(())
}

#[derive(Deserialize)]
pub struct OverviewQuery {
    #[serde(default)]
    live: bool,
}

pub async fn overview(
    State(app): State<App>,
    Path(character): Path<i64>,
    headers: HeaderMap,
    Query(query): Query<OverviewQuery>,
) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    let live = app.live_measurements.clone();
    app.db(move |db| {
        let tx = db.transaction()?;
        snapshot(&tx, &live, viewer, character, query.live).map(Json)
    }).await
}

pub(crate) fn snapshot(tx: &Connection, measurements: &crate::live_measurements::Measurements,
    viewer: i64, character: i64, live: bool) -> Result<Value> {
        let scope = tx.query_row(&format!("SELECT c.account_id,c.reported_at,unixepoch(c.received_at),
            json_extract(c.latest,'$.overview_since'),CASE WHEN ?3 THEN c.latest END
            FROM sroster_character c WHERE {VISIBLE} AND c.id=?2"),
            params![viewer,character,live], |row| Ok((
                row.get::<_, Option<i64>>(0)?, row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?, row.get::<_, Option<i64>>(3)?, row.get::<_, Option<String>>(4)?,
            ))).optional()?.ok_or(ApiError(StatusCode::NOT_FOUND, "Character unavailable."))?;
        let (account, at, received, start, latest) = scope;
        let fresh = Utc::now().timestamp() - received <= ONLINE_SECONDS;
        let Some(start) = start else {
            return Ok(json!({"start":null,"at":at,"fresh":fresh,"values":null}));
        };
        let observation = if live && fresh { measurements.current_progress(tx, character, None)? } else { None };
        let (end, projected) = match (latest, observation) {
            (Some(latest), Some(ProgressObservation { at: end, values, .. })) => {
                let latest: Value = serde_json::from_str(&latest)
                    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Invalid progress baseline."))?;
                let prior = Previous::measured(at, &latest);
                let change = IntervalChange::measure(Some(&prior), &values, job_progress(Some(&prior), &values));
                (end, Some(json!(change).to_string()))
            }
            _ => (at, None),
        };
        let values = tx.query_row(&format!("WITH intervals AS (
            SELECT at,since,xp_gain,sp_change,kills,job_xp_gain,job_levels_gain,gold_change,
                   CASE WHEN levels_gain BETWEEN -255 AND 255 THEN levels_gain END AS levels_gain
            FROM progress_intervals
            WHERE character=?1 AND account IS ?2 AND at BETWEEN ?3 AND ?4
            UNION ALL
            SELECT ?5,?4,json_extract(?6,'$.xp_gain'),json_extract(?6,'$.sp_change'),json_extract(?6,'$.kills'),
                json_extract(?6,'$.job_xp_gain'),json_extract(?6,'$.job_levels_gain'),json_extract(?6,'$.gold_change'),
                json_extract(?6,'$.levels_gain')
            WHERE ?6 IS NOT NULL
        ), boundary AS (
            SELECT max(?3,?5-330,coalesce(max(at) FILTER(WHERE job_xp_gain IS NULL),?3)) AS raw_at,
                   max(?3,?5-330,coalesce(max(at) FILTER(WHERE job_levels_gain IS NULL),?3)) AS levels_at FROM intervals
        ), counts AS (
            SELECT count(*) AS drops,count(*) FILTER(WHERE {DROP_EVENT_KIND}='rare_drop') AS rare
            FROM character_events e LEFT JOIN drop_items d ON d.event=e.id
            WHERE e.character=?1 AND e.account IS ?2 AND e.at BETWEEN ?3 AND ?5 AND e.kind IN ('drop','rare_drop')
        )
        SELECT sum(max(xp_gain,0)) AS xp, sum(max(sp_change,0)) AS sp, sum(kills) AS kills,
               sum(job_xp_gain) AS job_xp, 100.0*sum(max(levels_gain,0)) AS xp_percent,
               100.0*sum(job_levels_gain) AS job_percent, sum(CAST(gold_change AS REAL)) AS gold,
               sum(job_xp_gain) FILTER(WHERE since>=boundary.raw_at) AS job_recent,
               sum(intervals.at-since) FILTER(WHERE since>=boundary.raw_at AND job_xp_gain IS NOT NULL) AS job_seconds,
               sum(job_levels_gain) FILTER(WHERE since>=boundary.levels_at) AS job_levels_recent,
               sum(intervals.at-since) FILTER(WHERE since>=boundary.levels_at AND job_levels_gain IS NOT NULL) AS job_levels_seconds,
               (SELECT drops FROM counts) AS drops, (SELECT rare FROM counts) AS rare
        FROM intervals CROSS JOIN boundary WHERE since>=?3"), params![character,account,start,at,end,projected], |row| {
            let hourly = |sample: &str, duration: &str| -> rusqlite::Result<Option<f64>> {
                let value = row.get::<_, Option<f64>>(sample)?;
                let seconds = row.get::<_, Option<i64>>(duration)?;
                Ok(value.zip(seconds).filter(|&(_, seconds)| seconds >= 60)
                    .map(|(value, seconds)| 3600.0 * value / seconds as f64))
            };
            Ok(json!({
                "xp_gained":row.get::<_, Option<f64>>("xp")?, "sp_gained":row.get::<_, Option<f64>>("sp")?,
                "kill_count":row.get::<_, Option<i64>>("kills")?, "job_xp_gained":row.get::<_, Option<i64>>("job_xp")?,
                "xp_percent_gained":row.get::<_, Option<f64>>("xp_percent")?,
                "job_xp_percent_gained":row.get::<_, Option<f64>>("job_percent")?,
                "gold_gained":row.get::<_, Option<f64>>("gold")?,
                "job_xp_per_hour":hourly("job_recent", "job_seconds")?,
                "job_xp_percent_per_hour":hourly("job_levels_recent", "job_levels_seconds")?.map(|rate| rate * 100.0),
                "loot_count":row.get::<_, i64>("drops")?, "rare_drops":row.get::<_, i64>("rare")?, "in_game_time":end-start,
            }))
        })?;
        let mut result = json!({"start":start,"at":at,"fresh":fresh,"values":values});
        if end > at {
            result["observed_at"] = json!(end);
        }
        Ok(result)
}

#[derive(Deserialize)]
pub struct Day {
    cache_scope: Option<String>,
    date: NaiveDate,
    timezone: String,
    #[serde(default)]
    live: bool,
}

#[derive(Clone, Copy)]
struct CalendarDay {
    date: NaiveDate,
    zone: Tz,
    start: i64,
    end: i64,
    live: bool,
}

impl CalendarDay {
    fn new(input: Day, now: DateTime<Utc>) -> Result<Self> {
        let zone = input.timezone.parse().map_err(|_| day_error())?;
        let (start, end) = limits(input.date, zone, now)?;
        Ok(Self { date: input.date, zone, start, end, live: input.live })
    }
}

fn day_error() -> ApiError {
    ApiError(
        StatusCode::BAD_REQUEST,
        "Invalid calendar day or time zone.",
    )
}

pub(crate) fn day_start(date: NaiveDate, time: NaiveTime, tz: Tz) -> Result<i64> {
    let start = date.and_time(time);
    // Time-zone transitions can skip midnight or an entire civil date.
    for minute in 0..=1440 {
        let time = start
            .checked_add_signed(Duration::minutes(minute))
            .ok_or_else(day_error)?;
        if let Some(local) = tz.from_local_datetime(&time).earliest() {
            return Ok(local.timestamp());
        }
    }
    Err(day_error())
}

fn limits(date: NaiveDate, tz: Tz, now: DateTime<Utc>) -> Result<(i64, i64)> {
    if date > now.with_timezone(&tz).date_naive() {
        return Err(day_error());
    }
    Ok((
        day_start(date, NaiveTime::MIN, tz)?,
        day_start(
            date.checked_add_days(Days::new(1)).ok_or_else(day_error)?,
            NaiveTime::MIN,
            tz,
        )?,
    ))
}

#[derive(Serialize)]
pub(crate) struct ProvisionalInterval {
    character: i64,
    at: i64,
    since: i64,
    from_level: Option<i64>,
    level: i64,
    #[serde(flatten)]
    change: IntervalChange,
    bot_seconds: Option<i64>,
    botting_spans: Option<BottingSpans>,
}

// Callers establish character access and read the accepted baseline in the
// same database snapshot used to check the live frame.
pub(crate) fn provisional_interval(
    db: &Connection,
    measurements: &Measurements,
    character: i64,
    since: i64,
    baseline: &str,
    bounds: std::ops::Range<i64>,
) -> Result<Option<ProvisionalInterval>> {
    let baseline: Value = serde_json::from_str(baseline)
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Invalid progress baseline."))?;
    let prior = Previous::measured(since, &baseline);
    let Some(observation) = measurements.current_progress(db, character, baseline["botting"].as_bool())? else {
        return Ok(None);
    };
    let ProgressObservation { at, values, botting_spans } = observation;
    let Some(level) = values["level"].as_i64().filter(|_| at > since && bounds.contains(&at)) else {
        return Ok(None);
    };
    let change = IntervalChange::measure(Some(&prior), &values, None);
    let running = values["botting"].as_bool().and(baseline["botting"].as_bool());
    let bot_seconds = bot_seconds(since, at, running, botting_spans.as_deref());
    Ok(Some(ProvisionalInterval {
        character, at, since, from_level: prior.level, level, change, bot_seconds, botting_spans,
    }))
}

fn provisional_intervals(db: &Connection, measurements: &Measurements, viewer: i64, day: CalendarDay)
    -> Result<Vec<ProvisionalInterval>> {
    let mut query = db.prepare(&format!("SELECT c.id,c.reported_at,c.latest FROM sroster_character c
        WHERE {VISIBLE} AND c.reported_at>=?2 AND c.reported_at<?3
          AND unixepoch(c.received_at)>=unixepoch()-{ONLINE_SECONDS}"))?;
    let mut rows = query.query(params![viewer, day.start - ONLINE_SECONDS, day.end])?;
    let mut intervals = Vec::new();
    while let Some(row) = rows.next()? {
        let latest: String = row.get(2)?;
        if let Some(interval) = provisional_interval(db, measurements, row.get(0)?, row.get(1)?, &latest, day.start..day.end)? {
            intervals.push(interval);
        }
    }
    Ok(intervals)
}

fn characters_for_day(db: &Connection, viewer: i64, start: i64, end: i64, provisional: &[ProvisionalInterval]) -> Result<Vec<Value>> {
    // A report that closes just after the day can settle time spent botting before midnight.
    let sql = format!("
        WITH visible AS (
            SELECT c.id,c.name,c.server,c.account_id,c.owner_id=?1 AS owned
            FROM sroster_character c WHERE {VISIBLE}
        ), current_interval AS (
            SELECT value->>'character' AS character,value->>'at' AS at,value->>'since' AS since,
                   value->>'from_level' AS from_level,value->>'level' AS level,
                   value->>'xp_gain' AS xp_gain,value->>'levels_gain' AS levels_gain,value->>'sp_change' AS sp_change,
                   value->>'kills' AS kills,value->>'gold_change' AS gold_change,value->>'bot_seconds' AS bot_seconds,
                   value->>'botting_spans' AS botting_spans
            FROM json_each(?4)
        ), intervals AS (
            SELECT p.character,p.at,p.since,p.xp_gain,p.levels_gain,p.sp_change,p.kills,p.gold_change,p.bot_seconds,p.botting_spans
            FROM visible c JOIN progress_intervals p ON p.character=c.id AND (c.owned OR p.account IS c.account_id)
            WHERE p.at BETWEEN ?2 AND ?3+{ONLINE_SECONDS} AND (p.at<?3 OR p.since<?3)
            UNION ALL
            SELECT character,at,since,xp_gain,levels_gain,sp_change,kills,gold_change,bot_seconds,botting_spans FROM current_interval
        ), samples AS (
            SELECT p.character,
                   count(*) FILTER(WHERE p.at<?3) AS samples,
                   min(p.at) FILTER(WHERE p.at<?3) AS first_at, max(p.at) FILTER(WHERE p.at<?3) AS last_at,
                   sum(p.xp_gain) FILTER(WHERE p.at<?3) AS xp, sum(p.levels_gain) FILTER(WHERE p.at<?3) AS levels,
                   sum(p.sp_change) FILTER(WHERE p.at<?3) AS sp, sum(p.kills) FILTER(WHERE p.at<?3) AS kills,
                   sum(p.gold_change) FILTER(WHERE p.at<?3) AS gold,
                   sum(CASE WHEN p.botting_spans IS NOT NULL THEN coalesce((
                       SELECT sum(max(0,min(span.value->>1,?3)-max(span.value->>0,?2)))
                       FROM json_each(p.botting_spans) span),0)
                       WHEN p.bot_seconds>0 THEN max(0,min(p.at,?3)-max(p.since,?2))
                       ELSE p.bot_seconds END) AS bot
            FROM intervals p GROUP BY p.character
        ), events AS (
            SELECT e.character, count(*) AS events, count(*) FILTER(WHERE kind='death') AS deaths,
                   count(*) FILTER(WHERE {DROP_EVENT_KIND}='rare_drop') AS rare,
                   sum(amount-previous) FILTER(WHERE kind='gold') AS gold
            FROM visible c JOIN character_events e ON e.character=c.id AND (c.owned OR e.account IS c.account_id)
            LEFT JOIN drop_items d ON d.event=e.id
            WHERE e.at>=?2 AND e.at<?3 AND e.kind!='no_progress' GROUP BY e.character
        )
        SELECT c.id,c.name,c.server,coalesce(s.samples,0) AS samples,s.first_at,s.last_at,
               coalesce(first.from_level,first.level,p.from_level,p.level) AS from_level,
               coalesce(last.level,p.level) AS to_level,p.at AS observed_at,
               s.xp,s.levels,s.sp,s.kills,s.bot,coalesce(e.deaths,0) AS deaths,coalesce(e.rare,0) AS rare,
               coalesce(e.gold,s.gold) AS gold
        FROM visible c LEFT JOIN samples s ON s.character=c.id LEFT JOIN events e ON e.character=c.id
        LEFT JOIN progress_intervals first ON first.character=c.id AND first.at=s.first_at
        LEFT JOIN progress_intervals last ON last.character=c.id AND last.at=s.last_at
        LEFT JOIN current_interval p ON p.character=c.id
        WHERE s.samples>0 OR s.bot>0 OR e.events IS NOT NULL ORDER BY c.server,c.name,c.id");
    let mut query = db.prepare(&sql)?;
    let records = query.query_map(params![viewer,start,end,json!(provisional).to_string()], |r| {
        let mut row = json!({
            "id":r.get::<_,i64>("id")?, "name":r.get::<_,String>("name")?, "server":r.get::<_,String>("server")?,
            "samples":r.get::<_,i64>("samples")?, "first_at":r.get::<_,Option<i64>>("first_at")?,
            "last_at":r.get::<_,Option<i64>>("last_at")?, "from_level":r.get::<_,Option<i64>>("from_level")?,
            "to_level":r.get::<_,Option<i64>>("to_level")?, "xp_change":r.get::<_,Option<f64>>("xp")?,
            "levels_change":r.get::<_,Option<f64>>("levels")?, "sp_change":r.get::<_,Option<f64>>("sp")?,
            "kills":r.get::<_,Option<i64>>("kills")?, "deaths":r.get::<_,i64>("deaths")?,
            "rare_drops":r.get::<_,i64>("rare")?, "bot_seconds":r.get::<_,Option<i64>>("bot")?,
            "carried_gold_change":r.get::<_,Option<i64>>("gold")?
        });
        if let Some(at) = r.get::<_, Option<i64>>("observed_at")? {
            row["observed_at"] = json!(at);
        }
        Ok(row)
    })?;
    Ok(records.collect::<rusqlite::Result<Vec<_>>>()?)
}

fn totals(characters: &[Value]) -> Value {
    let mut totals = json!({});
    for key in ["levels_change", "xp_change", "sp_change"] {
        let sum: Option<f64> = characters.iter().map(|c| c[key].as_f64()).sum();
        totals[key] = json!(sum.filter(|_| !characters.is_empty()));
    }
    for key in [
        "kills",
        "deaths",
        "rare_drops",
        "bot_seconds",
        "carried_gold_change",
    ] {
        let sum = characters
            .iter()
            .try_fold(0_i64, |total, c| total.checked_add(c[key].as_i64()?));
        totals[key] = json!(sum.filter(|_| !characters.is_empty()));
    }
    totals
}

pub async fn daily(
    State(app): State<App>,
    headers: HeaderMap,
    Query(day): Query<Day>,
) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    let now = Utc::now();
    let day = CalendarDay::new(day, now)?;
    let measurements = app.live_measurements.clone();
    app.db(move |db| {
        let tx = db.transaction()?;
        daily_snapshot(&tx, &measurements, viewer, day, now).map(Json)
    }).await
}

fn daily_snapshot(db: &Connection, measurements: &Measurements, viewer: i64, day: CalendarDay, now: DateTime<Utc>)
    -> Result<Value> {
    let provisional = if day.live && day.date == now.with_timezone(&day.zone).date_naive() {
        provisional_intervals(db, measurements, viewer, day)?
    } else { Vec::new() };
    let characters = characters_for_day(db, viewer, day.start, day.end, &provisional)?;
    let gold = crate::gold::for_day(db, viewer, day.date, day.zone, (day.start, day.end), now.timestamp(), None)?;
    Ok(json!({"date":day.date,"timezone":day.zone.name(),"start":day.start,"end":day.end,
        "totals":totals(&characters),"characters":characters,"gold":gold}))
}

#[cfg(test)]
mod tests;
