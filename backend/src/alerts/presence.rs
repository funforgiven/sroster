use crate::{db::Result, roster::ONLINE_SECONDS};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};

/// Record the last accepted report. A reconnect re-arms one offline alert.
pub fn report(db: &Connection, character: i64, now: i64) -> Result<()> {
    db.execute(
        "INSERT INTO alert_presence(character,due) VALUES(?1,?2)
        ON CONFLICT(character) DO UPDATE SET due=excluded.due",
        params![character, now + ONLINE_SECONDS + 1],
    )?;
    Ok(())
}

fn live_prefix(report_at: i64) -> String {
    format!("presence:observed_bot_stop:live:{report_at}:")
}

pub(crate) fn last_live_stop(db: &Connection, character: i64, report_at: i64) -> Result<Option<u64>> {
    let prefix = live_prefix(report_at);
    let newest = db.query_row(
        "SELECT event_key FROM character_events WHERE character=?1 AND event_key>=?2 AND event_key<?3
         ORDER BY event_key DESC LIMIT 1",
        params![character, prefix, format!("{prefix}~")], |row| row.get::<_, String>(0),
    ).optional()?;
    Ok(newest.and_then(|key| key.strip_prefix(&prefix)?.parse().ok()))
}

pub(crate) struct Stop<'a> {
    pub(crate) character: i64,
    pub(crate) installation: i64,
    pub(crate) account: Option<i64>,
    pub(crate) session: Option<&'a str>,
    pub(crate) observed_at: i64,
    pub(crate) prior_received: i64,
    pub(crate) received_at: i64,
}

impl Stop<'_> {
    pub(crate) fn full_report(&self, db: &Connection) -> Result<bool> {
        self.record(db, &format!("presence:observed_bot_stop:{}", self.observed_at))
    }

    pub(crate) fn live_sample(&self, db: &Connection, report_at: i64, sequence: u64) -> Result<bool> {
        self.record(db, &format!("{}{sequence:020}", live_prefix(report_at)))
    }

    fn record(&self, db: &Connection, event_key: &str) -> Result<bool> {
        // An authorized or legacy dispatch can account for a stop in this interval.
        let ours: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM gameplay_commands g
             LEFT JOIN command_accounts a ON a.command=g.id
             LEFT JOIN command_dispatch d ON d.command=g.id
             WHERE g.target=?1 AND g.installation=?2 AND g.action='stop_bot'
               AND (a.command IS NULL OR a.account IS ?5)
               AND (a.game_session IS NULL OR a.game_session=?6)
               AND (d.command IS NULL OR (d.authorized=1 AND d.game_session=?6))
               AND ((g.status='done' AND g.completed BETWEEN ?3 AND ?4)
                    OR (g.status='dispatched' AND g.created<=?4 AND g.expires>=?3)))",
            params![self.character, self.installation, self.prior_received, self.received_at, self.account, self.session],
            |row| row.get(0),
        )?;
        if ours {
            return Ok(false);
        }
        record(db, self.character, self.account, self.observed_at, "observed_bot_stop", event_key)
    }
}

fn record(
    db: &Connection,
    character: i64,
    account: Option<i64>,
    at: i64,
    kind: &str,
    event_key: &str,
) -> Result<bool> {
    let added = db.execute(
        "INSERT INTO character_events(character,account,event_key,at,kind) VALUES(?1,?2,?3,?4,?5)
        ON CONFLICT(character,event_key) DO NOTHING",
        params![character, account, event_key, at, kind],
    )?;
    if added == 1 {
        super::event(db, db.last_insert_rowid(), kind)?;
    }
    Ok(added == 1)
}

/// Settle a due timeout while the previous report still identifies the source.
pub(crate) fn settle_timeouts(db: &Connection, now: i64, target: Option<i64>) -> Result<bool> {
    let due = db.prepare("SELECT c.id,c.account_id,p.due FROM alert_presence p
         JOIN sroster_character c ON c.id=p.character JOIN sroster_installation i ON i.id=c.installation_id
         WHERE p.due<=?1 AND (?2 IS NULL OR p.character=?2) AND i.revoked_at IS NULL")?
        .query_map(params![now, target], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?, r.get::<_, i64>(2)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut changed = false;
    for (character, account, at) in due {
        changed |= record(db, character, account, at, "offline", &format!("presence:offline:{at}"))?;
    }
    Ok(changed)
}

pub fn tick(db: &mut Connection, now: i64) -> Result<bool> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let changed = settle_timeouts(&tx, now, None)?;
    tx.execute("DELETE FROM alert_presence WHERE due<=?1", [now])?;
    tx.commit()?;
    Ok(changed)
}
