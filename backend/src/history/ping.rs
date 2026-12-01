use crate::{db::Result, telemetry::Report};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

const RETENTION: i64 = 31 * 86400;
const MAX_MS: u16 = 1000;

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Source {
    GameHostIcmp,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Ping {
    ms: u16,
    source: Source,
}

pub(crate) fn read(report: &Report, account: Option<i64>, session: Option<&str>) -> Option<Ping> {
    account.zip(session)?;
    let ping = Ping::deserialize(report.measurements.get("ping")?).ok()?;
    (ping.ms <= MAX_MS).then_some(ping)
}

impl Ping {
    pub(crate) fn record(&self, db: &Connection, character: i64, account: i64, at: i64) -> Result<()> {
        let source = match &self.source {
            Source::GameHostIcmp => "game_host_icmp",
        };
        db.execute("INSERT INTO game_ping_samples(character,account,at,ms,source) VALUES(?1,?2,?3,?4,?5)",
            params![character, account, at, self.ms, source])?;
        Ok(())
    }
}

pub(crate) fn prune(db: &Connection, now: i64) -> Result<()> {
    db.execute("DELETE FROM game_ping_samples WHERE at<?1", [now - RETENTION])?;
    Ok(())
}
