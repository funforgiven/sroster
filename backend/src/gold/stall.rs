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

struct Window {
    from: i64,
    opening: i64,
    at: i64,
    balance: i64,
    attached_valid: bool,
    town_residual: Option<String>,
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
    let attached_valid = match raw.and_then(Value::as_array) {
        Some(events) if events.len() <= 128 => record_attached(db, seller, report.at, events)?,
        _ => raw.is_none(),
    };
    let Some((from, opening, balance)) = prior.filter(|old| (1..=90).contains(&(report.at - old.at)))
        .and_then(|old| old.gold.filter(|n| *n >= 0).zip(values["gold"].as_i64().filter(|n| *n >= 0))
            .map(|(before, balance)| (old.at, before, balance))) else {
        return Ok((!attached).then_some(0));
    };
    db.execute(
        "INSERT INTO gold_stall_windows(character,account,installation,session,from_at,opening,at,balance,attached_valid)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
        params![character, account, installation, session, from, opening, report.at, balance, attached_valid],
    )?;
    reconcile(db, seller, &Window { from, opening, at: report.at, balance, attached_valid, town_residual: None })
}

fn reconcile(db: &Connection, seller: StallSeller<'_>, window: &Window) -> Result<Option<i128>> {
    let Window { from, opening, at, balance, attached_valid, town_residual } = window;
    let StallSeller { character, account, installation, session } = seller;
    let mut query = db.prepare("SELECT s.total_gold,coalesce(s.balance_from_at>=?5,0)
        FROM character_events e JOIN stall_sales s ON s.event=e.id
        WHERE e.character=?1 AND e.account=?2 AND s.sale_installation=?3 AND s.sale_session=?4
          AND e.at BETWEEN ?5 AND ?6 AND (s.balance_from_at IS NULL OR s.balance_from_at<?6)
          AND (e.at>?5 OR s.balance_from_at IS NULL OR s.balance_from_at>=?5)
        ORDER BY e.at,e.id LIMIT 129")?;
    let receipts = query.query_map(params![character, account, installation, session, from, at], |row| {
        Ok((row.get::<_, Option<i64>>(0)?, row.get::<_, bool>(1)?))
    })?.collect::<rusqlite::Result<Vec<_>>>()?;
    let mut complete = *attached_valid && receipts.len() <= 128;
    let mut priced_total = None;
    if receipts.len() <= 128 {
        for (price, anchored) in receipts {
            if let Some(price) = price.filter(|_| anchored) {
                *priced_total.get_or_insert(0i128) += i128::from(price);
            } else {
                complete = false;
            }
        }
    }
    if let Some(total) = priced_total {
        db.execute(
            "INSERT INTO gold_stall_credits(character,account,from_at,opening,at,balance,amount)
             VALUES(?1,?2,?3,?4,?5,?6,?7)
             ON CONFLICT(character,at) DO UPDATE SET amount=excluded.amount",
            params![character, account, from, opening, at, balance, total.to_string()],
        )?;
    } else {
        db.execute(
            "INSERT INTO gold_wallet_observations(character,account,at,balance)
             SELECT character,account,from_at,opening FROM gold_stall_credits WHERE character=?1 AND at=?2
             UNION ALL
             SELECT character,account,at,balance FROM gold_stall_credits WHERE character=?1 AND at=?2
             ON CONFLICT DO NOTHING",
            params![character, at],
        )?;
        db.execute("DELETE FROM gold_stall_credits WHERE character=?1 AND at=?2", params![character, at])?;
    }
    let total = complete.then_some(priced_total.unwrap_or(0));
    if let Some(residual) = town_residual {
        let residual = residual.parse::<i128>().map_err(|_| {
            crate::db::ApiError(axum::http::StatusCode::INTERNAL_SERVER_ERROR, "Stall sale totals unavailable.")
        })?;
        super::town::save_estimate(db, character, Some(account), (*from, *at), *balance, total.map(|sales| residual - sales))?;
    }
    Ok(total)
}

pub(crate) fn reconcile_late(
    db: &Connection,
    seller: StallSeller<'_>,
    event_at: i64,
    anchor: Option<i64>,
) -> Result<bool> {
    let anchor = anchor.filter(|anchor| (1..=event_at).contains(anchor));
    // Use the same time and anchor predicates as the closing report. With a
    // known anchor only its window gets the credit. An ambiguous receipt can
    // disqualify a merchant estimate without adding a separate sale amount.
    let mut query = db.prepare(
        "SELECT from_at,opening,at,balance,attached_valid,town_residual FROM gold_stall_windows
         WHERE character=?1 AND account=?2 AND installation=?3 AND session=?4
           AND at BETWEEN ?5 AND ?5+90 AND from_at<=?5 AND (?6 IS NULL OR ?6<at)
           AND (?5>from_at OR ?6 IS NULL OR ?6>=from_at)",
    )?;
    let windows = query.query_map(params![seller.character, seller.account, seller.installation, seller.session, event_at, anchor], |row| {
        Ok(Window { from: row.get(0)?, opening: row.get(1)?, at: row.get(2)?, balance: row.get(3)?,
            attached_valid: row.get(4)?, town_residual: row.get(5)? })
    })?.collect::<rusqlite::Result<Vec<_>>>()?;
    for window in &windows {
        reconcile(db, seller, window)?;
    }
    Ok(!windows.is_empty())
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
        if event.stall_sale.record(db, seller, event.id, event.at, event.balance_from_at)? {
            reconcile_late(db, seller, event.at, event.balance_from_at)?;
        }
    }
    Ok(complete)
}
