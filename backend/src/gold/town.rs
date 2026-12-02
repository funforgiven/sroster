use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Map, Value};

use crate::{db::Result, gold::STORAGE_ADJUSTMENT, telemetry::Previous};

pub(crate) struct Evidence {
    pub storage_confirmed: bool,
    pub stall_sales: Option<i128>,
}

pub(crate) fn record(
    db: &Connection,
    character: i64,
    at: i64,
    previous: Option<&Previous>,
    values: &Value,
    report: &Map<String, Value>,
    evidence: Evidence,
) -> Result<()> {
    let Some(tag) = report.get("gold_merchant").and_then(Value::as_str).filter(|tag| {
        tag.len() == 32 && tag.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    }) else {
        db.execute(
            "DELETE FROM gold_merchant_frames WHERE character=?1",
            [character],
        )?;
        return Ok(());
    };
    if let Some(prior) = previous.filter(|p| (1..=90).contains(&(at - p.at))) {
        let mut frame = db.prepare(
            "SELECT 1 FROM gold_merchant_frames WHERE character=?1 AND at=?2 AND tag=?3",
        )?;
        if let Some(stall_sales) = evidence.stall_sales
            && frame.exists(params![character, prior.at, tag])?
            && (!(report.contains_key("storage_movement") || report.contains_key("storage_transfer_events"))
                || evidence.storage_confirmed)
        {
            estimate(db, character, at, prior, values, report, stall_sales)?;
        }
    }
    db.execute(
        "INSERT INTO gold_merchant_frames(character,at,tag) VALUES(?1,?2,?3)
         ON CONFLICT(character) DO UPDATE SET at=excluded.at,tag=excluded.tag",
        params![character, at, tag],
    )?;
    Ok(())
}

fn estimate(
    db: &Connection,
    character: i64,
    at: i64,
    prior: &Previous,
    values: &Value,
    report: &Map<String, Value>,
    stall_sales: i128,
) -> Result<()> {
    let Some((before, balance)) = prior.gold.filter(|n| *n >= 0)
        .zip(values["gold"].as_i64().filter(|n| *n >= 0)) else {
        return Ok(());
    };
    let (personal, storage, deposit, pickup): (i64, i64, bool, Option<i64>) = db.query_row(
        &format!("SELECT coalesce(sum({STORAGE_ADJUSTMENT}) FILTER (WHERE kind IN ('storage_deposit','storage_withdrawal')),0),
                coalesce(sum({STORAGE_ADJUSTMENT}),0), count(*) FILTER (WHERE kind='storage_deposit')>0,
                (SELECT amount FROM gold_pickups WHERE character=?1 AND account IS ?2 AND at=?3)
            FROM character_events WHERE character=?1 AND account IS ?2 AND at=?3"),
        params![character, prior.account, at],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    let personal_storage = values["bank_gold"].as_i64().filter(|n| *n >= 0)
        .zip(prior.bank_gold.filter(|n| *n >= 0))
        .map(|(after, before)| after - before);
    if personal_storage.is_some_and(|delta| delta != personal)
        || (report.contains_key("storage_deposit") && !deposit)
        || (report.contains_key("gold_pickup") && pickup.is_none())
    {
        return Ok(());
    }
    let residual = i128::from(balance) - i128::from(before)
        + i128::from(storage) - i128::from(pickup.unwrap_or(0));
    db.execute(
        "UPDATE gold_stall_windows SET town_residual=?3 WHERE character=?1 AND at=?2",
        params![character, at, residual.to_string()],
    )?;
    save_estimate(db, character, prior.account, (prior.at, at), balance, Some(residual - stall_sales))
}

pub(super) fn revise_for_storage(
    db: &Connection, (character,account): (i64,i64), (from,at): (i64,i64), balance: i64, adjustment: Option<i128>,
) -> Result<()> {
    if adjustment == Some(0) {
        return Ok(());
    }
    let residual = db.query_row("SELECT town_residual FROM gold_stall_windows
        WHERE character=?1 AND account=?2 AND from_at=?3 AND at=?4 AND town_residual IS NOT NULL",
        params![character,account,from,at], |row| row.get::<_,String>(0)).optional()?;
    if let Some(residual) = residual {
        let revised = adjustment.and_then(|delta| residual.parse::<i128>().ok()?.checked_add(delta))
            .map(|value| value.to_string());
        db.execute("UPDATE gold_stall_windows SET town_residual=?5 WHERE character=?1 AND account=?2 AND from_at=?3 AND at=?4",
            params![character,account,from,at,revised])?;
    }
    let estimate = db.query_row("SELECT change FROM gold_town_estimates WHERE character=?1 AND account=?2 AND from_at=?3 AND at=?4",
        params![character,account,from,at], |row| row.get::<_,i64>(0)).optional()?;
    if let Some(change) = estimate {
        save_estimate(db, character, Some(account), (from,at), balance,
            adjustment.and_then(|delta| i128::from(change).checked_add(delta)))?;
    }
    Ok(())
}

pub(super) fn save_estimate(
    db: &Connection, character: i64, account: Option<i64>, (from, at): (i64, i64), balance: i64, change: Option<i128>,
) -> Result<()> {
    let change = change.and_then(|delta| i64::try_from(delta).ok());
    if matches!(change, None | Some(0)) {
        // Keep the verified closing balance when the inference that used it is withdrawn.
        db.execute(
            "INSERT INTO gold_wallet_observations(character,account,at,balance)
             SELECT character,account,at,balance FROM gold_town_estimates
             WHERE character=?1 AND at=?2 AND account IS NOT NULL AND change!=0 ON CONFLICT DO NOTHING",
            params![character, at],
        )?;
    }
    // A measured zero can conceal an exchange offset by another merchant movement.
    if let Some(change) = change.filter(|value| *value != 0 || account.is_some()) {
        db.execute(
            "INSERT INTO gold_town_estimates(character,account,at,change,balance,from_at) VALUES(?1,?2,?3,?4,?5,?6)
             ON CONFLICT(character,at) DO UPDATE SET change=excluded.change,from_at=excluded.from_at",
            params![character, account, at, change, balance, from],
        )?;
    } else {
        db.execute("DELETE FROM gold_town_estimates WHERE character=?1 AND at=?2", params![character, at])?;
    }
    Ok(())
}
