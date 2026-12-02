use crate::{db::Result, telemetry::Report};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

const RETENTION: i64 = 31 * 86400;
const LIVE_WINDOW: i64 = 5 * 60;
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

#[derive(Serialize)]
pub(crate) struct PingAverage {
    ms: f64,
    samples: u32,
    observed_at: i64,
    source: Source,
}

pub(crate) fn live_average(
    db: &Connection, character: i64, account: i64, since: i64, report_at: i64,
) -> Result<Option<PingAverage>> {
    let start = since.max(report_at.saturating_sub(LIVE_WINDOW - 1));
    let average = db.query_row(
        "SELECT avg(ms),count(*),max(at) FROM game_ping_samples
         WHERE character=?1 AND account=?2 AND source='game_host_icmp' AND at BETWEEN ?3 AND ?4",
        params![character, account, start, report_at],
        |row| {
            let mean: Option<f64> = row.get(0)?;
            let Some(ms) = mean else { return Ok(None) };
            Ok(Some(PingAverage {
                ms, samples: row.get(1)?, observed_at: row.get(2)?, source: Source::GameHostIcmp,
            }))
        },
    )?;
    Ok(average)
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
