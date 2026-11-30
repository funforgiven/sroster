use super::super::{DEFAULTS, EVENT_RECIPIENTS, preferences, quiet};
use crate::{db::Result, roster::VISIBLE};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde_json::json;

const WINDOW: i64 = 15 * 60;
const RECEIPTS: i64 = 7 * 86400;
const MAX_ATTEMPTS: i64 = 3;

pub(crate) fn enqueue_event(db: &Connection, event: i64, kind: &str) -> Result<()> {
    db.execute(&format!("{EVENT_RECIPIENTS}
        INSERT INTO discord_alert_deliveries(recipient,revision,event,kind,occurred_at,created,due)
        SELECT r.recipient,d.revision,s.id,?2,s.at,unixepoch(),unixepoch() FROM recipients r CROSS JOIN source s
        JOIN discord_alert_settings d ON d.player=r.recipient AND d.enabled=1
        LEFT JOIN alert_preferences p ON p.player=r.recipient
        WHERE s.at>unixepoch()-900 AND EXISTS(SELECT 1 FROM json_each(coalesce(p.kinds,?3)) WHERE value=?2)
            AND (?2!='repeated_deaths' OR NOT EXISTS(
                SELECT 1 FROM discord_alert_deliveries h JOIN character_events e ON e.id=h.event
                WHERE h.recipient=r.recipient AND h.revision=d.revision AND h.kind=?2
                    AND h.state IN ('queued','sending','sent','unconfirmed') AND e.character=s.character
                    AND e.account IS s.account AND abs(e.at-s.at)<1800))
        ON CONFLICT(recipient,revision,event,kind) DO NOTHING"), params![event,kind,json!(DEFAULTS).to_string()])?;
    Ok(())
}

pub(super) fn cancel_queued(db: &Connection, player: i64) -> Result<()> {
    db.execute("UPDATE discord_alert_deliveries SET state='cancelled' WHERE recipient=?1 AND state='queued'", [player])?;
    Ok(())
}

pub(crate) fn prune(db: &Connection, now: i64) -> Result<()> {
    db.execute("DELETE FROM discord_alert_deliveries WHERE created<=?1", [now-RECEIPTS])?;
    db.execute("UPDATE discord_alert_deliveries SET state='expired' WHERE state='queued' AND created<=?1", [now-WINDOW])?;
    db.execute("UPDATE discord_alert_deliveries SET state='unconfirmed' WHERE state='sending' AND attempted_at<=?1", [now-30])?;
    Ok(())
}

struct Candidate {
    id: i64,
    player: i64,
    revision: i64,
    webhook: Option<Vec<u8>>,
    event: Option<i64>,
    note: Option<String>,
    reminder: Option<String>,
    kind: String,
    occurred_at: i64,
    created: i64,
    attempts: i64,
}

pub(super) enum Content {
    Test,
    Reminder,
    Event {
        character: i64,
        name: String,
        server: String,
        kind: String,
        level: Option<i64>,
    },
}

pub(super) struct Delivery {
    pub(super) id: i64,
    pub(super) player: i64,
    pub(super) revision: i64,
    pub(super) webhook: Vec<u8>,
    pub(super) content: Content,
    created: i64,
    attempts: i64,
}

fn content(db: &Connection, job: &Candidate) -> Result<Option<Content>> {
    match job.kind.as_str() {
        "test" => Ok(Some(Content::Test)),
        "reminder" => {
            let sql = format!("SELECT EXISTS(SELECT 1 FROM notes n JOIN note_reminders r ON r.note=n.id
                LEFT JOIN sroster_character c ON c.id=r.character
                WHERE n.owner=?1 AND n.id=?2 AND r.id=?3 AND r.fired=?4 AND
                (r.character IS NULL OR ({VISIBLE} AND EXISTS(
                    SELECT 1 FROM note_characters nc WHERE nc.note=n.id AND nc.character=r.character))))");
            let current: bool = db.query_row(
                &sql, params![job.player,job.note,job.reminder,job.occurred_at], |r|r.get(0),
            )?;
            Ok(current.then_some(Content::Reminder))
        }
        kind => {
            let rules = preferences(db, job.player)?;
            if !rules.kinds.iter().any(|selected| selected == kind) {
                return Ok(None);
            }
            let sql = format!("SELECT c.id,c.name,c.server,e.amount FROM character_events e
                JOIN sroster_character c ON c.id=e.character
                WHERE e.id=?2 AND (c.owner_id=?1 OR (?3 AND e.account IS c.account_id AND {VISIBLE}))");
            Ok(db.query_row(
                &sql, params![job.player,job.event,rules.shared],
                |r| Ok(Content::Event {
                    character:r.get(0)?, name:r.get(1)?, server:r.get(2)?, kind:kind.to_owned(),
                    level: if kind == "level_up" { r.get(3)? } else { None },
                }),
            ).optional()?)
        }
    }
}

pub(super) fn claim(db: &mut Connection, now: i64) -> Result<Option<Delivery>> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    for _ in 0..32 {
        let row = tx.query_row(
            "SELECT q.id,q.recipient,q.revision,CASE WHEN d.enabled=1 AND q.revision=d.revision THEN d.webhook END,
                    q.event,q.note,q.reminder,q.kind,q.occurred_at,q.created,q.attempts
             FROM discord_alert_deliveries q JOIN discord_alert_settings d ON d.player=q.recipient
             WHERE q.state='queued' AND q.due<=?1 AND (d.paused_until<=?1 OR q.revision!=d.revision OR d.enabled=0)
             ORDER BY q.due,q.id LIMIT 1",
            [now], |r| Ok(Candidate {
                id:r.get(0)?, player:r.get(1)?, revision:r.get(2)?, webhook:r.get(3)?, event:r.get(4)?,
                note:r.get(5)?, reminder:r.get(6)?, kind:r.get(7)?, occurred_at:r.get(8)?, created:r.get(9)?, attempts:r.get(10)?,
            }),
        ).optional()?;
        let Some(job) = row else { break };
        let state = if job.created<=now-WINDOW {
            "expired"
        } else if let Some(webhook) = job.webhook.as_ref()
            && let Some(content) = content(&tx, &job)?
        {
            if job.kind!="test"
                && (!quiet::permits(&tx,job.player,&job.kind,job.occurred_at)?
                    || !quiet::permits(&tx,job.player,&job.kind,now)?)
            {
                "muted"
            } else {
                tx.execute(
                    "UPDATE discord_alert_deliveries SET state='sending',attempts=attempts+1,attempted_at=?2 WHERE id=?1",
                    params![job.id,now],
                )?;
                tx.commit()?;
                return Ok(Some(Delivery {
                    id:job.id,player:job.player,revision:job.revision,webhook:webhook.clone(),
                    content,created:job.created,attempts:job.attempts+1,
                }));
            }
        } else {
            "cancelled"
        };
        tx.execute("UPDATE discord_alert_deliveries SET state=?2 WHERE id=?1", params![job.id,state])?;
    }
    tx.commit()?;
    Ok(None)
}

pub(super) enum Outcome {
    Sent { pause: i64 },
    Throttled { seconds: i64, global: bool },
    Rejected,
    Failed,
    Unconfirmed,
}

pub(super) fn finish(
    db: &mut Connection, delivery: &Delivery, outcome: Outcome, now: i64,
) -> Result<()> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if matches!(&outcome, Outcome::Rejected)
        && tx.execute(
            "UPDATE discord_alert_settings SET enabled=0 WHERE player=?1 AND revision=?2 AND enabled=1",
            params![delivery.player,delivery.revision],
        )?>0
    {
        cancel_queued(&tx,delivery.player)?;
    }
    let (state, pause) = match outcome {
        Outcome::Sent { pause } => ("sent", pause),
        Outcome::Rejected | Outcome::Failed => ("failed", 0),
        Outcome::Unconfirmed => ("unconfirmed", 0),
        Outcome::Throttled { seconds, .. } if delivery.attempts >= MAX_ATTEMPTS => ("failed", seconds),
        Outcome::Throttled { seconds, .. } if now+seconds >= delivery.created+WINDOW => ("expired", seconds),
        Outcome::Throttled { seconds, .. } => {
            let current: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM discord_alert_settings WHERE player=?1 AND revision=?2 AND enabled=1)",
                params![delivery.player,delivery.revision], |r|r.get(0),
            )?;
            (if current { "queued" } else { "cancelled" }, seconds)
        }
    };
    tx.execute(
        "UPDATE discord_alert_deliveries SET state=?2,due=?3 WHERE id=?1 AND state='sending'",
        params![delivery.id,state,now+pause],
    )?;
    if pause>0 {
        tx.execute(
            "UPDATE discord_alert_settings SET paused_until=max(paused_until,?3) WHERE player=?1 AND revision=?2",
            params![delivery.player,delivery.revision,now+pause],
        )?;
    }
    tx.commit()?;
    Ok(())
}
