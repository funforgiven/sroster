use rusqlite::{Connection, params};
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

use crate::{
    db::Result,
    history::{self, StallSale, StallSeller},
    telemetry::{Previous, Report},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    id: Uuid,
    at: i64,
    sale_session: String,
    balance_from_at: Option<i64>,
    stall_sale: StallSale,
}

pub(crate) fn record(
    db: &Connection,
    (character, installation, account): (i64, i64, Option<i64>),
    report: &Report,
    values: &Value,
    prior: Option<&Previous>,
) -> Result<Option<i128>> {
    let raw = report.measurements.get("stall_sale_events");
    let attached = raw.is_some_and(|raw| raw.as_array().is_none_or(|events| !events.is_empty()));
    let Some((account, session)) = account.zip(report.measurements.get("game_session")
        .and_then(Value::as_str).filter(|s| crate::social::valid_session(s)))
        .filter(|_| values["stall_sale_observation"].as_bool() == Some(true)) else {
        return Ok((!attached).then_some(0));
    };
    let seller = StallSeller { character, installation, account, session };
    let mut complete = true;
    if let Some(raw) = raw {
        if let Some(observations) = raw.as_array().filter(|events| events.len() <= 128) {
            complete = record_attached(db, seller, report.at, observations)?;
        } else {
            complete = false;
        }
    }
    let Some((from, opening, balance)) = prior.filter(|old| (1..=90).contains(&(report.at - old.at)))
        .and_then(|old| old.gold.filter(|n| *n >= 0).zip(values["gold"].as_i64().filter(|n| *n >= 0))
            .map(|(before, balance)| (old.at, before, balance))) else {
        return Ok((!attached).then_some(0));
    };
    // Reconcile Sales regardless of whether the event upload or the report
    // arrived first. A known wallet anchor belongs to a single report window.
    let mut query = db.prepare("SELECT s.total_gold,coalesce(s.balance_from_at>=?5,0)
        FROM character_events e JOIN stall_sales s ON s.event=e.id
        WHERE e.character=?1 AND e.account=?2 AND s.sale_installation=?3 AND s.sale_session=?4
          AND e.at BETWEEN ?5 AND ?6 AND (s.balance_from_at IS NULL OR s.balance_from_at<?6)
          AND (e.at>?5 OR s.balance_from_at IS NULL OR s.balance_from_at>=?5)
        ORDER BY e.at,e.id LIMIT 129")?;
    let receipts = query.query_map(params![character, account, installation, session, from, report.at], |row| {
        Ok((row.get::<_, Option<i64>>(0)?, row.get::<_, bool>(1)?))
    })?.collect::<rusqlite::Result<Vec<_>>>()?;
    if receipts.len() > 128 { return Ok(None); }
    let mut priced = false;
    let mut total = 0i128;
    for (price, anchored) in receipts {
        if let Some(price) = price.filter(|_| anchored) {
            total += i128::from(price);
            priced = true;
        } else {
            complete = false;
        }
    }
    if priced {
        db.execute(
            "INSERT INTO gold_stall_credits(character,account,from_at,opening,at,balance,amount)
             VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![character, account, from, opening, report.at, balance, total.to_string()],
        )?;
    }
    Ok(complete.then_some(total))
}

fn record_attached(db: &Connection, seller: StallSeller<'_>, at: i64, observations: &[Value]) -> Result<bool> {
    let admitted = history::admitted_at(db, seller.character)?;
    let mut complete = true;
    for candidate in observations {
        let Ok(event) = Observation::deserialize(candidate) else {
            complete = false;
            continue;
        };
        if event.sale_session != seller.session || !(at - 86400..=at).contains(&event.at)
            || admitted.is_some_and(|start| event.at < start) || !event.stall_sale.valid()
        {
            complete = false;
            continue;
        }
        event.stall_sale.record(db, seller, event.id, event.at, event.balance_from_at)?;
    }
    Ok(complete)
}
