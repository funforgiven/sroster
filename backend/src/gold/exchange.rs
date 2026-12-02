use crate::db::Result;
use rusqlite::{Connection, params};
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

const MAX_EXACT_GOLD: u64 = (1 << 53) - 1;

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
    db: &Connection, character: i64, account: i64, session: &str, at: i64, events: &Value,
) -> Result<()> {
    let Some(events) = events.as_array().filter(|events| events.len() <= 64) else { return Ok(()); };
    let mut insert = db.prepare(
        "INSERT INTO character_events(character,account,event_key,at,kind,amount,wallet_since)
         VALUES(?1,?2,?3,?4,'exchange_gold',?5,?6) ON CONFLICT(character,event_key) DO NOTHING",
    )?;
    for entry in events {
        let Ok(event) = serde_json::from_value::<Settlement>(entry.clone()) else { continue; };
        if event.session != session || !(at - 86400..=event.at).contains(&event.from_at) || event.at > at
            || event.amount == 0 || event.amount.unsigned_abs() > MAX_EXACT_GOLD {
            continue;
        }
        insert.execute(params![character, account, event.id.to_string(), event.at, event.amount, event.from_at])?;
    }
    Ok(())
}
