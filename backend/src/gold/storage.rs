use std::collections::{BTreeMap, HashSet};

use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

use crate::{db::Result, telemetry::Previous};

use super::{STORAGE_ADJUSTMENT, StorageKind, balance_change, town};

pub(crate) enum ExactStorage {
    Absent,
    Present { personal: bool, complete: bool },
}

impl ExactStorage {
    pub(crate) const UNCONFIRMED: Self = Self::Present { personal: false, complete: false };
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Transfer {
    id: Uuid,
    at: i64,
    session: String,
    from_at: i64,
    movement: StorageKind,
    amount: i64,
}

impl Transfer {
    fn signed_gold(&self) -> i64 {
        match self.movement {
            StorageKind::StorageDeposit | StorageKind::GuildStorageDeposit => self.amount,
            StorageKind::StorageWithdrawal | StorageKind::GuildStorageWithdrawal => -self.amount,
        }
    }
}

struct Source<'a> {
    character: i64,
    installation: i64,
    account: i64,
    session: &'a str,
}

struct Window {
    from: i64,
    at: i64,
    opening: i64,
    balance: i64,
    bank_change: Option<i64>,
    same_guild: bool,
}

impl Source<'_> {
    fn remember_window(&self, db: &Connection, at: i64, prior: Option<&Previous>, values: &Value) -> Result<()> {
        let Some(prior) = prior.filter(|old| (1..=90).contains(&(at - old.at))) else { return Ok(()); };
        let Some((opening, balance)) = prior.gold.filter(|&n| n >= 0)
            .zip(values["gold"].as_i64().filter(|&n| n >= 0)) else { return Ok(()); };
        let bank_change = balance_change(prior.bank_gold, &values["bank_gold"]);
        let same_guild = prior.guild.as_deref()
            .is_some_and(|guild| !guild.is_empty() && values["guild"].as_str() == Some(guild));
        db.execute("INSERT INTO gold_storage_windows(character,installation,account,session,from_at,at,opening,balance,bank_change,same_guild)
            VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![self.character,self.installation,self.account,self.session,prior.at,at,opening,balance,bank_change,same_guild])?;
        Ok(())
    }

    fn window_for(&self, db: &Connection, transfer: &Transfer) -> Result<Option<Window>> {
        // Use both clocks. An event in the same second as its opening sample
        // belongs after that sample, even if the report is now historical.
        Ok(db.query_row("SELECT from_at,at,opening,balance,bank_change,same_guild FROM gold_storage_windows
            WHERE character=?1 AND installation=?2 AND account=?3 AND session=?4
            AND from_at<=?5 AND at>?5 AND at BETWEEN ?6 AND ?5+90 ORDER BY at LIMIT 1",
            params![self.character,self.installation,self.account,self.session,transfer.from_at,transfer.at],
            |row| Ok(Window { from:row.get(0)?, at:row.get(1)?, opening:row.get(2)?, balance:row.get(3)?,
                bank_change:row.get(4)?, same_guild:row.get(5)? })).optional()?)
    }

    fn pending_personal(
        &self, db: &Connection, window: &Window, transfers: &[(String, Transfer)],
    ) -> Result<Vec<(String, i64)>> {
        // Without a bank delta this accepted interval cannot validate a personal transfer.
        if window.bank_change.is_none() {
            return Ok(Vec::new());
        }
        let mut insert = db.prepare("INSERT INTO gold_pending_personal_transfers(character,window_at,event_key,signed_gold)
            VALUES(?1,?2,?3,?4) ON CONFLICT(character,event_key) DO NOTHING")?;
        for (key, transfer) in transfers.iter().filter(|(_, transfer)| transfer.movement.personal()) {
            insert.execute(params![self.character,window.at,key,transfer.signed_gold()])?;
        }
        let mut rows = db.prepare("SELECT event_key,signed_gold FROM gold_pending_personal_transfers
            WHERE character=?1 AND window_at=?2 ORDER BY rowid")?;
        Ok(rows.query_map(params![self.character,window.at], |row| Ok((row.get(0)?,row.get(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?)
    }

    fn reconcile(&self, db: &Connection, window: &Window, transfers: Vec<(String, Transfer)>, late: bool) -> Result<ExactStorage> {
        let mut query = db.prepare(&format!("SELECT event_key,kind,{STORAGE_ADJUSTMENT} FROM character_events
            WHERE character=?1 AND account=?2 AND at=?3 AND wallet_since=?4
            AND kind IN ('storage_deposit','storage_withdrawal','guild_storage_deposit','guild_storage_withdrawal')"))?;
        let previous = query.query_map(params![self.character,self.account,window.at,window.from], |row| {
            Ok((row.get::<_,String>(0)?,row.get::<_,String>(1)?,row.get::<_,i64>(2)?))
        })?.collect::<rusqlite::Result<Vec<_>>>()?;
        let exact_personal: i128 = previous.iter().filter(|(key,kind,_)| key.starts_with("storage:") && kind.starts_with("storage_"))
            .map(|(_,_,amount)| i128::from(*amount)).sum();
        let old_personal: i128 = previous.iter().filter(|(_,kind,_)| kind.starts_with("storage_"))
            .map(|(_,_,amount)| i128::from(*amount)).sum();
        let pending = self.pending_personal(db, window, &transfers)?;
        let has_personal = !pending.is_empty() || transfers.iter().any(|(_, transfer)| transfer.movement.personal());
        let has_guild = transfers.iter().any(|(_, transfer)| !transfer.movement.personal());
        let new_personal: i128 = pending.iter().map(|(_,change)| i128::from(*change)).sum();
        let bank = window.bank_change.map(i128::from);
        let personal = !pending.is_empty() && bank == Some(exact_personal + new_personal);
        let guild = has_guild && window.same_guild;
        // A previously verified personal net still accounts for the bank change
        // while a late subset is waiting for its companion acknowledgements.
        let verified_personal = previous.iter().any(|(_,kind,_)| kind.starts_with("storage_"));
        let personal_net_known = personal || match bank {
            None => !has_personal,
            Some(change) => change == old_personal && (!has_personal || late && verified_personal),
        };
        let complete = personal_net_known && (!has_guild || guild);

        let mut adjustment = 0;
        for (key, kind, amount) in previous.iter().filter(|(key,kind,_)| key.starts_with("report:")
            && if kind.starts_with("storage_") { personal } else { guild }) {
            // An exact receipt replaces the inference from a legacy report at
            // this same closing sample. It never replaces another native UUID.
            db.execute("DELETE FROM character_events WHERE character=?1 AND account=?2 AND at=?3 AND event_key=?4 AND kind=?5",
                params![self.character,self.account,window.at,key,kind])?;
            adjustment -= i128::from(*amount);
        }
        let mut insert = db.prepare("INSERT INTO character_events(character,account,event_key,at,kind,amount,wallet_since)
            VALUES(?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(character,event_key) DO NOTHING")?;
        if personal {
            for (key, change) in pending {
                let movement = if change < 0 { StorageKind::StorageWithdrawal } else { StorageKind::StorageDeposit };
                if insert.execute(params![self.character,self.account,key,window.at,movement.event(),change.abs(),window.from])? != 0 {
                    adjustment += i128::from(change);
                }
            }
            db.execute("DELETE FROM gold_pending_personal_transfers WHERE character=?1 AND window_at=?2",
                params![self.character,window.at])?;
        }
        for (key, transfer) in transfers.into_iter().filter(|(_, transfer)| guild && !transfer.movement.personal()) {
            if insert.execute(params![self.character,self.account,key,window.at,transfer.movement.event(),transfer.amount,window.from])? != 0 {
                adjustment += i128::from(transfer.signed_gold());
            }
        }
        if late {
            if personal || guild {
                db.execute("INSERT INTO gold_wallet_observations(character,account,at,balance) VALUES(?1,?2,?3,?4),(?1,?2,?5,?6)
                    ON CONFLICT DO NOTHING", params![self.character,self.account,window.from,window.opening,window.at,window.balance])?;
            }
            town::revise_for_storage(db, (self.character,self.account), (window.from,window.at), window.balance,
                complete.then_some(adjustment))?;
        }
        Ok(ExactStorage::Present { personal, complete })
    }
}

pub(crate) fn record(
    db: &Connection, (character,installation,account): (i64,i64,i64), session: &str, at: i64,
    prior: Option<&Previous>, values: &Value, pending: Option<&Value>,
) -> Result<ExactStorage> {
    let source = Source { character, installation, account, session };
    source.remember_window(db, at, prior, values)?;
    let Some(pending) = pending else { return Ok(ExactStorage::Absent); };
    let Some(receipts) = pending.as_array().filter(|rows| rows.len() <= 64) else { return Ok(ExactStorage::UNCONFIRMED); };
    let mut current = ExactStorage::Absent;
    let mut unmatched_current = false;
    let mut seen = HashSet::new();
    let mut matched = BTreeMap::new();
    let mut recorded = db.prepare("SELECT 1 FROM character_events WHERE character=?1 AND event_key=?2
        UNION ALL SELECT 1 FROM gold_pending_personal_transfers WHERE character=?1 AND event_key=?2 LIMIT 1")?;
    for raw in receipts {
        let Ok(transfer) = Transfer::deserialize(raw) else { return Ok(ExactStorage::UNCONFIRMED); };
        if transfer.session != session || transfer.at < at - 86400 || !seen.insert(transfer.id) {
            continue;
        }
        if transfer.from_at >= at || !(transfer.from_at..=at).contains(&transfer.at)
            || !(1..=(1_i64 << 53) - 1).contains(&transfer.amount) {
            return Ok(ExactStorage::UNCONFIRMED);
        }
        let key = format!("storage:{}", transfer.id);
        if recorded.exists(params![character,key])? {
            continue;
        }
        let Some(window) = source.window_for(db, &transfer)? else {
            if prior.is_none_or(|old| transfer.at > old.at) {
                unmatched_current = true;
            }
            continue;
        };
        matched.entry(window.at).or_insert_with(|| (window, Vec::new())).1.push((key,transfer));
    }
    for (closing, (window, transfers)) in matched {
        let observed = source.reconcile(db, &window, transfers, closing != at)?;
        if closing == at {
            current = observed;
        }
    }
    Ok(match (current, unmatched_current) {
        (ExactStorage::Present { personal, .. }, true) => ExactStorage::Present { personal, complete: false },
        (ExactStorage::Absent, true) => ExactStorage::UNCONFIRMED,
        (value, false) => value,
    })
}
