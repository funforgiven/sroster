use crate::{
    auth,
    db::{ApiError, App, Result},
    roster::VISIBLE,
    telemetry::Previous,
};
use axum::{
    Json,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
};
use chrono::{DateTime, Days, Duration, NaiveDate, NaiveTime, TimeZone, Utc};
use chrono_tz::Tz;
use rusqlite::{Connection, params};
use serde::Deserialize;
use serde_json::{Value, json};

pub fn record(
    db: &Connection,
    id: i64,
    account: Option<i64>,
    at: i64,
    prior: Option<&Previous>,
    values: &Value,
) -> Result<()> {
    let level = values["level"].as_i64().unwrap_or_default();
    let prior = prior.filter(|p| at - p.at <= 90 && at > p.at);
    let xp = values["xp"].as_f64();
    let max_xp = values["max_xp"].as_f64().filter(|n| *n > 0.0);
    let xp_gain = prior.and_then(|p| {
        if p.level == Some(level) {
            Some(xp? - p.xp?)
        } else if p.level?.checked_add(1) == Some(level) {
            Some(p.max_xp.filter(|n| *n > 0.0)? - p.xp? + xp?)
        } else {
            None
        }
    });
    let levels_gain = prior.and_then(|p| {
        let current = xp? / max_xp?;
        let previous = p.xp? / p.max_xp.filter(|n| *n > 0.0)?;
        Some((level - p.level?) as f64 + current - previous)
    });
    let sp_change = prior.and_then(|p| Some(values["sp"].as_f64()? - p.sp?));
    let gold_change = prior.and_then(|p| values["gold"].as_i64()?.checked_sub(p.gold?));
    let kills = prior
        .and_then(|p| values["kill_count"].as_i64()?.checked_sub(p.kills?))
        .filter(|n| *n >= 0);
    let bot_seconds = prior.and_then(|p| p.botting.map(|on| if on { at - p.at } else { 0 }));
    db.execute("INSERT INTO progress_intervals(character,account,at,since,from_level,level,xp_gain,levels_gain,sp_change,gold_change,kills,bot_seconds)
        VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",params![id,account,at,prior.map(|p|p.at),prior.and_then(|p|p.level),level,xp_gain,levels_gain,sp_change,gold_change,kills,bot_seconds])?;
    Ok(())
}

/// Project measured changes onto an hour using complete intervals from the
/// current reporting run. Each metric needs at least a minute of observations.
pub fn hourly(db: &Connection, id: i64, account: Option<i64>, at: i64) -> Result<()> {
    db.execute("WITH recent AS (
        SELECT at-since AS seconds,gold_change,sp_change,kills FROM progress_intervals
        WHERE character=?1 AND account IS ?2 AND at<=?3 AND since>=max(?3-330,
            coalesce((SELECT max(at) FROM progress_intervals WHERE character=?1 AND at BETWEEN ?3-330 AND ?3 AND since IS NULL),?3-330))
    ), measured AS (
        SELECT sum(seconds) FILTER(WHERE gold_change IS NOT NULL) AS gold_secs, sum(gold_change) AS gold,
               sum(seconds) FILTER(WHERE sp_change IS NOT NULL) AS sp_secs, sum(sp_change) AS sp,
               sum(seconds) FILTER(WHERE kills IS NOT NULL) AS kill_secs, sum(kills) AS kills FROM recent
    )
    UPDATE sroster_character SET latest=json_patch(latest,(SELECT json_object(
        'gold_per_hour',CASE WHEN gold_secs>=60 THEN 3600.0*gold/gold_secs END,
        'sp_per_hour',CASE WHEN sp_secs>=60 THEN 3600.0*sp/sp_secs END,
        'kills_per_hour',CASE WHEN kill_secs>=60 THEN 3600.0*kills/kill_secs END) FROM measured)) WHERE id=?1",
        params![id,account,at])?;
    Ok(())
}

#[derive(Deserialize)]
pub struct Day {
    date: NaiveDate,
    timezone: String,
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

fn characters_for_day(db: &Connection, viewer: i64, start: i64, end: i64) -> Result<Vec<Value>> {
    let sql = format!("
        WITH visible AS (
            SELECT c.id,c.name,c.server,c.account_id,c.owner_id=?1 AS owned
            FROM sroster_character c WHERE {VISIBLE}
        ), samples AS (
            SELECT p.character, count(*) AS samples, min(p.at) AS first_at, max(p.at) AS last_at,
                   sum(p.xp_gain) AS xp, sum(p.levels_gain) AS levels, sum(p.sp_change) AS sp,
                   sum(p.kills) AS kills, sum(p.gold_change) AS gold,
                   sum(CASE WHEN p.since<?2 AND p.bot_seconds>0 THEN p.at-?2 ELSE p.bot_seconds END) AS bot
            FROM visible c JOIN progress_intervals p ON p.character=c.id AND (c.owned OR p.account IS c.account_id)
            WHERE p.at>=?2 AND p.at<?3 GROUP BY p.character
        ), events AS (
            SELECT e.character, count(*) AS events, count(*) FILTER(WHERE kind='death') AS deaths,
                   count(*) FILTER(WHERE kind='rare_drop') AS rare,
                   sum(amount-previous) FILTER(WHERE kind='gold') AS gold
            FROM visible c JOIN character_events e ON e.character=c.id AND (c.owned OR e.account IS c.account_id)
            WHERE e.at>=?2 AND e.at<?3 AND e.kind!='no_progress' GROUP BY e.character
        )
        SELECT c.id,c.name,c.server,coalesce(s.samples,0) AS samples,s.first_at,s.last_at,
               coalesce(first.from_level,first.level) AS from_level,last.level AS to_level,
               s.xp,s.levels,s.sp,s.kills,s.bot,coalesce(e.deaths,0) AS deaths,coalesce(e.rare,0) AS rare,
               coalesce(e.gold,s.gold) AS gold
        FROM visible c LEFT JOIN samples s ON s.character=c.id LEFT JOIN events e ON e.character=c.id
        LEFT JOIN progress_intervals first ON first.character=c.id AND first.at=s.first_at
        LEFT JOIN progress_intervals last ON last.character=c.id AND last.at=s.last_at
        WHERE s.samples IS NOT NULL OR e.events IS NOT NULL ORDER BY c.server,c.name");
    let mut query = db.prepare(&sql)?;
    let records = query.query_map(params![viewer,start,end], |r| {
        Ok(json!({
            "id":r.get::<_,i64>("id")?, "name":r.get::<_,String>("name")?, "server":r.get::<_,String>("server")?,
            "samples":r.get::<_,i64>("samples")?, "first_at":r.get::<_,Option<i64>>("first_at")?,
            "last_at":r.get::<_,Option<i64>>("last_at")?, "from_level":r.get::<_,Option<i64>>("from_level")?,
            "to_level":r.get::<_,Option<i64>>("to_level")?, "xp_change":r.get::<_,Option<f64>>("xp")?,
            "levels_change":r.get::<_,Option<f64>>("levels")?, "sp_change":r.get::<_,Option<f64>>("sp")?,
            "kills":r.get::<_,Option<i64>>("kills")?, "deaths":r.get::<_,i64>("deaths")?,
            "rare_drops":r.get::<_,i64>("rare")?, "bot_seconds":r.get::<_,Option<i64>>("bot")?,
            "carried_gold_change":r.get::<_,Option<i64>>("gold")?
        }))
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
    let tz: Tz = day.timezone.parse().map_err(|_| day_error())?;
    let now = Utc::now();
    let (start, end) = limits(day.date, tz, now)?;
    let (characters, gold) = app
        .db(move |db| {
            let tx = db.transaction()?;
            let characters = characters_for_day(&tx, viewer, start, end)?;
            let gold = crate::gold::for_day(&tx, viewer, day.date, tz, (start, end), now.timestamp(), None)?;
            Ok((characters, gold))
        })
        .await?;
    Ok(Json(
        json!({"date":day.date,"timezone":tz.name(),"start":start,"end":end,
        "totals":totals(&characters),"characters":characters,"gold":gold}),
    ))
}

#[cfg(test)]
mod tests;
