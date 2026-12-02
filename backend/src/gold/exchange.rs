use crate::{db::Result, telemetry::Previous};
use rusqlite::{Connection, Row, params};
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

const MAX_EXACT_GOLD: u64 = (1 << 53) - 1;
// The publisher's anchor was sampled before the settlement, even within the same second.
pub(super) const WALLET_AT: &str = "max(e.at,coalesce(e.wallet_since+1,e.at))";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Settlement {
    id: Uuid,
    at: i64,
    session: String,
    amount: i64,
    from_at: i64,
}

pub(crate) fn record(
    db: &Connection, (character, installation, account): (i64, i64, i64), session: &str,
    at: i64, events: &Value, prior: Option<&Previous>, balance: Option<i64>,
) -> Result<()> {
    let Some(events) = events.as_array().filter(|events| events.len() <= 64) else { return Ok(()); };
    let admitted = crate::history::admitted_at(db, character)?;
    let mut insert = db.prepare(
        "INSERT INTO character_events(character,account,event_key,at,kind,amount,wallet_since)
         VALUES(?1,?2,?3,?4,'exchange_gold',?5,?6) ON CONFLICT(character,event_key) DO NOTHING",
    )?;
    let mut accepted = false;
    for entry in events {
        let Ok(event) = serde_json::from_value::<Settlement>(entry.clone()) else { continue; };
        if event.session != session || !(at - 86400..=event.at).contains(&event.from_at) || event.at > at
            || event.from_at >= at || admitted.is_some_and(|start| event.at < start)
            || event.amount == 0 || event.amount.unsigned_abs() > MAX_EXACT_GOLD {
            continue;
        }
        if insert.execute(params![character, account, event.id.to_string(), event.at, event.amount, event.from_at])? == 0 {
            continue;
        }
        accepted = true;
        // A late receipt can refer to an earlier accepted wallet interval.
        db.execute("INSERT INTO gold_wallet_observations(character,account,at,balance)
            SELECT character,account,from_at,opening FROM gold_stall_windows
            WHERE character=?1 AND installation=?2 AND account=?3 AND session=?4 AND from_at<?5 AND at>=?5
            UNION ALL SELECT character,account,at,balance FROM gold_stall_windows
            WHERE character=?1 AND installation=?2 AND account=?3 AND session=?4 AND from_at<?5 AND at>=?5
            ON CONFLICT DO NOTHING", params![character, installation, account, session, event.at.max(event.from_at + 1)])?;
    }
    if accepted {
        let opening = prior.and_then(|previous| previous.gold.map(|gold| (previous.at, gold)));
        for (sample_at, gold) in [opening, balance.map(|gold| (at, gold))].into_iter().flatten().filter(|(_, gold)| *gold >= 0) {
            db.execute("INSERT INTO gold_wallet_observations(character,account,at,balance) VALUES(?1,?2,?3,?4)
                ON CONFLICT DO NOTHING", params![character, account, sample_at, gold])?;
        }
    }
    Ok(())
}

pub(super) fn sum_amounts(row: &Row<'_>, column: usize) -> rusqlite::Result<i128> {
    let Some(raw) = row.get::<_, Option<String>>(column)? else { return Ok(0); };
    let amounts = serde_json::from_str::<Vec<i64>>(&raw).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(column, rusqlite::types::Type::Text, Box::new(error))
    })?;
    Ok(amounts.into_iter().map(i128::from).sum())
}
