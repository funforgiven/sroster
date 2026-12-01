use crate::{db::Result, telemetry::Report};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub(crate) const DAY: i64 = 86_400;
const EARLIEST_VIP_UNIX: u32 = 946_684_800;
const VIP_LABEL: &str = "VIP";

pub(crate) fn threshold(remaining: i64) -> (u8, i64) {
    if (1..DAY).contains(&remaining) {
        (2, 1)
    } else if (DAY..3 * DAY).contains(&remaining) {
        (1, 3)
    } else {
        (0, 0)
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Source {
    IsroLoginUnix,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    game_session: String,
    observed_at: i64,
    period_ends_at: Option<u32>,
    source: Source,
}

pub(crate) struct Vip {
    account: i64,
    observation: Observation,
}

pub(crate) fn read_vip(report: &Report, account: Option<i64>, session: Option<&str>) -> Option<Vip> {
    let (account, session) = account.zip(session)?;
    let raw = report.measurements.get("vip")?;
    raw.get("period_ends_at")?;
    let observation = Observation::deserialize(raw).ok()?;
    (observation.game_session == session
        && (1..=report.at).contains(&observation.observed_at)
        && observation.period_ends_at.is_none_or(|end| (EARLIEST_VIP_UNIX..u32::MAX).contains(&end)))
        .then_some(Vip { account, observation })
}

impl Vip {
    pub(crate) fn view(&self) -> Value {
        let o = &self.observation;
        json!({"observed_at":o.observed_at,"period_ends_at":o.period_ends_at,"source":o.source})
    }

    pub(crate) fn record(&self, db: &Connection, character: i64, now: i64) -> Result<()> {
        let account = self.account;
        let expires = i64::from(self.observation.period_ends_at.unwrap_or(0));
        let prior_stage: u8 = db.query_row(
            "SELECT stage FROM vip_periods WHERE character=?1 AND account=?2 AND expires_at=?3",
            params![character, account, expires], |r| r.get(0),
        ).optional()?.unwrap_or(0);
        let (stage, days) = threshold(expires.saturating_sub(now));
        db.execute(
            "INSERT INTO vip_periods(character,account,expires_at,stage) VALUES(?1,?2,?3,?4)
             ON CONFLICT(character,account) DO UPDATE SET expires_at=excluded.expires_at,stage=excluded.stage",
            params![character, account, expires, prior_stage.max(stage)],
        )?;
        if stage > prior_stage {
            let added = db.execute(
                "INSERT INTO character_events(character,account,event_key,at,kind,label,amount)
                 VALUES(?1,?2,?3,?4,'entitlement_ending',?5,?6) ON CONFLICT(character,event_key) DO NOTHING",
                params![character, account, format!("vip:{account}:{expires}:{days}"), now, VIP_LABEL, days],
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
