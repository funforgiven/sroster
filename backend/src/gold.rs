use std::collections::HashMap;

use axum::{
    Json,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
};
use chrono::{DateTime, Days, NaiveDate, NaiveTime, Utc};
use chrono_tz::Tz;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize, Serializer};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{
    auth,
    db::{ApiError, App, Result},
    progress::day_start,
    roster::VISIBLE,
    telemetry::Previous,
};

pub(crate) mod exchange;
pub mod preferences;
pub mod stall;
pub mod town;
use preferences::{Aggregation, Components};

const RETENTION: i64 = 30 * 86400;
const MAX_TRANSFER: i64 = 10_000_000_000_000_000;
pub(crate) const STORAGE_ADJUSTMENT: &str = "CASE kind
    WHEN 'storage_deposit' THEN amount WHEN 'guild_storage_deposit' THEN amount
    WHEN 'storage_withdrawal' THEN -amount WHEN 'guild_storage_withdrawal' THEN -amount END";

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
        .filter(|n| (1..=MAX_TRANSFER).contains(n))
    else {
        return Ok(());
    };
    if prior.account.is_none()
        || candidate["from_at"].as_i64() != Some(prior.at)
        || !(1..=90).contains(&(at - prior.at))
    {
        return Ok(());
    }
    if balance_change(prior.bank_gold, &values["bank_gold"]) == Some(amount)
        && balance_change(prior.gold, &values["gold"]).is_some_and(|change| change < 0)
    {
        storage_event(db, character, at, prior, "storage_deposit", amount)?;
    }
    Ok(())
}

fn balance_change(before: Option<i64>, after: &Value) -> Option<i64> {
    let before = before.filter(|n| *n >= 0)?;
    Some(after.as_i64().filter(|n| *n >= 0)? - before)
}

fn storage_event(db: &Connection, character: i64, at: i64, prior: &Previous, kind: &str, amount: i64) -> Result<()> {
    db.execute(
        "INSERT INTO character_events(character,account,event_key,at,kind,amount,wallet_since)
        VALUES(?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(character,event_key) DO NOTHING",
        params![character, prior.account, format!("report:{at}:{kind}"), at, kind, amount, prior.at],
    )?;
    Ok(())
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum StorageKind {
    StorageDeposit,
    StorageWithdrawal,
    GuildStorageDeposit,
    GuildStorageWithdrawal,
}

impl StorageKind {
    fn event(self) -> &'static str {
        match self {
            Self::StorageDeposit => "storage_deposit",
            Self::StorageWithdrawal => "storage_withdrawal",
            Self::GuildStorageDeposit => "guild_storage_deposit",
            Self::GuildStorageWithdrawal => "guild_storage_withdrawal",
        }
    }

    fn personal(self) -> bool {
        matches!(self, Self::StorageDeposit | Self::StorageWithdrawal)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StorageTransfer {
    id: Uuid,
    at: i64,
    session: String,
    from_at: i64,
    movement: StorageKind,
    amount: i64,
}

pub(crate) enum ExactStorage {
    Absent,
    Present { personal: bool, complete: bool },
}

const UNCONFIRMED_STORAGE: ExactStorage = ExactStorage::Present { personal: false, complete: false };

pub(crate) fn confirm_storage_transfers(
    db: &Connection, character: i64, at: i64, prior: &Previous, values: &Value, pending: &Value,
) -> Result<ExactStorage> {
    let (Some(account), Some(session), Some(receipts)) = (prior.account, prior.game_session.as_deref(), pending.as_array())
    else { return Ok(UNCONFIRMED_STORAGE); };
    if receipts.len() > 64 || !(1..=90).contains(&(at - prior.at))
        || balance_change(prior.gold, &values["gold"]).is_none() {
        return Ok(UNCONFIRMED_STORAGE);
    }
    let mut admitted = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut recorded = db.prepare("SELECT 1 FROM character_events WHERE character=?1 AND event_key=?2")?;
    for receipt in receipts {
        let Ok(receipt) = StorageTransfer::deserialize(receipt) else { return Ok(UNCONFIRMED_STORAGE); };
        if receipt.session != session || receipt.from_at < prior.at {
            continue;
        }
        if receipt.from_at >= at || !(receipt.from_at..=at).contains(&receipt.at)
            || !(1..=(1_i64 << 53) - 1).contains(&receipt.amount) {
            return Ok(UNCONFIRMED_STORAGE);
        }
        if seen.insert(receipt.id) {
            let key = format!("storage:{}", receipt.id);
            if !recorded.exists(params![character, key])? {
                admitted.push((key, receipt));
            }
        }
    }
    if admitted.is_empty() {
        return Ok(ExactStorage::Absent);
    }
    let personal_net = admitted.iter().filter_map(|(_, receipt)| match receipt.movement {
        StorageKind::StorageDeposit => Some(receipt.amount),
        StorageKind::StorageWithdrawal => Some(-receipt.amount),
        _ => None,
    }).map(i128::from).sum::<i128>();
    let bank = balance_change(prior.bank_gold, &values["bank_gold"]);
    let has_personal = admitted.iter().any(|(_, receipt)| receipt.movement.personal());
    let has_guild = admitted.iter().any(|(_, receipt)| !receipt.movement.personal());
    let personal = has_personal && bank.map(i128::from) == Some(personal_net);
    let same_guild = prior.guild.as_deref()
        .is_some_and(|guild| !guild.is_empty() && values["guild"].as_str() == Some(guild));
    let complete = (personal || !has_personal && bank.unwrap_or(0) == 0) && (!has_guild || same_guild);
    let mut insert = db.prepare("INSERT INTO character_events(character,account,event_key,at,kind,amount,wallet_since)
        VALUES(?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(character,event_key) DO NOTHING")?;
    for (key, receipt) in admitted.into_iter().filter(|(_, receipt)| {
        if receipt.movement.personal() { personal } else { same_guild }
    }) {
        insert.execute(params![character, account, key, at, receipt.movement.event(), receipt.amount, prior.at])?;
    }
    Ok(ExactStorage::Present { personal, complete })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Movement {
    from_at: i64,
    kinds: Vec<StorageKind>,
    guild_change: Option<i64>,
}

/// Confirms a direction marker using the amount implied by the accepted balances.
pub(crate) fn confirm_storage_movement(
    db: &Connection, character: i64, at: i64, prior: &Previous, current: &Value, evidence: &Value,
) -> Result<bool> {
    let Ok(movement) = serde_json::from_value::<Movement>(evidence.clone()) else { return Ok(false); };
    let [kind] = movement.kinds.as_slice() else { return Ok(false); };
    if prior.account.is_none() || prior.at != movement.from_at || !(1..=90).contains(&(at - prior.at)) {
        return Ok(false);
    }
    let Some(wallet) = balance_change(prior.gold, &current["gold"]) else { return Ok(false); };
    let personal = balance_change(prior.bank_gold, &current["bank_gold"]);
    let guild = movement.guild_change.filter(|change| {
        prior.guild.as_deref().is_some_and(|name| !name.is_empty() && current["guild"].as_str() == Some(name))
            && *change == -wallet && personal.unwrap_or(0) == 0
    });
    let (change, direction) = match kind {
        StorageKind::StorageDeposit => (personal, 1),
        StorageKind::StorageWithdrawal => (personal, -1),
        StorageKind::GuildStorageDeposit => (guild, 1),
        StorageKind::GuildStorageWithdrawal => (guild, -1),
    };
    let Some(amount) = change.and_then(|n| n.checked_mul(direction)).filter(|n| (1..=MAX_TRANSFER).contains(n))
    else { return Ok(false); };
    storage_event(db, character, at, prior, kind.event(), amount)?;
    Ok(true)
}

/// Exact pickup amounts can accompany a falling wallet when spending happened
/// in the same interval. Require a matched report boundary and known balances.
pub fn record_pickup(
    db: &Connection,
    character: i64,
    at: i64,
    prior: &Previous,
    values: &Value,
    evidence: &Value,
) -> Result<()> {
    let Some(amount) = evidence["amount"].as_i64()
        .filter(|n| (1..=10_000_000_000_000_000).contains(n)) else {
        return Ok(());
    };
    let Some(balance) = values["gold"].as_i64().filter(|n| *n >= 0) else {
        return Ok(());
    };
    if prior.gold.is_some_and(|n| n >= 0)
        && evidence["from_at"].as_i64() == Some(prior.at)
        && (1..=90).contains(&(at - prior.at))
    {
        db.execute(
            "INSERT INTO gold_pickups(character,account,at,amount,balance) VALUES(?1,?2,?3,?4,?5)
             ON CONFLICT DO NOTHING",
            params![character, prior.account, at, amount, balance],
        )?;
    }
    Ok(())
}

#[derive(Copy, Clone, Default, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
enum Basis {
    #[default]
    Carried,
    Adjusted,
    Selected,
}

#[derive(Clone, Copy)]
struct Measure {
    basis: Basis,
    components: Components,
}

impl Measure {
    fn selected(self) -> bool {
        matches!(self.basis, Basis::Selected)
    }
}

pub fn prune(db: &Connection, now: i64) -> Result<()> {
    db.execute("DELETE FROM gold_samples WHERE at<?1", [now - RETENTION])?;
    db.execute("DELETE FROM gold_pickups WHERE at<?1", [now - RETENTION])?;
    db.execute("DELETE FROM gold_stall_credits WHERE at<?1", [now - RETENTION])?;
    db.execute("DELETE FROM gold_wallet_observations WHERE at<?1", [now - RETENTION])?;
    // An attached receipt can be one day older than a slightly delayed report.
    db.execute(
        "DELETE FROM gold_stall_windows WHERE at<?1",
        [now - 86400 - crate::telemetry::REPORT_CLOCK_SKEW],
    )?;
    db.execute("DELETE FROM gold_town_estimates WHERE at<?1", [now - RETENTION])?;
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

#[derive(Clone, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub struct Filter {
    timezone: String,
    days: Option<usize>,
    start: Option<String>,
    group: Option<Uuid>,
    character: Option<i64>,
    #[serde(default)]
    basis: Basis,
}

impl Filter {
    fn period(&self) -> Result<(Tz, NaiveTime, usize)> {
        if self.character.is_some() && self.group.is_some() {
            return Err(ApiError(StatusCode::BAD_REQUEST, "Choose a character or a group."));
        }
        let zone = self.timezone.parse().map_err(|_| bad_filter())?;
        let start = self.start.as_deref().unwrap_or("00:00");
        let time = NaiveTime::parse_from_str(start, "%H:%M").map_err(|_| bad_filter())?;
        let days = self.days.unwrap_or(30);
        if time.format("%H:%M").to_string() != start || !matches!(days, 7 | 14 | 30) {
            return Err(bad_filter());
        }
        Ok((zone, time, days))
    }

    pub(crate) fn valid(&self) -> bool {
        self.character.is_none_or(|id| id > 0) && self.period().is_ok()
    }

    pub(crate) fn includes_reporter(&self, id: i64) -> bool {
        self.character.is_none_or(|target| target == id)
    }
}

#[derive(Default)]
struct Scope {
    group: Option<Uuid>,
    character: Option<i64>,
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
    storage_adjustment: i128,
    picked_up: i128,
    stall_sales: i128,
    exchange: i128,
    town_sales: i128,
    town_spend: i128,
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
    storage_adjustment: Option<i64>,
    samples: usize,
    partial_baseline: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    components: Option<Amounts>,
}

#[derive(Clone, Copy, Default)]
struct Amounts {
    picked_up: i128,
    stall_sales: i128,
    exchange: i128,
    town_sales: i128,
    town_spend: i128,
    other: i128,
}

impl Amounts {
    fn selected(self, components: Components) -> i128 {
        let picked_up = if components.picked_up { self.picked_up } else { 0 };
        let stall_sales = if components.stall_sales { self.stall_sales } else { 0 };
        let exchange = if components.exchange { self.exchange } else { 0 };
        let town_sales = if components.town_sales { self.town_sales } else { 0 };
        let town_spend = if components.town_spend { self.town_spend } else { 0 };
        let other = if components.other { self.other } else { 0 };
        picked_up + stall_sales + exchange + town_sales + town_spend + other
    }
}

impl Serialize for Amounts {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        json!({
            "picked_up": i64::try_from(self.picked_up).ok(),
            "stall_sales": i64::try_from(self.stall_sales).ok(),
            "exchange": i64::try_from(self.exchange).ok(),
            "town_sales": i64::try_from(self.town_sales).ok(),
            "town_spend": i64::try_from(self.town_spend).ok(),
            "other": i64::try_from(self.other).ok(),
        }).serialize(serializer)
    }
}

fn differences(days: &[BalanceDay], measure: Measure) -> Vec<DayResult> {
    days.windows(2)
        .map(|pair| {
            let current = &pair[1];
            let prior = pair[0].last;
            let opening = prior.or(current.first.filter(|_| current.samples > 1));
            let interval = current.last.zip(opening);
            let deposits = interval.map(|(end, start)| end.deposits - start.deposits);
            let storage_adjustment = interval.map(|(end, start)| end.storage_adjustment - start.storage_adjustment);
            let mut components = None;
            let change = interval.and_then(|(end, start)| {
                let wallet = i128::from(end.carried) - i128::from(start.carried);
                let adjusted = wallet + end.storage_adjustment - start.storage_adjustment;
                let change = match measure.basis {
                    Basis::Carried => wallet,
                    Basis::Adjusted => adjusted,
                    Basis::Selected => {
                        let picked_up = end.picked_up - start.picked_up;
                        let stall_sales = end.stall_sales - start.stall_sales;
                        let exchange = end.exchange - start.exchange;
                        let town_sales = end.town_sales - start.town_sales;
                        let town_spend = end.town_spend - start.town_spend;
                        let amounts = Amounts {
                            picked_up,
                            stall_sales,
                            exchange,
                            town_sales,
                            town_spend,
                            other: adjusted - picked_up - stall_sales - exchange - town_sales - town_spend,
                        };
                        components = Some(amounts);
                        amounts.selected(measure.components)
                    }
                };
                i64::try_from(change).ok()
            });
            DayResult {
                change,
                confirmed_deposits: deposits.and_then(|n| i64::try_from(n).ok()),
                storage_adjustment: storage_adjustment.and_then(|n| i64::try_from(n).ok()),
                samples: current.samples,
                partial_baseline: current.samples > 0 && prior.is_none(),
                components,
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
    storage_adjustment: i128,
    picked_up: i128,
    stall_sales: i128,
    exchange: i128,
    town_sales: i128,
    town_spend: i128,
}

struct Series {
    id: i64,
    name: String,
    server: String,
    days: Vec<DayResult>,
}

#[derive(Default, Clone)]
struct FleetDay {
    gold: i128,
    measured: usize,
    partial: usize,
    components: Option<Amounts>,
}
impl FleetDay {
    fn change(&self) -> Option<i64> {
        if self.measured == 0 {
            return None;
        }
        i64::try_from(self.gold).ok()
    }

    fn add(&mut self, day: &DayResult) {
        if let Some(change) = day.change {
            self.gold += i128::from(change);
            self.measured += 1;
            self.partial += usize::from(day.partial_baseline);
        }
        if let Some(amounts) = day.components {
            let total = self.components.get_or_insert_with(Amounts::default);
            total.picked_up += amounts.picked_up;
            total.stall_sales += amounts.stall_sales;
            total.exchange += amounts.exchange;
            total.town_sales += amounts.town_sales;
            total.town_spend += amounts.town_spend;
            total.other += amounts.other;
        }
    }
}

fn series(
    db: &Connection,
    viewer: i64,
    scope: Scope,
    calendar: &Calendar,
    now: i64,
    measure: Measure,
    excluded: &[i64],
) -> Result<Vec<Series>> {
    let members = match scope.group {
        None => None,
        Some(group) => Some(db.query_row(
            "SELECT json_extract(g.value,'$.members') FROM roster_organization o,json_each(o.organization,'$.groups') g
             WHERE o.player=?1 AND json_extract(g.value,'$.id')=?2",
            params![viewer,group.to_string()], |r|r.get::<_,String>(0))?),
    };
    let exchange_at = exchange::WALLET_AT;
    let mut stmt = db.prepare(&format!(
        "WITH visible AS (
            SELECT c.id,c.name,c.server,c.account_id,c.reported_at,c.latest FROM sroster_character c WHERE {VISIBLE}
            AND (?4 IS NULL OR c.id IN (SELECT value FROM json_each(?4)))
            AND (?5 IS NULL OR c.id=?5)
            AND c.id NOT IN (SELECT value FROM json_each(?6))
         ), town AS (
            SELECT t.character,t.at,t.balance,t.change,
                (SELECT json_group_array(e.amount) FROM character_events e
                 WHERE e.character=t.character AND e.account IS t.account AND e.kind='exchange_gold' AND e.amount IS NOT NULL
                   AND e.at BETWEEN t.from_at AND t.at AND {exchange_at}>t.from_at AND {exchange_at}<=t.at) AS exchange_amounts
            FROM visible c JOIN gold_town_estimates t ON t.character=c.id
            AND t.account IS c.account_id AND t.at>=?2 AND t.at<?3 WHERE ?7
         ), observed AS (
            SELECT s.character,s.at,s.balance,NULL AS deposit,NULL AS storage,NULL AS pickup,NULL AS town,NULL AS stall,
                NULL AS exchange_amount,NULL AS town_exchanges
            FROM visible c JOIN gold_samples s ON s.character=c.id
            AND s.account IS c.account_id AND s.at>=?2 AND s.at<?3
            UNION ALL
            SELECT e.character,e.at,NULL,CASE WHEN e.kind='storage_deposit' THEN e.amount END,{STORAGE_ADJUSTMENT},NULL,NULL,NULL,NULL,NULL
            FROM visible c JOIN character_events e ON e.character=c.id AND e.account IS c.account_id
            AND e.kind IN ('storage_deposit','storage_withdrawal','guild_storage_deposit','guild_storage_withdrawal') AND e.at>=?2 AND e.at<?3
            UNION ALL
            SELECT p.character,p.at,p.balance,NULL,NULL,p.amount,NULL,NULL,NULL,NULL FROM visible c JOIN gold_pickups p ON p.character=c.id
            AND p.account IS c.account_id AND p.at>=?2 AND p.at<?3 WHERE ?7
            UNION ALL
            SELECT character,at,balance,NULL,NULL,NULL,change,NULL,NULL,exchange_amounts
            FROM town WHERE change!=0 OR json_array_length(exchange_amounts)>0
            UNION ALL
            SELECT s.character,s.at,s.balance,NULL,NULL,NULL,NULL,s.amount,NULL,NULL FROM visible c JOIN gold_stall_credits s ON s.character=c.id
            AND s.account IS c.account_id AND s.at>=?2 AND s.at<?3 WHERE ?7
            UNION ALL
            SELECT s.character,s.from_at,s.opening,NULL,NULL,NULL,NULL,NULL,NULL,NULL FROM visible c JOIN gold_stall_credits s ON s.character=c.id
            AND s.account IS c.account_id AND s.from_at>=?2 AND s.at<?3 WHERE ?7
            UNION ALL
            SELECT w.character,w.at,w.balance,NULL,NULL,NULL,NULL,NULL,NULL,NULL FROM visible c JOIN gold_wallet_observations w ON w.character=c.id
            AND w.account IS c.account_id AND w.at>=?2 AND w.at<?3 WHERE ?7
            UNION ALL
            SELECT c.id,c.reported_at,json_extract(c.latest,'$.gold'),NULL,NULL,NULL,NULL,NULL,NULL,NULL FROM visible c
            WHERE ?7 AND c.reported_at>=?2 AND c.reported_at<?3
            AND json_type(c.latest,'$.gold')='integer' AND json_extract(c.latest,'$.gold')>=0
            UNION ALL
            SELECT e.character,{exchange_at},NULL,NULL,NULL,NULL,NULL,NULL,e.amount,NULL
            FROM visible c JOIN character_events e ON e.character=c.id AND e.account IS c.account_id
                AND e.kind='exchange_gold' AND e.amount IS NOT NULL AND e.at>=?2-1 AND e.at<?3
            WHERE ?7 AND {exchange_at}>=?2 AND {exchange_at}<?3
         ), moments AS (
            SELECT character,at,max(balance) AS balance,sum(deposit) AS deposit,sum(storage) AS storage,
                max(pickup) AS pickup,max(town) AS town,max(stall) AS stall,
                CASE WHEN count(exchange_amount)>0 THEN json_group_array(exchange_amount) FILTER (WHERE exchange_amount IS NOT NULL) END AS exchanges,
                max(town_exchanges) AS town_exchanges
            FROM observed GROUP BY character,at
         )
         SELECT c.id,c.name,c.server,o.at,o.balance,o.deposit,o.storage,o.pickup,o.town,o.stall,o.exchanges,o.town_exchanges
         FROM visible c LEFT JOIN moments o ON o.character=c.id
         ORDER BY c.server,c.name,c.id,o.at"))?;
    let mut rows = stmt.query(params![
        viewer,
        calendar.bounds[0].max(now - RETENTION),
        calendar.bounds[calendar.bounds.len() - 1],
        members,
        scope.character,
        json!(excluded).to_string(),
        measure.selected(),
    ])?;
    let mut characters: Vec<Character> = Vec::new();
    while let Some(row) = rows.next()? {
        let id = row.get(0)?;
        if characters.last().is_none_or(|c| c.id != id) {
            characters.push(Character {
                id,
                deposits: 0,
                storage_adjustment: 0,
                picked_up: 0,
                stall_sales: 0,
                exchange: 0,
                town_sales: 0,
                town_spend: 0,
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
            }
            if let Some(storage) = row.get::<_, Option<i64>>(6)? {
                character.storage_adjustment += i128::from(storage);
            }
            if let Some(picked_up) = row.get::<_, Option<i64>>(7)? {
                character.picked_up += i128::from(picked_up);
            }
            if let Some(town) = row.get::<_, Option<i64>>(8)? {
                let town = i128::from(town) - exchange::sum_amounts(row, 11)?;
                character.town_sales += town.max(0);
                character.town_spend += town.min(0);
            }
            character.exchange += exchange::sum_amounts(row, 10)?;
            if let Some(stall) = row.get::<_, Option<String>>(9)? {
                character.stall_sales += stall.parse::<i128>()
                    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Stall sale totals unavailable."))?;
            }
            let Some(carried) = row.get::<_, Option<i64>>(4)? else {
                continue;
            };
            let day = &mut character.days[index];
            let balance = Balance {
                carried,
                deposits: character.deposits,
                storage_adjustment: character.storage_adjustment,
                picked_up: character.picked_up,
                stall_sales: character.stall_sales,
                exchange: character.exchange,
                town_sales: character.town_sales,
                town_spend: character.town_spend,
            };
            day.first.get_or_insert(balance);
            day.last = Some(balance);
            day.samples += 1;
        }
    }
    if scope.character.is_some() && characters.is_empty() {
        return Err(ApiError(StatusCode::NOT_FOUND, "Character unavailable."));
    }
    Ok(characters
        .into_iter()
        .map(|c| Series {
            id: c.id,
            name: c.name,
            server: c.server,
            days: differences(&c.days, measure),
        })
        .collect())
}

fn summarize(
    db: &Connection,
    viewer: i64,
    scope: Scope,
    calendar: &Calendar,
    now: i64,
    basis: Basis,
) -> Result<Value> {
    let prefs = preferences::load(db, viewer)?;
    let exclusions: &[i64] = if scope.character.is_some() { &[] } else { &prefs.excluded };
    let measure = Measure { basis, components: prefs.components };
    let characters = series(db, viewer, scope, calendar, now, measure, exclusions)?;
    let mut rows = Vec::new();
    let mut daily = vec![FleetDay::default(); calendar.dates.len() - 1];
    for character in characters {
        let days = character.days;
        for (total, day) in daily.iter_mut().zip(&days) {
            total.add(day);
        }
        let changes = days.iter().map(|d| d.change).collect::<Vec<_>>();
        rows.push(json!({"id":character.id,"name":character.name,"server":character.server,"days":days,"summary":overview(&changes)}));
    }
    let changes: Vec<_> = daily.iter().map(FleetDay::change).collect();
    let days: Vec<_> = calendar.dates[1..].iter().zip(&daily).map(|(date, day)| {
        json!({"date":date,"change":day.change(),"measured_characters":day.measured,"partial_baselines":day.partial,
            "components":day.components})
    }).collect();
    Ok(json!({"basis":basis,"days":days,"summary":overview(&changes),"characters":rows}))
}

fn groups_for_day(db: &Connection, viewer: i64, rows: &[Series]) -> Result<Vec<Value>> {
    let mut query = db.prepare(
        "SELECT json_extract(g.value,'$.id'),json_extract(g.value,'$.name'),m.value
         FROM roster_organization o,json_each(o.organization,'$.groups') g,json_each(g.value,'$.members') m
         WHERE o.player=?1 ORDER BY g.key,m.key",
    )?;
    let mut group_indices = HashMap::<String, usize>::new();
    let mut groups = Vec::<(String, String, Option<FleetDay>)>::new();
    let mut membership = HashMap::<i64, usize>::new();
    let mut members = query.query([viewer])?;
    while let Some(member) = members.next()? {
        let id: String = member.get(0)?;
        let name = member.get(1)?;
        let index = *group_indices.entry(id.clone()).or_insert_with(|| {
            groups.push((id, name, None));
            groups.len() - 1
        });
        membership.insert(member.get(2)?, index);
    }
    let mut ungrouped = Vec::new();
    for c in rows {
        let day = &c.days[0];
        if let Some(&index) = membership.get(&c.id) {
            groups[index].2.get_or_insert_with(FleetDay::default).add(day);
        } else {
            ungrouped.push(json!({"id":c.id,"name":c.name,"server":c.server,"change":day.change}));
        }
    }
    Ok(groups
        .into_iter()
        .filter_map(|(id, name, day)| {
            day.map(|day| json!({"id":id,"name":name,"server":null,"change":day.change()}))
        })
        .chain(ungrouped)
        .collect())
}

pub(super) fn for_day(
    db: &Connection,
    viewer: i64,
    date: NaiveDate,
    zone: Tz,
    bounds: (i64, i64),
    now: i64,
    character: Option<i64>,
) -> Result<Value> {
    let prior = date.pred_opt().ok_or_else(bad_filter)?;
    let calendar = Calendar {
        dates: vec![prior, date],
        bounds: vec![day_start(prior, NaiveTime::MIN, zone)?, bounds.0, bounds.1.min(now + 1)],
    };
    let prefs = preferences::load(db, viewer)?;
    let measure = Measure { basis: Basis::Selected, components: prefs.components };
    let (exclusions, aggregation) = if character.is_some() {
        (&[][..], Aggregation::Summed)
    } else {
        (prefs.excluded.as_slice(), prefs.aggregation)
    };
    let rows = series(
        db, viewer, Scope { group: None, character }, &calendar, now, measure, exclusions,
    )?;
    let mut fleet = FleetDay::default();
    for row in &rows {
        fleet.add(&row.days[0]);
    }
    let groups = if aggregation == Aggregation::ByGroup {
        groups_for_day(db, viewer, &rows)?
    } else {
        Vec::new()
    };
    let characters: Vec<_> = rows.iter()
        .map(|row| json!({"id":row.id,"change":row.days[0].change}))
        .collect();
    Ok(json!({
        "change": fleet.change(),
        "measured_characters": fleet.measured,
        "partial_baselines": fleet.partial,
        "aggregation": aggregation,
        "components": fleet.components,
        "groups": groups,
        "characters": characters,
    }))
}

#[derive(Deserialize)]
pub struct Today {
    timezone: String,
    character: Option<i64>,
}

pub async fn today(
    State(app): State<App>,
    headers: HeaderMap,
    Query(query): Query<Today>,
) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    app.db(move |db| {
        let tx = db.transaction()?;
        today_snapshot(&tx, viewer, &query.timezone, query.character).map(Json)
    })
        .await
}

pub(crate) fn today_snapshot(db: &Connection, viewer: i64, timezone: &str, character: Option<i64>) -> Result<Value> {
    let zone: Tz = timezone.parse().map_err(|_| bad_filter())?;
    let now = Utc::now();
    let date = now.with_timezone(&zone).date_naive();
    let start = day_start(date, NaiveTime::MIN, zone)?;
    for_day(db, viewer, date, zone, (start, now.timestamp() + 1), now.timestamp(), character)
}

pub async fn history(
    State(app): State<App>,
    headers: HeaderMap,
    Query(filter): Query<Filter>,
) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    let data = app
        .db(move |db| {
            let tx = db.transaction()?;
            history_snapshot(&tx, viewer, &filter)
        })
        .await?;
    Ok(Json(data))
}

pub(crate) fn history_snapshot(db: &Connection, viewer: i64, filter: &Filter) -> Result<Value> {
    let (zone, time, days) = filter.period()?;
    let now = Utc::now();
    let calendar = Calendar::new(now, zone, time, days)?;
    let scope = Scope { group: filter.group, character: filter.character };
    summarize(db, viewer, scope, &calendar, now.timestamp(), filter.basis)
}

#[cfg(test)]
mod tests;
