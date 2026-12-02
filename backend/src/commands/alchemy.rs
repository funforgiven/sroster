use super::{ApiError, Result};
use axum::{Json, extract::{Path, State}, http::{HeaderMap, StatusCode}};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use crate::{auth, db::App, roster::{GAME_DISCONNECTED_AT, ONLINE_SECONDS, VISIBLE}};

pub(super) const ACTIONS: &[&str] = &[
    "add_alchemy_plus", "start_alchemy", "stop_alchemy", "clear_alchemy_queue",
];

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Plus {
    slot: u8,
    expected_revision: String,
    target: u8,
    success_ms: u32,
    failure_ms: u32,
    powder_from: Option<u8>,
    astral_from: Option<u8>,
    steady_from: Option<u8>,
    immortal_from: Option<u8>,
    lucky_from: Option<u8>,
    attempts: u16,
    skip_failure: bool,
    stop_destroyed: bool,
}

impl Plus {
    fn parse(value: Value) -> Result<Self> {
        let plus: Self = serde_json::from_value(value).map_err(|_| invalid())?;
        if plus.slot < 13 || plus.target == 0 || !(1..=10_000).contains(&plus.attempts)
            || plus.success_ms > 600_000 || plus.failure_ms > 600_000
            || !crate::telemetry::hex_revision(&plus.expected_revision)
        {
            return Err(invalid());
        }
        Ok(plus)
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Start {
    expected_revision: String,
}

fn invalid() -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, "Invalid alchemy parameters.")
}

pub(super) fn parameters(action: &str, value: Value) -> Result<Value> {
    match action {
        "add_alchemy_plus" => Ok(json!(Plus::parse(value)?)),
        "start_alchemy" | "clear_alchemy_queue" => {
            let start: Start = serde_json::from_value(value).map_err(|_| invalid())?;
            if !crate::telemetry::hex_revision(&start.expected_revision) {
                return Err(invalid());
            }
            Ok(json!(start))
        }
        "stop_alchemy" if value.as_object().is_some_and(|p| p.is_empty()) => Ok(value),
        _ => Err(invalid()),
    }
}

pub(super) fn enabled(action: &str, parameters: &Value, report: &Value) -> bool {
    match action {
        "add_alchemy_plus" => report["dead"] != true && Plus::parse(parameters.clone()).is_ok_and(|plus| {
            report["alchemy_plus_items"][plus.slot.to_string().as_str()].as_str() == Some(plus.expected_revision.as_str())
                && report["inventory"].as_array().is_some_and(|items| items.iter().any(|item| {
                    item["slot"].as_u64() == Some(u64::from(plus.slot))
                        && item["plus"].as_u64().is_some_and(|current| current < u64::from(plus.target))
                }))
        }),
        "start_alchemy" => report["dead"] != true && report["alchemy_start_revision"].as_str().is_some_and(|revision| {
            parameters["expected_revision"].as_str() == Some(revision)
        }),
        "stop_alchemy" => report["stop_alchemy_controls"] == true,
        "clear_alchemy_queue" => report["alchemy_clear_revision"].as_str().is_some_and(|revision| {
            parameters["expected_revision"].as_str() == Some(revision)
        }),
        _ => false,
    }
}

pub(crate) async fn summary(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    app.db(move |db| {
        let tx = db.transaction()?;
        summary_snapshot(&tx, viewer, id).map(Json)
    }).await
}

pub(crate) fn summary_snapshot(db: &Connection, viewer: i64, id: i64) -> Result<Value> {
    let (owner, account): (i64, Option<i64>) = db.query_row(
        &format!("SELECT c.owner_id,c.account_id FROM sroster_character c WHERE c.id=?2 AND {VISIBLE}"),
        params![viewer, id], |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let mut query = db.prepare(&format!("WITH attempts AS (
            SELECT e.label,a.slot,a.model,e.amount,e.at,e.id,e.account,
                count(*) OVER item AS attempts,max(e.amount) OVER item AS best,
                row_number() OVER (item ORDER BY e.at DESC,e.id DESC) AS latest
            FROM character_events e JOIN alchemy_attempts a ON a.event=e.id
            WHERE e.character=?1 AND e.at>=unixepoch()-86400 AND a.stone IS NULL AND (?2 OR e.account IS ?3)
            WINDOW item AS (PARTITION BY e.account,a.slot,a.model,CASE WHEN a.model IS NULL THEN e.label END)
        ) SELECT a.label,a.slot,a.attempts,a.best,a.amount,a.model,a.id,
            CASE WHEN a.model IS NOT NULL AND a.account IS c.account_id AND bag.observed_at>a.at
                    AND unixepoch(c.received_at)>=unixepoch()-{ONLINE_SECONDS} AND i.revoked_at IS NULL
                    AND {GAME_DISCONNECTED_AT} IS NULL
                THEN (SELECT json_extract(item.value,'$.plus') FROM json_each(bag.items) item
                    WHERE item.type='object' AND json_extract(item.value,'$.slot')=a.slot AND json_extract(item.value,'$.model')=a.model
                      AND json_type(item.value,'$.plus')='integer' AND json_extract(item.value,'$.plus') BETWEEN 0 AND 255)
            END AS current_plus
        FROM attempts a JOIN sroster_character c ON c.id=?1 JOIN sroster_installation i ON i.id=c.installation_id
        JOIN current_carried_inventory bag ON bag.character=c.id
        WHERE a.latest=1 ORDER BY a.at DESC,a.id DESC"))?;
    let rows = query.query_map(params![id, owner == viewer, account], |r| Ok(json!({
        "name":r.get::<_,Option<String>>(0)?,"slot":r.get::<_,u8>(1)?,"attempts":r.get::<_,i64>(2)?,
        "best":r.get::<_,Option<u8>>(3)?,"latest_plus":r.get::<_,Option<u8>>(4)?,
        "model":r.get::<_,Option<u32>>(5)?,"latest_event_id":r.get::<_,i64>(6)?,"current_plus":r.get::<_,Option<u8>>(7)?
    })))?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(json!({"items":rows}))
}

#[cfg(test)]
mod tests;
