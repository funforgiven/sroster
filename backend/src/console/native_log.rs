use crate::db::Result;
use rusqlite::{Connection, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;

const CATEGORIES: [&str; 8] = ["experience", "gold", "walking", "skills", "town", "notifications", "plugins", "other"];
const MAX_BATCH: usize = 64;
const MAX_ROWS: i64 = 1000;
const MAX_AMOUNT: i64 = 9_007_199_254_740_991;

pub(super) fn category_filter(input: Option<&str>, log_only: bool) -> Result<String> {
    let Some(input) = input else {
        let defaults: &[&str] = if log_only { &CATEGORIES } else { &[] };
        return Ok(json!(defaults).to_string());
    };
    if input.is_empty() {
        return Ok("[]".into());
    }
    let mut categories = BTreeSet::new();
    for category in input.split(',') {
        if !CATEGORIES.contains(&category) || !categories.insert(category) {
            return Err(super::invalid());
        }
    }
    Ok(json!(categories).to_string())
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Line {
    GoldPickup { amount: i64 },
    GoldDeposit { amount: i64 },
    Walk { x: i32, y: i32 },
}

impl Line {
    fn fields(self) -> Option<(&'static str, &'static str, Option<i64>, Option<i32>, Option<i32>)> {
        match self {
            Self::GoldPickup { amount } if (1..=MAX_AMOUNT).contains(&amount) =>
                Some(("gold", "gold_pickup", Some(amount), None, None)),
            Self::GoldDeposit { amount } if (1..=MAX_AMOUNT).contains(&amount) =>
                Some(("gold", "gold_deposit", Some(amount), None, None)),
            Self::Walk { x, y } if x.unsigned_abs() <= 1_000_000 && y.unsigned_abs() <= 1_000_000 =>
                Some(("walking", "walk", None, Some(x), Some(y))),
            _ => None,
        }
    }
}

pub(crate) fn record(db: &Connection, character: i64, owner: i64, installation: i64,
    account: Option<i64>, at: i64, input: Option<&Value>) -> Result<()> {
    let Some(lines) = input.and_then(Value::as_array).filter(|lines| (1..=MAX_BATCH).contains(&lines.len())) else {
        return Ok(());
    };
    // The telemetry batch is optional. Reject the log portion if any line is unknown or malformed.
    let Some(lines) = lines.iter().map(|line| serde_json::from_value::<Line>(line.clone()).ok()?.fields())
        .collect::<Option<Vec<_>>>() else {
        return Ok(());
    };
    let mut insert = db.prepare_cached("INSERT INTO native_console_log(character,owner,installation,account,at,category,kind,amount,x,y)
        VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)")?;
    for (category, kind, amount, x, y) in lines {
        insert.execute(params![character, owner, installation, account, at, category, kind, amount, x, y])?;
    }
    db.execute("DELETE FROM native_console_log WHERE character=?1 AND id < (
        SELECT id FROM native_console_log WHERE character=?1 ORDER BY id DESC LIMIT 1 OFFSET ?2)",
        params![character, MAX_ROWS - 1])?;
    Ok(())
}

pub(crate) fn prune(db: &Connection, now: i64) -> Result<()> {
    db.execute("DELETE FROM native_console_log WHERE at<?1-86400", [now])?;
    Ok(())
}
