use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{db::Result, telemetry::{Report, label}};

const DAY: i64 = 86_400;
const EXPIRY_DRIFT: i64 = 90;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    game_session: String,
    observed_at: i64,
    model: u32,
    name: Option<String>,
    period_seconds: u32,
    quota_seconds: u32,
    paused: bool,
}

pub(crate) struct Premium {
    account: i64,
    observation: Observation,
    expires_at: Option<i64>,
}

pub(crate) fn read(report: &Report, account: Option<i64>, session: Option<&str>) -> Option<Premium> {
    let (account, session) = account.zip(session)?;
    let observation = Observation::deserialize(report.measurements.get("premium")?).ok()?;
    if observation.game_session != session || !(1..=report.at).contains(&observation.observed_at)
        || observation.model == 0 || observation.quota_seconds > 2 * u32::from(u16::MAX)
        || observation.name.as_deref().is_some_and(|name| !label(name, 120))
    {
        return None;
    }
    let expires_at = if observation.period_seconds == 0 {
        None
    } else {
        Some(observation.observed_at.checked_add(i64::from(observation.period_seconds))?)
    };
    Some(Premium { account, observation, expires_at })
}

impl Premium {
    pub(crate) fn view(&self) -> Value {
        let o = &self.observation;
        json!({"model":o.model,"name":o.name,"observed_at":o.observed_at,"period_ends_at":self.expires_at,
            "quota_seconds":o.quota_seconds,"paused":o.paused})
    }

    pub(crate) fn record(&self, db: &Connection, character: i64, now: i64) -> Result<()> {
        let account = self.account;
        let o = &self.observation;
        let previous: Option<(u32, i64, i64, u8)> = db.query_row(
            "SELECT model,cycle,expires_at,stage FROM premium_periods WHERE character=?1 AND account=?2",
            params![character, account], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        ).optional()?;
        let expires = self.expires_at.unwrap_or(0);
        let remaining = expires.saturating_sub(now);
        let (same_cycle, cycle, previous_stage) = match previous {
            Some((model, cycle, prior, stage)) if model == o.model
                && (expires == 0 || (prior > 0 && o.observed_at <= prior && expires <= prior.saturating_add(EXPIRY_DRIFT))) => {
                    (true, cycle, stage)
                }
            Some((_, cycle, _, _)) => (false, cycle + 1, 0),
            None => (false, 1, 0),
        };
        let (stage, threshold) = if (1..DAY).contains(&remaining) {
            (2, 1)
        } else if (DAY..3 * DAY).contains(&remaining) {
            (1, 3)
        } else {
            (0, 0)
        };
        let stored_stage = previous_stage.max(stage);
        // On small clock corrections use the latest period for display and
        // keep the identity horizon stable for subsequent observations.
        let identity_end = if same_cycle && expires > 0 {
            expires.max(previous.map_or(0, |(_, _, prior, _)| prior))
        } else {
            expires
        };
        db.execute(
            "INSERT INTO premium_periods(character,account,model,cycle,expires_at,stage)
             VALUES(?1,?2,?3,?4,?5,?6)
             ON CONFLICT(character,account) DO UPDATE SET model=excluded.model,cycle=excluded.cycle,
             expires_at=excluded.expires_at,stage=excluded.stage",
            params![character, account, o.model, cycle, identity_end, stored_stage],
        )?;
        if stage > previous_stage {
            let added = db.execute(
                "INSERT INTO character_events(character,account,event_key,at,kind,label,amount)
                 VALUES(?1,?2,?3,?4,'entitlement_ending',?5,?6) ON CONFLICT(character,event_key) DO NOTHING",
                params![character, account, format!("premium:{account}:{cycle}:{threshold}"), now, o.name, threshold],
            )?;
            if added != 0 {
                crate::alerts::event(db, db.last_insert_rowid(), "entitlement_ending")?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
