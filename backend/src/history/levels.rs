use super::{Journal, RecordedEvent};
use crate::{db::Result, roster::ONLINE_SECONDS, telemetry::Previous};
use rusqlite::{OptionalExtension, params};
use serde_json::Value;
use uuid::Uuid;

const CHARACTER: (&str, &str) = ("level_up", "level_down");
const JOB: (&str, &str) = ("job_level_up", "job_level_down");

fn transition(
    journal: &Journal<'_>,
    (up, down): (&str, &str),
    from: i64,
    to: i64,
    source_id: Option<Uuid>,
) -> Result<Option<RecordedEvent>> {
    if from == to {
        return Ok(None);
    }
    let kind = if to > from { up } else { down };
    let key = source_id.map_or_else(|| format!("report:{}:{kind}", journal.at), |id| id.to_string());
    // Duration needs consecutive, observed entries into adjacent levels in this progression.
    let started: Option<i64> = if to == from + 1 {
        journal.db.query_row(
            "SELECT at FROM (
                SELECT kind,at,amount,previous FROM character_events WHERE character=?1 AND account IS ?2 AND at<=?6
                AND (kind IN (?3,?4,'first_report','reconnected') OR (?3='job_level_up' AND kind='job_reset'))
                ORDER BY at DESC,id DESC LIMIT 1
            ) last WHERE kind=?3 AND amount=?5 AND previous=amount-1 AND NOT EXISTS (
                SELECT 1 FROM character_events b WHERE b.character=?1 AND b.account IS ?2 AND b.at=last.at
                AND (b.kind IN ('reconnected','first_report') OR (?3='job_level_up' AND b.kind='job_reset')))",
            params![journal.target, journal.account, up, down, from, journal.at], |row| row.get(0),
        ).optional()?
    } else {
        None
    };
    let recorded = journal.add(&key, kind, Some(to), Some(from))?;
    if let Some((event, start)) = recorded.as_ref().zip(started.filter(|at| *at < journal.at)) {
        journal.db.execute("INSERT INTO character_level_times(event,elapsed) VALUES(?1,?2)",
            params![event.id, journal.at - start])?;
    }
    Ok(recorded)
}

fn pending_level(journal: &Journal<'_>) -> Result<Option<(i64, i64)>> {
    Ok(journal.db.query_row(
        "SELECT e.at,e.amount FROM pending_character_levels t JOIN character_events e ON e.id=t.event
         WHERE t.character=?1 AND e.account IS ?2",
        params![journal.target, journal.account], |row| Ok((row.get(0)?, row.get(1)?)),
    ).optional()?)
}

pub(super) fn report(journal: &Journal<'_>, old: Option<&Previous>, values: &Value) -> Result<()> {
    let previous = old.filter(|prior| prior.account == journal.account);
    let pending = pending_level(journal)?;
    // The publisher can send a heartbeat captured before a callback that already reached us.
    // Keep using the newer callback until a later heartbeat settles the character timeline.
    if pending.is_none_or(|(at, _)| journal.at > at) {
        let level = pending.map(|(_, level)| level).or_else(|| previous.and_then(|prior| prior.level));
        if pending.is_some() || old.is_some_and(|prior| prior.account != journal.account) {
            journal.db.execute("DELETE FROM pending_character_levels WHERE character=?1", [journal.target])?;
        }
        if let Some((from, to)) = level.zip(values["level"].as_i64()) {
            transition(journal, CHARACTER, from, to, None)?;
        }
    }

    // Job progression comes from full reports and keeps its own timeline and resets.
    let job_changed = previous.is_some_and(|prior| prior.job_type.as_deref() != values["job_type"].as_str());
    let job_level = values["job_level"].as_i64();
    let lost_job = previous.is_some_and(|prior| prior.job_level.is_some()) && job_level.is_none();
    if job_changed || lost_job {
        journal.add(&format!("report:{}:job_reset", journal.at), "job_reset", None, None)?;
    }
    if let Some((from, to)) = previous.filter(|_| !job_changed).and_then(|prior| prior.job_level).zip(job_level) {
        transition(journal, JOB, from, to, None)?;
    }
    Ok(())
}

pub(super) struct Callback<'a> {
    pub(super) installation: i64,
    pub(super) report_at: i64,
    pub(super) received: i64,
    pub(super) session: &'a str,
    pub(super) id: Uuid,
    pub(super) level: i64,
}

pub(super) fn callback(journal: &Journal<'_>, event: Callback<'_>) -> Result<Option<RecordedEvent>> {
    if !(0..=ONLINE_SECONDS).contains(&(journal.at - event.report_at)) {
        return Ok(None);
    }
    let reported: Option<i64> = journal.db.query_row(
        "SELECT json_extract(c.latest,'$.level') FROM social_frames f JOIN sroster_character c ON c.id=f.character
         WHERE f.character=?1 AND f.installation=?2 AND f.account IS ?3 AND f.session=?4
         AND (?5 - unixepoch(c.received_at)) BETWEEN 0 AND ?6",
        params![journal.target, event.installation, journal.account, event.session, event.received, ONLINE_SECONDS],
        |row| row.get::<_, Option<i64>>(0),
    ).optional()?.flatten();
    let Some(reported) = reported else { return Ok(None); };
    let pending = pending_level(journal)?;
    if pending.is_some_and(|(at, _)| journal.at < at) {
        return Ok(None);
    }
    let from = pending.map_or(reported, |(_, level)| level);
    // phBot supplies only the destination. A missing intermediate level needs a full report.
    if from.checked_add(1) != Some(event.level) {
        return Ok(None);
    }
    let recorded = transition(journal, CHARACTER, from, event.level, Some(event.id))?;
    if let Some(event) = &recorded {
        journal.db.execute(
            "INSERT INTO pending_character_levels(character,event) VALUES(?1,?2)
             ON CONFLICT(character) DO UPDATE SET event=excluded.event",
            params![journal.target, event.id],
        )?;
    }
    Ok(recorded)
}
