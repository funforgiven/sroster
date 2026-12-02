use super::{missing_device, unavailable};
use super::super::{DEFAULTS, EVENT_RECIPIENTS, EVENT_RULE_MATCH, delivery::{self, Content, Source}};
use crate::{db::{ApiError, Result}, locale::Locale};
use axum::http::StatusCode;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde_json::json;

const WINDOW: i64 = 15 * 60;
const RETENTION: i64 = 7 * 86400;

pub(crate) fn enqueue_event(db: &Connection, event: i64, kind: &str, watch_label: Option<&str>) -> Result<()> {
    db.execute(&format!("{EVENT_RECIPIENTS}
        INSERT INTO push_alert_deliveries(device,event,kind,occurred_at,created,due)
        SELECT d.id,s.id,?2,s.at,unixepoch(),unixepoch() FROM recipients r CROSS JOIN source s
        JOIN push_devices d ON d.player=r.recipient AND (d.expires IS NULL OR d.expires>unixepoch())
        LEFT JOIN alert_preferences p ON p.player=r.recipient
        WHERE s.at>unixepoch()-900 AND {EVENT_RULE_MATCH}
          AND (?2!='repeated_deaths' OR NOT EXISTS(
            SELECT 1 FROM push_alert_deliveries h JOIN character_events e ON e.id=h.event
            WHERE h.device=d.id AND h.kind=?2 AND h.state IN ('queued','sending','sent','unconfirmed')
              AND e.character=s.character AND e.account IS s.account AND abs(e.at-s.at)<1800))
        ON CONFLICT(device,event,kind) DO NOTHING"),params![event,kind,json!(DEFAULTS).to_string(),watch_label])?;
    Ok(())
}

pub(super) fn enqueue_test(db: &mut Connection, player: i64, device: &str, key: &str) -> Result<()> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = tx.query_row(
        "SELECT vapid_public=?3 AND (expires IS NULL OR expires>unixepoch())
         FROM push_devices WHERE player=?1 AND id=?2",
        params![player,device,key], |row|row.get::<_,bool>(0),
    ).optional()?.ok_or_else(missing_device)?;
    if !current {
        return Err(ApiError(StatusCode::CONFLICT, "Enroll this device again to send a push test."));
    }
    if tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM push_alert_deliveries
            WHERE device=?1 AND kind='test' AND created>unixepoch()-30)",
        [device], |r|r.get::<_,bool>(0),
    )? {
        return Err(ApiError(StatusCode::TOO_MANY_REQUESTS, "Wait 30 seconds between tests for a device."));
    }
    tx.execute(
        "INSERT INTO push_alert_deliveries(device,kind,occurred_at,created,due)
         VALUES(?1,'test',unixepoch(),unixepoch(),unixepoch())",
        [device],
    )?;
    tx.commit()?;
    Ok(())
}

pub(crate) fn prune(db: &Connection, now: i64) -> Result<()> {
    db.execute("DELETE FROM push_devices WHERE expires<=?1",[now])?;
    db.execute("DELETE FROM push_alert_deliveries WHERE created<=?1",[now-RETENTION])?;
    db.execute("UPDATE push_alert_deliveries SET state='expired' WHERE state='queued' AND created<=?1",[now-WINDOW])?;
    db.execute("UPDATE push_alert_deliveries SET state='unconfirmed' WHERE state='sending' AND attempted_at<=?1",[now-30])?;
    Ok(())
}

struct Candidate {
    id: i64,
    device: String,
    subscription: Option<Vec<u8>>,
    source: Source,
    created: i64,
    attempts: i64,
}

pub(super) struct Job {
    pub id: i64,
    pub device: String,
    pub player: i64,
    pub subscription: Vec<u8>,
    pub content: Content,
    pub locale: Locale,
    created: i64,
    attempts: i64,
}

pub(super) fn claim(db: &mut Connection, now: i64, public: &str) -> Result<Option<Job>> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    for _ in 0..32 {
        let candidate = tx.query_row(
            "SELECT q.id,q.device,p.player,
                CASE WHEN p.vapid_public=?2 AND (p.expires IS NULL OR p.expires>?1) THEN p.subscription END,
                q.event,q.note,q.reminder,q.kind,q.occurred_at,q.created,q.attempts
             FROM push_alert_deliveries q JOIN push_devices p ON p.id=q.device
             WHERE q.state='queued' AND q.due<=?1 AND (p.paused_until<=?1 OR p.vapid_public!=?2)
             ORDER BY q.due,q.id LIMIT 1",
            params![now,public], |r|Ok(Candidate {
                id:r.get(0)?, device:r.get(1)?, subscription:r.get(3)?,
                source:Source { player:r.get(2)?,event:r.get(4)?,note:r.get(5)?,reminder:r.get(6)?,
                    kind:r.get(7)?,occurred_at:r.get(8)? },
                created:r.get(9)?,attempts:r.get(10)?,
            }),
        ).optional()?;
        let Some(job) = candidate else { break };
        let state = if job.created<=now-WINDOW {
            "expired"
        } else if let Some(subscription) = job.subscription
            && let Some(content) = delivery::content(&tx,&job.source)?
        {
            if !delivery::audible(&tx, &job.source, job.created, now)? {
                "muted"
            } else {
                let locale = Locale::for_player(&tx, job.source.player)?;
                tx.execute(
                    "UPDATE push_alert_deliveries SET state='sending',attempts=attempts+1,attempted_at=?2 WHERE id=?1",
                    params![job.id,now],
                )?;
                tx.commit()?;
                return Ok(Some(Job { id:job.id,device:job.device,player:job.source.player,
                    subscription,content,locale,created:job.created,attempts:job.attempts+1 }));
            }
        } else {
            "cancelled"
        };
        tx.execute("UPDATE push_alert_deliveries SET state=?2 WHERE id=?1",params![job.id,state])?;
    }
    tx.commit()?;
    Ok(None)
}

pub(super) enum Outcome {
    Sent,
    ExpiredDevice,
    Throttled(i64),
    Failed,
    Unconfirmed,
}

pub(super) fn finish(db: &mut Connection, job: &Job, outcome: Outcome, now: i64) -> Result<()> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let still_current = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM push_devices WHERE id=?1 AND subscription=?2)",
        params![job.device,job.subscription], |r|r.get::<_,bool>(0),
    )?;
    if still_current && matches!(&outcome, Outcome::ExpiredDevice) {
        tx.execute("DELETE FROM push_devices WHERE id=?1", [&job.device])?;
        tx.commit()?;
        return Ok(());
    }
    let (state, delay) = match outcome {
        Outcome::Sent => ("sent",0),
        Outcome::ExpiredDevice => ("cancelled",0),
        Outcome::Failed => ("failed",0),
        Outcome::Unconfirmed => ("unconfirmed",0),
        Outcome::Throttled(_) if !still_current => ("cancelled",0),
        Outcome::Throttled(delay) if job.attempts>=3 => ("failed",delay),
        Outcome::Throttled(delay) if now+delay>=job.created+WINDOW => ("expired",delay),
        Outcome::Throttled(delay) => ("queued",delay),
    };
    tx.execute(
        "UPDATE push_alert_deliveries SET state=?2,due=?3 WHERE id=?1 AND state='sending'",
        params![job.id,state,now+delay],
    )?;
    if delay>0 {
        tx.execute("UPDATE push_devices SET paused_until=max(paused_until,?2) WHERE id=?1",params![job.device,now+delay])?;
    }
    tx.commit()?;
    Ok(())
}
