use rusqlite::{Connection, params};
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

use crate::{
    db::Result,
    history::{self, StallSale},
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
    character: i64,
    account: Option<i64>,
    report: &Report,
    values: &Value,
    prior: Option<&Previous>,
) -> Result<Option<i128>> {
    let Some(observations) = report.measurements.get("stall_sale_events") else {
        return Ok(Some(0));
    };
    let Some((account, session)) = account.zip(report.measurements.get("game_session")
        .and_then(Value::as_str).filter(|s| crate::social::valid_session(s)))
        .filter(|_| values["stall_sale_observation"].as_bool() == Some(true)) else {
        return Ok(None);
    };
    let Some(observations) = observations.as_array().filter(|events| events.len() <= 128) else {
        return Ok(None);
    };
    if observations.is_empty() {
        return Ok(Some(0));
    }
    let admitted = history::admitted_at(db, character)?;
    let window = prior.filter(|old| (1..=90).contains(&(report.at - old.at)))
        .and_then(|old| old.gold.filter(|n| *n >= 0).zip(values["gold"].as_i64().filter(|n| *n >= 0))
            .map(|(before, balance)| (old.at, before, balance)));
    let mut complete = true;
    let mut priced = false;
    let mut total = 0i128;
    for candidate in observations {
        let Ok(event) = Observation::deserialize(candidate) else {
            complete = false;
            continue;
        };
        if event.sale_session != session || !(report.at - 86400..=report.at).contains(&event.at)
            || admitted.is_some_and(|start| event.at < start) || !event.stall_sale.valid()
        {
            complete = false;
            continue;
        }
        let price = event.stall_sale.listing.as_ref().map(|item| item.total_gold);
        if !event.stall_sale.record(db, character, account, event.id, event.at)? {
            continue;
        }
        if let Some((from, _, _)) = window && event.at >= from {
            let observed_in_window = event.balance_from_at.is_some_and(|at| {
                (from..report.at).contains(&at) && at <= event.at
            });
            if let Some(price) = price.filter(|_| observed_in_window) {
                total += i128::from(price);
                priced = true;
            } else {
                complete = false;
            }
        }
    }
    if let Some((from, before, balance)) = window && priced {
        db.execute(
            "INSERT INTO gold_stall_credits(character,account,from_at,opening,at,balance,amount)
             VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![character, account, from, before, report.at, balance, total.to_string()],
        )?;
    }
    Ok((complete && window.is_some()).then_some(total))
}
