use crate::{
    auth,
    db::{App, Result},
    live_measurements::{Measurements, TrainingSighting},
    sharing::permissions::EFFECTIVE,
};
use axum::{
    Json,
    extract::{Path, State},
    http::HeaderMap,
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::Utc;
use ring::hmac;
use rusqlite::{Connection, Row, params, types::Type};
use serde_json::{Map, Value, json};
use std::{cmp::Reverse, collections::{HashMap, HashSet}};

#[cfg(test)]
mod tests;

pub(crate) const ONLINE_SECONDS: i64 = 90;
pub(crate) const INSTALLATION_ACTIVE: &str =
    "EXISTS(SELECT 1 FROM sroster_installation i WHERE i.id=c.installation_id AND i.revoked_at IS NULL)";
pub(crate) const GAME_DISCONNECTED_AT: &str = "(SELECT f.game_disconnected_at FROM social_frames f
    WHERE f.character=c.id AND f.installation=c.installation_id AND f.account IS c.account_id)";

// Reads and live snapshots resolve every grant against the current roster.
pub const VISIBLE: &str =
    "(c.owner_id=?1 OR EXISTS(SELECT 1 FROM active_character_grants g WHERE g.grantee_id=?1
    AND g.character_id=c.id))";
const ACCESS: &str =
    "CASE WHEN c.owner_id=?1 THEN 'owner' WHEN EXISTS(SELECT 1 FROM active_character_grants g
    WHERE g.grantee_id=?1 AND g.access='play' AND g.character_id=c.id)
    THEN 'play' ELSE 'read' END";
const COLUMNS: &str = "c.id,c.name,c.server,c.latest,unixepoch(c.received_at),c.reported_at";
const LIVE_JOB_GOODS: &str = "(SELECT json_group_object(
    CASE kind WHEN 'job_pouch' THEN 'pouch_units' ELSE 'transport_units' END,json(job_units))
    FROM current_live_inventory WHERE character=c.id AND kind IN ('job_pouch','transport')
        AND job_units IS NOT NULL) AS live_job_goods";
const PERSONAL_STORAGE_GOLD: &str = "(SELECT CASE
    WHEN s.contents IS NULL AND s.at>c.reported_at THEN 'null'
    ELSE s.contents->'bank_gold' END
    FROM inventory_containers s WHERE s.character=c.id AND s.kind='storage'
        AND s.installation=c.installation_id AND s.account IS c.account_id AND s.at>=c.reported_at
    ) AS storage_gold";

fn member(row: &Row<'_>, now: i64) -> rusqlite::Result<Value> {
    let raw: String = row.get(3)?;
    let mut record: Value = serde_json::from_str(&raw).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(3, rusqlite::types::Type::Text, Box::new(e))
    })?;
    if let Some(fields) = record.as_object_mut() {
        fields.remove("location_epoch");
    }
    let seen: i64 = row.get(4)?;
    record["id"] = json!(row.get::<_, i64>(0)?);
    record["name"] = json!(row.get::<_, String>(1)?);
    record["server"] = json!(row.get::<_, String>(2)?);
    record["received_at"] = json!(seen);
    record["reported_at"] = json!(row.get::<_, i64>("reported_at")?);
    if let Some(gold) = row.get::<_, Option<String>>("storage_gold")? {
        record["bank_gold"] = json!(gold.parse::<u64>().ok());
    }
    let installation_active: bool = row.get("installation_active")?;
    let publisher_fresh = installation_active && now - seen <= ONLINE_SECONDS;
    let disconnected: Option<i64> = row.get("game_disconnected_at")?;
    record["publisher_fresh"] = json!(publisher_fresh);
    record["game_disconnected_at"] = json!(disconnected);
    record["online"] = json!(publisher_fresh && disconnected.is_none());
    if record["online"] == false && let Some(fields) = record.as_object_mut() {
        fields.remove("ping");
        fields.remove("botting_seconds");
    }
    const PERMISSIONS_INDEX: usize = 7;
    record["permissions"] = serde_json::from_str(&row.get::<_, String>(PERMISSIONS_INDEX)?)
        .map_err(|error| rusqlite::Error::FromSqlConversionFailure(PERMISSIONS_INDEX, Type::Text, Box::new(error)))?;
    let goods_index = row.as_ref().column_index("live_job_goods")?;
    let current: Map<String, Value> = serde_json::from_str(&row.get::<_, String>(goods_index)?)
        .map_err(|error| rusqlite::Error::FromSqlConversionFailure(goods_index, Type::Text, Box::new(error)))?;
    if !current.is_empty() && let Some(fields) = record.as_object_mut() {
        let mut counts = fields.remove("job_goods").and_then(|value| match value {
            Value::Object(counts) => Some(counts),
            _ => None,
        }).unwrap_or_default();
        for (source, units) in current {
            if units.is_null() {
                counts.remove(&source);
            } else {
                counts.insert(source, units);
            }
        }
        if !counts.is_empty() {
            fields.insert("job_goods".into(), Value::Object(counts));
        }
    }
    let xp = record["xp"].as_f64();
    let max_xp = record["max_xp"].as_f64().filter(|n| *n > 0.0);
    if let Some((xp, max)) = xp.zip(max_xp).filter(|(xp, max)| *xp >= 0.0 && xp <= max) {
        record["xp_percent"] = json!(100.0 * xp / max);
        if record["online"] == true
            && let Some(rate) = record["xp_rate"].as_f64().filter(|n| *n > 0.0)
        {
            record["level_eta_seconds"] = json!(((max - xp) * 60.0 / rate).ceil());
        }
    }
    if let Some(rate) = record["xp_rate"].as_f64() {
        record["xp_per_hour"] = json!(rate * 60.0);
    }
    Ok(record)
}

// Keep the access list on the server and include older characters whose
// history or inventory remains available after they leave the 24-hour roster.
pub fn access_scope(db: &Connection, viewer: i64) -> Result<Vec<(i64, Option<i64>, String, String)>> {
    let mut query = db.prepare(&format!(
        "SELECT c.id,c.account_id,{ACCESS},{EFFECTIVE} FROM sroster_character c WHERE {VISIBLE} ORDER BY c.id"
    ))?;
    let rows = query.query_map([viewer], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub(crate) fn access_revision(db: &Connection, viewer: i64, session: &str) -> Result<String> {
    let scope = access_scope(db, viewer)?;
    let key = hmac::Key::new(hmac::HMAC_SHA256, session.as_bytes());
    let message = format!("sroster:roster-access:v1:{}", json!(scope));
    Ok(URL_SAFE_NO_PAD.encode(hmac::sign(&key, message.as_bytes())))
}

fn training_summary<'a>(online: impl IntoIterator<Item=&'a Value>, live: &'a HashMap<i64, TrainingSighting>) -> Value {
    let mut areas = Vec::new();
    let mut seen_areas = HashSet::new();
    let mut sightings = HashMap::new();
    for member in online {
        let current = member["id"].as_i64().and_then(|id| live.get(&id));
        let named = |key: &str| member[key].as_str().filter(|name| !name.is_empty());
        let can_use_report = current.is_none_or(|reading| reading.can_use_report);
        let zone = current.and_then(|reading| reading.zone.as_deref())
            .or_else(|| named("zone").filter(|_| can_use_report));
        if let Some(area) = zone.or_else(|| named("camp"))
            && seen_areas.insert(area)
        {
            areas.push(area);
        }
        let mobs = current.and_then(|reading| reading.monsters.as_ref())
            .or_else(|| member.get("mobs").filter(|_| can_use_report));
        for name in mobs.and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
            let insertion_order = sightings.len();
            sightings.entry(name).or_insert((0, insertion_order)).0 += 1;
        }
    }
    let mut ranked = sightings.into_iter().collect::<Vec<_>>();
    ranked.sort_unstable_by_key(|(_, (count, order))| (Reverse(*count), *order));
    let nearby_monsters = ranked.into_iter().take(3).map(|(name, _)| name).collect::<Vec<_>>();
    json!({"areas":areas,"nearby_monsters":nearby_monsters})
}

pub(crate) fn training_snapshot(db: &Connection, measurements: &Measurements, viewer: i64, now: i64) -> Result<Value> {
    let mut query = db.prepare(&format!(
        "SELECT json_object('id',c.id,'zone',c.latest->'zone','camp',c.latest->'camp','mobs',c.latest->'mobs')
         FROM sroster_character c WHERE {VISIBLE} AND unixepoch(c.received_at)>=?2
            AND {INSTALLATION_ACTIVE} AND {GAME_DISCONNECTED_AT} IS NULL ORDER BY c.server,c.name,c.id"
    ))?;
    let online = query.query_map(params![viewer, now - ONLINE_SECONDS], |row| {
        let raw: String = row.get(0)?;
        serde_json::from_str::<Value>(&raw)
            .map_err(|error| rusqlite::Error::FromSqlConversionFailure(0, Type::Text, Box::new(error)))
    })?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(training_summary(&online, &measurements.training_sightings(db, viewer)?))
}

pub fn snapshot(db: &Connection, measurements: &Measurements, owner: i64, now: i64) -> Result<Value> {
    let sql = format!(
        "SELECT {COLUMNS},{ACCESS} AS access,{EFFECTIVE},{LIVE_JOB_GOODS},{PERSONAL_STORAGE_GOLD},
                {GAME_DISCONNECTED_AT} AS game_disconnected_at,{INSTALLATION_ACTIVE} AS installation_active
         FROM sroster_character c WHERE {VISIBLE} AND unixepoch(c.received_at)>=?2 ORDER BY c.server,c.name,c.id"
    );
    let mut statement = db.prepare(&sql)?;
    let members = statement
        .query_map(params![owner, now - 86400], |r| {
            let mut record = member(r, now)?;
            record["access"] = json!(r.get::<_, String>("access")?);
            Ok(record)
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let online: Vec<_> = members.iter().filter(|m| m["online"] == true).collect();
    let rates: Option<Vec<_>> = online.iter().map(|m| m["xp_rate"].as_f64()).collect();
    let mean = rates
        .filter(|v| !v.is_empty())
        .map(|v| v.iter().sum::<f64>() / v.len() as f64);
    Ok(json!({"now":now,"members":members,"online":online.len(),"mean_rate":mean,
        "training":training_summary(online, &measurements.training_sightings(db, owner)?)}))
}

pub async fn party(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let player = auth::user(&app, &headers).await?;
    let measurements = app.live_measurements.clone();
    app.db(move |db| {
        let tx = db.transaction()?;
        let revision = access_revision(&tx, player.id, player.session_digest())?;
        dashboard_snapshot(&tx, &measurements, player.id, &revision).map(Json)
    }).await
}

pub(crate) fn dashboard_snapshot(
    db: &Connection, measurements: &Measurements, viewer: i64, revision: &str,
) -> Result<Value> {
    let mut data = snapshot(db, measurements, viewer, Utc::now().timestamp())?;
    data["access_revision"] = json!(revision);
    Ok(data)
}

pub async fn character_choices(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    Ok(Json(app.db(move |db| character_choices_snapshot(db, viewer)).await?))
}

pub(crate) fn character_choices_snapshot(db: &Connection, viewer: i64) -> Result<Value> {
    let mut statement = db.prepare(&format!(
        "SELECT c.id,c.name,c.server FROM sroster_character c WHERE {VISIBLE} ORDER BY c.server,c.name,c.id"
    ))?;
    let rows = statement.query_map([viewer], |r| Ok(json!({
        "id":r.get::<_,i64>(0)?,"name":r.get::<_,String>(1)?,"server":r.get::<_,String>(2)?
    })))?;
    Ok(json!({"characters":rows.collect::<rusqlite::Result<Vec<_>>>()?}))
}

pub async fn training(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    let measurements = app.live_measurements.clone();
    app.db(move |db| {
        let tx = db.transaction()?;
        training_snapshot(&tx, &measurements, viewer, Utc::now().timestamp()).map(Json)
    }).await
}

pub async fn town_returns(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    Ok(Json(app.db(move |db| town_returns_snapshot(db, viewer)).await?))
}

pub(crate) fn town_returns_snapshot(db: &Connection, viewer: i64) -> Result<Value> {
    let mut statement = db.prepare(&format!(
        "SELECT c.id,
            (SELECT n.at FROM native_console_log n
             WHERE n.character=c.id AND n.owner=c.owner_id AND n.installation=c.installation_id
               AND n.account IS c.account_id AND n.kind='return_to_town_plugin' AND n.at>=unixepoch()-86400
             ORDER BY n.at DESC,n.id DESC LIMIT 1),
            (SELECT json_object('at',g.completed,'reason',CASE WHEN s.command IS NULL THEN 'dashboard' ELSE 'schedule' END)
             FROM gameplay_commands g JOIN command_accounts a ON a.command=g.id AND a.account IS c.account_id
             LEFT JOIN schedule_commands s ON s.command=g.id
             WHERE g.target=c.id AND g.installation=c.installation_id AND g.action='return_to_town'
               AND g.status='done' AND g.arrival_observed=1 AND g.created>=unixepoch()-86460
               AND g.completed>=unixepoch()-86400 ORDER BY g.completed DESC,g.rowid DESC LIMIT 1)
         FROM sroster_character c WHERE {VISIBLE} AND {INSTALLATION_ACTIVE} AND unixepoch(c.received_at)>=unixepoch()-86400"
    ))?;
    let mut returns = Map::new();
    let rows = statement.query_map([viewer], |row| Ok((
        row.get::<_, i64>(0)?, row.get::<_, Option<i64>>(1)?, row.get::<_, Option<String>>(2)?,
    )))?;
    for row in rows {
        let (character, native, command) = row?;
        let command = command.and_then(|value| serde_json::from_str::<Value>(&value).ok());
        let command_time = command.as_ref().and_then(|value| value["at"].as_i64());
        let newest = match native {
            Some(at) if command_time.is_none_or(|time| at > time) => json!({"at":at,"reason":"plugin"}),
            _ => command.unwrap_or(Value::Null),
        };
        returns.insert(character.to_string(), newest);
    }
    Ok(json!({"returns":returns}))
}

pub async fn detail(
    State(app): State<App>,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> Result<Json<Value>> {
    let player = auth::user(&app, &headers).await?;
    app.db(move |db| {
        let tx = db.transaction()?;
        detail_snapshot(&tx, player.id, id).map(Json)
    }).await
}

pub(crate) fn detail_snapshot(db: &Connection, viewer: i64, id: i64) -> Result<Value> {
    let sql = format!(
        "SELECT {COLUMNS},{ACCESS} AS access,{EFFECTIVE},{LIVE_JOB_GOODS},{PERSONAL_STORAGE_GOLD},
                {GAME_DISCONNECTED_AT} AS game_disconnected_at,{INSTALLATION_ACTIVE} AS installation_active,c.account_id
         FROM sroster_character c WHERE {VISIBLE} AND c.id=?2"
    );
    let (mut character, access, account) = db.query_row(&sql, params![viewer, id], |row| {
        Ok((member(row, Utc::now().timestamp())?, row.get::<_, String>("access")?,
            row.get::<_, Option<i64>>("account_id")?))
    })?;
    if character["online"] == true
        && let Some(account) = account
        && let Some(since) = character["overview_since"].as_i64()
        && let Some(at) = character["reported_at"].as_i64()
        && let Some(average) = crate::history::ping::live_average(db, id, account, since, at)?
    {
        character["ping_average"] = json!(average);
    }
    Ok(json!({"character": character, "access": access}))
}
