use axum::{
    Json,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
};
use chrono::{DateTime, Days, NaiveDate, NaiveTime, Utc};
use chrono_tz::Tz;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{
    auth,
    db::{ApiError, App, Result},
    progress::day_start,
    roster::VISIBLE,
    telemetry::Previous,
};

const RETENTION: i64 = 30 * 86400;

pub fn sample(db: &Connection, id: i64, account: Option<i64>, at: i64, balance: i64) -> Result<()> {
    db.execute(
        "INSERT INTO gold_samples(character,account,at,balance) VALUES(?1,?2,?3,?4)
         ON CONFLICT DO NOTHING",
        params![id, account, at, balance],
    )?;
    Ok(())
}

/// A storage log describes phBot's intent. Accept it only across two matched
/// native snapshots where the bank gained precisely that amount and the wallet fell.
pub fn confirm_deposit(
    db: &Connection,
    character: i64,
    at: i64,
    prior: &Previous,
    values: &Value,
    candidate: &Value,
) -> Result<()> {
    let Some(amount) = candidate["amount"]
        .as_i64()
        .filter(|n| (1..=10_000_000_000_000_000).contains(n))
    else {
        return Ok(());
    };
    if prior.account.is_none()
        || candidate["from_at"].as_i64() != Some(prior.at)
        || !(1..=90).contains(&(at - prior.at))
    {
        return Ok(());
    }
    let bank_delta = values["bank_gold"]
        .as_i64()
        .filter(|n| *n >= 0)
        .zip(prior.bank_gold.filter(|n| *n >= 0))
        .map(|(after, before)| after - before);
    let wallet_fell = values["gold"]
        .as_i64()
        .zip(prior.gold)
        .is_some_and(|(after, before)| after >= 0 && after < before);
    if bank_delta == Some(amount) && wallet_fell {
        db.execute(
            "INSERT INTO character_events(character,account,event_key,at,kind,amount)
            VALUES(?1,?2,?3,?4,'storage_deposit',?5) ON CONFLICT(character,event_key) DO NOTHING",
            params![
                character,
                prior.account,
                format!("report:{at}:storage_deposit"),
                at,
                amount
            ],
        )?;
    }
    Ok(())
}

#[derive(Copy, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Basis {
    #[default]
    Carried,
    Adjusted,
}

pub fn prune(db: &Connection, now: i64) -> Result<()> {
    db.execute("DELETE FROM gold_samples WHERE at<?1", [now - RETENTION])?;
    Ok(())
}

// A progress interval with a measured gold delta proves that both endpoints
// reported a balance. Gold events supply the last exact balance at that time.
pub fn backfill(db: &Connection, now: i64) -> Result<()> {
    db.execute(
        "WITH reported AS (
           SELECT character,account,at FROM character_events
           WHERE kind='gold' AND at>=?1 AND amount>=0
           UNION ALL
           SELECT character,account,at FROM progress_intervals WHERE at>=?1 AND gold_change IS NOT NULL
         ), earliest AS (
           SELECT character,account,min(at) AS at FROM reported GROUP BY character,account,at/300
         ), balances AS (
           SELECT s.*, (SELECT amount FROM character_events e WHERE e.character=s.character
             AND e.account IS s.account AND e.at<=s.at AND e.kind='gold' ORDER BY e.at DESC,e.id DESC LIMIT 1) AS balance
           FROM earliest s
         )
         INSERT INTO gold_samples(character,account,at,balance)
         SELECT character,account,at,balance FROM balances WHERE balance>=0 ON CONFLICT DO NOTHING",
        [now - RETENTION],
    )?;
    Ok(())
}

#[derive(Deserialize)]
pub struct Filter {
    timezone: String,
    days: Option<usize>,
    start: Option<String>,
    group: Option<Uuid>,
    #[serde(default)]
    basis: Basis,
}

fn bad_filter() -> ApiError {
    ApiError(
        StatusCode::BAD_REQUEST,
        "Invalid gold history period, day start or time zone.",
    )
}

struct Calendar {
    dates: Vec<NaiveDate>,
    bounds: Vec<i64>,
}

impl Calendar {
    fn new(now: DateTime<Utc>, zone: Tz, time: NaiveTime, days: usize) -> Result<Self> {
        if !matches!(days, 7 | 14 | 30) {
            return Err(bad_filter());
        }
        let mut today = now.with_timezone(&zone).date_naive();
        if now.timestamp() < day_start(today, time, zone)? {
            today = today.pred_opt().ok_or_else(bad_filter)?;
        }
        // Include one preceding day to establish the opening balance.
        let first = today
            .checked_sub_days(Days::new(days as u64))
            .ok_or_else(bad_filter)?;
        let mut dates = Vec::new();
        let mut bounds = Vec::new();
        for offset in 0..=days {
            let date = first
                .checked_add_days(Days::new(offset as u64))
                .ok_or_else(bad_filter)?;
            dates.push(date);
            bounds.push(day_start(date, time, zone)?);
        }
        bounds.push(now.timestamp() + 1);
        Ok(Self { dates, bounds })
    }
}

#[derive(Clone, Copy)]
struct Balance {
    carried: i64,
    deposits: i128,
}

#[derive(Default, Clone)]
struct BalanceDay {
    first: Option<Balance>,
    last: Option<Balance>,
    samples: usize,
}

#[derive(Default, Clone, Serialize)]
struct DayResult {
    change: Option<i64>,
    confirmed_deposits: Option<i64>,
    samples: usize,
    partial_baseline: bool,
}

fn differences(days: &[BalanceDay], basis: Basis) -> Vec<DayResult> {
    days.windows(2)
        .map(|pair| {
            let current = &pair[1];
            let prior = pair[0].last;
            let opening = prior.or(current.first.filter(|_| current.samples > 1));
            let interval = current.last.zip(opening);
            let deposits = interval.map(|(end, start)| end.deposits - start.deposits);
            let change = interval.and_then(|(end, start)| {
                let wallet = i128::from(end.carried) - i128::from(start.carried);
                let adjusted = match basis {
                    Basis::Carried => wallet,
                    Basis::Adjusted => wallet + end.deposits - start.deposits,
                };
                i64::try_from(adjusted).ok()
            });
            DayResult {
                change,
                confirmed_deposits: deposits.and_then(|n| i64::try_from(n).ok()),
                samples: current.samples,
                partial_baseline: current.samples > 0 && prior.is_none(),
            }
        })
        .collect()
}

fn overview(values: &[Option<i64>]) -> Value {
    let completed: Vec<i64> = values[..values.len() - 1]
        .iter()
        .copied()
        .flatten()
        .collect();
    let total = values
        .iter()
        .flatten()
        .map(|v| i128::from(*v))
        .sum::<i128>();
    json!({
        "today":values.last().copied().flatten(),
        "yesterday":values.get(values.len()-2).copied().flatten(),
        "average_per_day": (!completed.is_empty()).then(|| completed.iter().map(|n| *n as f64).sum::<f64>() / completed.len() as f64),
        "total": values.iter().any(Option::is_some).then(|| i64::try_from(total).ok()).flatten(),
        "completed_days_measured":completed.len()
    })
}

struct Character {
    id: i64,
    name: String,
    server: String,
    days: Vec<BalanceDay>,
    deposits: i128,
}

#[derive(Default, Clone)]
struct FleetDay {
    gold: i128,
    measured: usize,
    partial: usize,
}
impl FleetDay {
    fn change(&self) -> Option<i64> {
        if self.measured == 0 {
            return None;
        }
        i64::try_from(self.gold).ok()
    }
}

fn summarize(
    db: &Connection,
    viewer: i64,
    group: Option<Uuid>,
    calendar: &Calendar,
    now: i64,
    basis: Basis,
) -> Result<Value> {
    let members = match group {
        None => None,
        Some(group) => Some(db.query_row(
            "SELECT json_extract(g.value,'$.members') FROM roster_organization o,json_each(o.organization,'$.groups') g
             WHERE o.player=?1 AND json_extract(g.value,'$.id')=?2",
            params![viewer,group.to_string()], |r|r.get::<_,String>(0))?),
    };
    let mut stmt = db.prepare(&format!(
        "WITH visible AS (
            SELECT c.id,c.name,c.server,c.account_id FROM sroster_character c WHERE {VISIBLE}
            AND (?4 IS NULL OR c.id IN (SELECT value FROM json_each(?4)))
         ), observed AS (
            SELECT s.character,s.at,s.balance,NULL AS deposit FROM visible c JOIN gold_samples s ON s.character=c.id
            AND s.account IS c.account_id AND s.at>=?2 AND s.at<?3
            UNION ALL
            SELECT e.character,e.at,NULL,e.amount FROM visible c JOIN character_events e ON e.character=c.id
            AND e.account IS c.account_id AND e.kind='storage_deposit' AND e.at>=?2 AND e.at<?3
         )
         SELECT c.id,c.name,c.server,o.at,o.balance,o.deposit FROM visible c LEFT JOIN observed o ON o.character=c.id
         ORDER BY c.server,c.name,c.id,o.at,o.deposit DESC"))?;
    let mut rows = stmt.query(params![
        viewer,
        calendar.bounds[0].max(now - RETENTION),
        now + 1,
        members
    ])?;
    let mut characters: Vec<Character> = Vec::new();
    while let Some(row) = rows.next()? {
        let id = row.get(0)?;
        if characters.last().is_none_or(|c| c.id != id) {
            characters.push(Character {
                id,
                deposits: 0,
                name: row.get(1)?,
                server: row.get(2)?,
                days: vec![BalanceDay::default(); calendar.dates.len()],
            });
        }
        if let Some(at) = row.get::<_, Option<i64>>(3)? {
            let index = calendar.bounds.partition_point(|b| *b <= at) - 1;
            let character = characters.last_mut().unwrap();
            if let Some(deposit) = row.get::<_, Option<i64>>(5)? {
                character.deposits += i128::from(deposit);
                continue;
            }
            let day = &mut character.days[index];
            let balance = Balance {
                carried: row.get(4)?,
                deposits: character.deposits,
            };
            day.first.get_or_insert(balance);
            day.last = Some(balance);
            day.samples += 1;
        }
    }
    let mut rows = Vec::new();
    let mut daily = vec![FleetDay::default(); calendar.dates.len() - 1];
    for character in characters {
        let days = differences(&character.days, basis);
        for (total, day) in daily.iter_mut().zip(&days) {
            if let Some(n) = day.change {
                total.gold += i128::from(n);
                total.measured += 1;
                total.partial += usize::from(day.partial_baseline);
            }
        }
        let changes = days.iter().map(|d| d.change).collect::<Vec<_>>();
        rows.push(json!({"id":character.id,"name":character.name,"server":character.server,"days":days,"summary":overview(&changes)}));
    }
    let changes: Vec<_> = daily.iter().map(FleetDay::change).collect();
    let days: Vec<_> = calendar.dates[1..].iter().zip(&daily).map(|(date, day)| {
        json!({"date":date,"change":day.change(),"measured_characters":day.measured,"partial_baselines":day.partial})
    }).collect();
    Ok(json!({"basis":basis,"days":days,"summary":overview(&changes),"characters":rows}))
}

pub async fn history(
    State(app): State<App>,
    headers: HeaderMap,
    Query(f): Query<Filter>,
) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    let zone: Tz = f.timezone.parse().map_err(|_| bad_filter())?;
    let start = f.start.as_deref().unwrap_or("00:00");
    let time = NaiveTime::parse_from_str(start, "%H:%M").map_err(|_| bad_filter())?;
    if time.format("%H:%M").to_string() != start {
        return Err(bad_filter());
    }
    let now = Utc::now();
    let calendar = Calendar::new(now, zone, time, f.days.unwrap_or(30))?;
    let data = app
        .db(move |db| {
            let tx = db.transaction()?;
            summarize(&tx, viewer, f.group, &calendar, now.timestamp(), f.basis)
        })
        .await?;
    Ok(Json(data))
}

#[cfg(test)]
mod tests;
