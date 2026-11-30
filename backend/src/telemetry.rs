use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode, header},
};
use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

use crate::{
    auth,
    db::{ApiError, App, Result},
};

fn bad() -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, "Invalid character report.")
}
pub fn label(s: &str, max: usize) -> bool {
    !s.trim().is_empty() && s.chars().count() <= max && !s.chars().any(char::is_control)
}
fn number(v: &Value) -> bool {
    v.as_f64().is_some_and(|n| n.abs() <= 1e16)
}
type Sample = (i64, i64, f64, Option<f64>, f64);

#[derive(Deserialize)]
pub struct Report {
    pub version: i64,
    pub at: i64,
    pub name: String,
    pub server: String,
    pub level: i64,
    pub game_account_id: Option<i64>,
    #[serde(flatten)]
    pub measurements: Map<String, Value>,
}

fn clean(report: &Report) -> Map<String, Value> {
    let input = &report.measurements;
    let mut out = Map::new();
    out.insert("level".into(), json!(report.level));
    for key in [
        "hp",
        "mp",
        "hp_max",
        "mp_max",
        "xp",
        "max_xp",
        "sp",
        "scrolls",
        "durability",
        "x",
        "y",
        "gold",
        "bank_gold",
        "free_slots",
        "party_size",
        "radius",
    ] {
        if let Some(v) = input.get(key).filter(|v| number(v)) {
            out.insert(key.into(), v.clone());
        }
    }
    for key in ["profile", "weapon", "shield", "zone", "camp", "role"] {
        if let Some(v) = input
            .get(key)
            .and_then(Value::as_str)
            .filter(|v| label(v, 120))
        {
            out.insert(key.into(), json!(v));
        }
    }
    for key in ["dead", "bot_controls", "botting"] {
        if let Some(v) = input.get(key).and_then(Value::as_bool) {
            out.insert(key.into(), json!(v));
        }
    }
    for key in ["buffs", "mobs"] {
        if let Some(list) = input.get(key).and_then(Value::as_array) {
            out.insert(
                key.into(),
                json!(
                    list.iter()
                        .take(80)
                        .filter_map(Value::as_str)
                        .filter(|v| label(v, 120))
                        .collect::<Vec<_>>()
                ),
            );
        }
    }
    for key in ["potions", "masteries"] {
        if let Some(object) = input.get(key).and_then(Value::as_object) {
            let filtered: Map<_, _> = object
                .iter()
                .take(32)
                .filter(|(k, v)| label(k, 120) && number(v))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            out.insert(key.into(), Value::Object(filtered));
        }
    }
    if let Some(items) = input.get("inventory").and_then(Value::as_array) {
        let mut slots = BTreeMap::new();
        for item in items.iter().take(256) {
            let Some(slot) = item["slot"].as_i64().filter(|v| (13..256).contains(v)) else {
                continue;
            };
            let Some(name) = item["name"].as_str().filter(|v| label(v, 120)) else {
                continue;
            };
            let mut row = json!({"slot":slot,"name":name});
            for field in ["quantity", "plus", "durability"] {
                if let Some(n) = item[field].as_u64().filter(|n| *n <= 1_000_000_000_000) {
                    row[field] = json!(n);
                }
            }
            slots.insert(slot, row);
        }
        out.insert(
            "inventory".into(),
            json!(slots.into_values().collect::<Vec<_>>()),
        );
    }
    out
}

fn experience(samples: &mut Vec<Sample>, report: &Report, values: &mut Map<String, Value>) {
    let Some(xp) = values.get("xp").and_then(Value::as_f64) else {
        return;
    };
    samples.retain(|(at, ..)| report.at.saturating_sub(*at) <= 330);
    if samples.len() > 39 {
        samples.drain(0..samples.len() - 39);
    }
    let mut total = 0.0;
    if let Some(&(_, prev_level, prev_xp, prev_max, prev_total)) = samples.last() {
        let gain = if report.level == prev_level {
            xp - prev_xp
        } else if report.level == prev_level + 1 {
            prev_max
                .filter(|v| *v > 0.0)
                .map_or(-1.0, |max| max - prev_xp + xp)
        } else {
            -1.0
        };
        if gain < 0.0 {
            samples.clear();
        } else {
            total = prev_total + gain;
        }
    }
    samples.push((
        report.at,
        report.level,
        xp,
        values.get("max_xp").and_then(Value::as_f64),
        total,
    ));
    let first = samples[0];
    let elapsed = report.at - first.0;
    if elapsed >= 60 {
        values.insert(
            "xp_rate".into(),
            json!((total - first.4) * 60.0 / elapsed as f64),
        );
    }
}

pub fn save(db: &mut Connection, token_hash: String, report: Report, now: i64) -> Result<bool> {
    if report.version != 1
        || report.at.abs_diff(now) > 75
        || !(1..=255).contains(&report.level)
        || !label(&report.name, 120)
        || !label(&report.server, 120)
        || report.game_account_id.is_some_and(|n| n <= 0)
    {
        return Err(bad());
    }
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let (install,owner):(i64,i64)=tx.query_row("SELECT id,owner_id FROM sroster_installation WHERE credential_digest=?1 AND revoked_at IS NULL",
        [token_hash],|r|Ok((r.get(0)?,r.get(1)?))).optional()?.ok_or_else(auth::unauthenticated)?;
    let previous: Option<(i64, i64, String, Option<i64>, Option<bool>, Option<bool>)> = tx
        .query_row(
            "SELECT reported_at,unixepoch(received_at),xp_samples,account_id,
        json_extract(latest,'$.dead'),json_extract(latest,'$.botting') FROM sroster_character
        WHERE owner_id=?1 AND server=?2 AND name=?3",
            params![owner, report.server, report.name],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            },
        )
        .optional()?;
    let mut samples = Vec::new();
    let mut last_state = None;
    if let Some((at, seen, trail, account, dead, botting)) = previous {
        last_state = Some((account, dead, botting));
        if report.at == at {
            return Ok(false);
        }
        if report.at < at {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "Report is older than the stored report.",
            ));
        }
        if now - seen <= 90 {
            samples = serde_json::from_str(&trail)
                .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Invalid XP history."))?;
        }
    }
    let account: Option<i64> = if let Some(number) = report.game_account_id {
        tx.execute("INSERT INTO sroster_gameaccount(owner_id,server,number) VALUES (?1,?2,?3) ON CONFLICT(owner_id,server,number) DO NOTHING",params![owner,report.server,number])?;
        Some(tx.query_row(
            "SELECT id FROM sroster_gameaccount WHERE owner_id=?1 AND server=?2 AND number=?3",
            params![owner, report.server, number],
            |r| r.get(0),
        )?)
    } else {
        None
    };
    let mut measurements = clean(&report);
    experience(&mut samples, &report, &mut measurements);
    let measurements = Value::Object(measurements);
    let target:i64=tx.query_row("INSERT INTO sroster_character (owner_id,server,name,installation_id,account_id,reported_at,received_at,latest,xp_samples)
        VALUES (?1,?2,?3,?4,?5,?6,datetime(?7,'unixepoch'),?8,?9)
        ON CONFLICT(owner_id,server,name) DO UPDATE SET installation_id=excluded.installation_id,
        account_id=excluded.account_id, reported_at=excluded.reported_at,received_at=excluded.received_at,
        latest=excluded.latest,xp_samples=excluded.xp_samples RETURNING id",
        params![owner,report.server,report.name,install,account,report.at,now,measurements.to_string(),json!(samples).to_string()],|r|r.get(0))?;
    let previous_state = last_state.filter(|(previous_account, ..)| *previous_account == account);
    crate::reminders::report(
        &tx,
        target,
        now,
        &measurements,
        previous_state.is_some_and(|(_, dead, _)| dead == Some(false)),
        previous_state.is_some_and(|(_, _, botting)| botting == Some(true)),
    )?;
    tx.commit()?;
    Ok(true)
}

pub fn installation_hash(headers: &HeaderMap) -> Result<String> {
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .filter(|v| v.len() == 51 && v.starts_with("sroster_"))
        .ok_or_else(auth::unauthenticated)?;
    Ok(auth::digest(token))
}

pub async fn ingest(
    State(app): State<App>,
    headers: HeaderMap,
    body: std::result::Result<Json<Report>, axum::extract::rejection::JsonRejection>,
) -> Result<StatusCode> {
    let hash = installation_hash(&headers)?;
    let Json(report) = body.map_err(|e| match e.status() {
        StatusCode::PAYLOAD_TOO_LARGE => {
            ApiError(StatusCode::PAYLOAD_TOO_LARGE, "Report too large.")
        }
        StatusCode::UNSUPPORTED_MEDIA_TYPE => {
            ApiError(StatusCode::UNSUPPORTED_MEDIA_TYPE, "Send application/json.")
        }
        _ => bad(),
    })?;
    if app
        .db(move |db| save(db, hash, report, Utc::now().timestamp()))
        .await?
    {
        app.notify();
    }
    Ok(StatusCode::NO_CONTENT)
}
