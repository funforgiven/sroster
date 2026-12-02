use super::super::{
    DEFAULTS, EVENT_RECIPIENTS, EVENT_RULE_MATCH,
    delivery::{self, Content, Source},
};
use crate::{
    db::{ApiError, Result},
    locale::Locale,
};
use axum::http::StatusCode;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde_json::json;

const WINDOW: i64 = 15 * 60;
const RETENTION: i64 = 7 * 86400;

pub(crate) fn enqueue_event(
    db: &Connection,
    event: i64,
    kind: &str,
    watch_label: Option<&str>,
) -> Result<()> {
    db.execute(&format!("{EVENT_RECIPIENTS}
        INSERT INTO telegram_alert_deliveries(recipient,revision,event,kind,occurred_at,created,due)
        SELECT r.recipient,t.revision,s.id,?2,s.at,unixepoch(),unixepoch() FROM recipients r CROSS JOIN source s
        JOIN telegram_alert_settings t ON t.player=r.recipient AND t.destination IS NOT NULL
        LEFT JOIN alert_preferences p ON p.player=r.recipient
        WHERE s.at>unixepoch()-900 AND {EVENT_RULE_MATCH}
          AND EXISTS(SELECT 1 FROM json_each(t.kinds) WHERE value=?2)
          AND (?2!='repeated_deaths' OR NOT EXISTS(
            SELECT 1 FROM telegram_alert_deliveries h JOIN character_events e ON e.id=h.event
            WHERE h.recipient=r.recipient AND h.revision=t.revision AND h.kind=?2
              AND h.state IN ('queued','sending','sent','unconfirmed') AND e.character=s.character
              AND e.account IS s.account AND abs(e.at-s.at)<1800))
        ON CONFLICT(recipient,revision,event,kind) DO NOTHING"), params![event,kind,json!(DEFAULTS).to_string(),watch_label])?;
    Ok(())
}

pub(super) fn enqueue_test(db: &mut Connection, player: i64, bot: i64) -> Result<()> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let revision: i64 = tx
        .query_row(
            "SELECT revision FROM telegram_alert_settings WHERE player=?1 AND bot_id=?2",
            params![player, bot],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(super::changed)?;
    if tx
        .prepare(
            "SELECT 1 FROM telegram_alert_deliveries
        WHERE recipient=?1 AND kind='test' AND created>unixepoch()-30",
        )?
        .exists([player])?
    {
        return Err(ApiError(
            StatusCode::TOO_MANY_REQUESTS,
            "Wait 30 seconds between Telegram tests.",
        ));
    }
    tx.execute(
        "INSERT INTO telegram_alert_deliveries(recipient,revision,kind,occurred_at,created,due)
        VALUES(?1,?2,'test',unixepoch(),unixepoch(),unixepoch())",
        params![player, revision],
    )?;
    tx.commit()?;
    Ok(())
}

pub(super) fn cancel(db: &Connection, player: i64) -> Result<()> {
    db.execute("UPDATE telegram_alert_deliveries SET state='cancelled' WHERE recipient=?1 AND state='queued'", [player])?;
    Ok(())
}

pub(super) fn remove(db: &Connection, player: i64) -> Result<()> {
    db.execute("UPDATE telegram_alert_settings SET revision=revision+1,bot_id=NULL,destination_key=NULL,destination=NULL,kinds='[]'
        WHERE player=?1 AND destination IS NOT NULL", [player])?;
    cancel(db, player)
}

pub(crate) fn prune(db: &Connection, now: i64) -> Result<()> {
    db.execute("DELETE FROM telegram_link_codes WHERE expires<=?1", [now])?;
    db.execute(
        "DELETE FROM telegram_alert_deliveries WHERE created<=?1",
        [now - RETENTION],
    )?;
    db.execute(
        "UPDATE telegram_alert_deliveries SET state='expired' WHERE state='queued' AND created<=?1",
        [now - WINDOW],
    )?;
    db.execute("UPDATE telegram_alert_deliveries SET state='unconfirmed' WHERE state='sending' AND attempted_at<=?1",[now-30])?;
    Ok(())
}

struct Candidate {
    id: i64,
    revision: i64,
    destination: Option<Vec<u8>>,
    source: Source,
    created: i64,
    attempts: i64,
}

pub(super) struct Job {
    pub(super) id: i64,
    pub(super) player: i64,
    revision: i64,
    pub(super) destination: Vec<u8>,
    pub(super) content: Content,
    pub(super) locale: Locale,
    created: i64,
    attempts: i64,
}

pub(super) fn claim(db: &mut Connection, now: i64, bot: i64) -> Result<Option<Job>> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    for _ in 0..32 {
        let candidate = tx.query_row(
            "SELECT q.id,q.revision,CASE WHEN t.bot_id=?2 AND t.revision=q.revision
                  AND (q.kind='test' OR EXISTS(SELECT 1 FROM json_each(t.kinds) WHERE value=q.kind)) THEN t.destination END,
                q.recipient,q.event,q.note,q.reminder,q.kind,q.occurred_at,q.created,q.attempts
             FROM telegram_alert_deliveries q JOIN telegram_alert_settings t ON t.player=q.recipient
             WHERE q.state='queued' AND q.due<=?1 ORDER BY q.due,q.id LIMIT 1",
            params![now,bot], |r| Ok(Candidate { id:r.get(0)?,revision:r.get(1)?,destination:r.get(2)?,
                source:Source {player:r.get(3)?,event:r.get(4)?,note:r.get(5)?,reminder:r.get(6)?,kind:r.get(7)?,occurred_at:r.get(8)?},
                created:r.get(9)?,attempts:r.get(10)? }),
        ).optional()?;
        let Some(row) = candidate else { break };
        let state = if row.created <= now - WINDOW {
            "expired"
        } else if let Some(destination) = row.destination
            && let Some(content) = delivery::content(&tx, &row.source)?
        {
            if delivery::audible(&tx, &row.source, row.created, now)? {
                let locale = Locale::for_player(&tx, row.source.player)?;
                tx.execute("UPDATE telegram_alert_deliveries SET state='sending',attempts=attempts+1,attempted_at=?2 WHERE id=?1",params![row.id,now])?;
                tx.commit()?;
                return Ok(Some(Job {
                    id: row.id,
                    player: row.source.player,
                    revision: row.revision,
                    destination,
                    content,
                    locale,
                    created: row.created,
                    attempts: row.attempts + 1,
                }));
            }
            "muted"
        } else {
            "cancelled"
        };
        tx.execute(
            "UPDATE telegram_alert_deliveries SET state=?2 WHERE id=?1",
            params![row.id, state],
        )?;
    }
    tx.commit()?;
    Ok(None)
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    Sent,
    Throttled(i64),
    Blocked,
    Failed,
    Unconfirmed,
}

pub(super) fn finish(db: &mut Connection, job: &Job, outcome: Outcome, now: i64) -> Result<()> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = tx.prepare("SELECT 1 FROM telegram_alert_settings WHERE player=?1 AND revision=?2 AND destination IS NOT NULL")?
        .exists(params![job.player,job.revision])?;
    if outcome == Outcome::Blocked && current {
        remove(&tx, job.player)?;
    }
    let (state, due) = match outcome {
        Outcome::Sent => ("sent", now),
        Outcome::Blocked | Outcome::Failed => ("failed", now),
        Outcome::Unconfirmed => ("unconfirmed", now),
        Outcome::Throttled(_) if !current => ("cancelled", now),
        Outcome::Throttled(seconds) if now + seconds >= job.created + WINDOW => ("expired", now),
        Outcome::Throttled(_) if job.attempts >= 3 => ("failed", now),
        Outcome::Throttled(seconds) => ("queued", now + seconds),
    };
    tx.execute(
        "UPDATE telegram_alert_deliveries SET state=?2,due=?3 WHERE id=?1 AND state='sending'",
        params![job.id, state, due],
    )?;
    tx.commit()?;
    Ok(())
}
