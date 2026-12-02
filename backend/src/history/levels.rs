use super::{Journal, RecordedEvent};
use crate::{db::Result, roster::ONLINE_SECONDS, telemetry::Previous};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Map, Value};
use uuid::Uuid;

const CHARACTER: (&str, &str) = ("level_up", "level_down");
const JOB: (&str, &str) = ("job_level_up", "job_level_down");

fn transition(
    journal: &Journal<'_>,
    (up, down): (&str, &str),
    from: i64,
    to: i64,
    event_key: Option<&str>,
) -> Result<Option<RecordedEvent>> {
    if from == to {
        return Ok(None);
    }
    let kind = if to > from { up } else { down };
    let default_key;
    let key = match event_key {
        Some(key) => key,
        None => {
            default_key = format!("report:{}:{kind}", journal.at);
            &default_key
        }
    };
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
    let recorded = journal.add(key, kind, Some(to), Some(from), None)?;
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

    report_job(journal, previous, values)?;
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
    let key = event.id.to_string();
    let recorded = transition(journal, CHARACTER, from, event.level, Some(&key))?;
    if let Some(event) = &recorded {
        journal.db.execute(
            "INSERT INTO pending_character_levels(character,event) VALUES(?1,?2)
             ON CONFLICT(character) DO UPDATE SET event=excluded.event",
            params![journal.target, event.id],
        )?;
    }
    Ok(recorded)
}

#[derive(PartialEq)]
pub(crate) struct JobReading {
    job: Option<String>,
    level: Option<i64>,
}

impl JobReading {
    fn new(job: Option<&str>, level: Option<i64>) -> Self {
        if job.is_some_and(|job| job.eq_ignore_ascii_case("none")) {
            return Self { job: None, level: None };
        }
        Self { job: job.map(str::to_owned), level }
    }

    pub(crate) fn from_live(values: &Map<String, Value>) -> Option<Self> {
        let job = values.get("job_type")?.as_str();
        let level = values.get("job_level")?.as_i64();
        Some(Self::new(job, level.filter(|_| job.is_some())))
    }

    fn record(&self, journal: &Journal<'_>, next: &Self, key: Option<&str>) -> Result<bool> {
        if self.job != next.job || (self.level.is_some() && next.level.is_none()) {
            let report_key = format!("report:{}:job_reset", journal.at);
            return Ok(journal.add(key.unwrap_or(&report_key), "job_reset", None, None, None)?.is_some());
        }
        if let Some((from, to)) = self.level.zip(next.level) {
            return Ok(transition(journal, JOB, from, to, key)?.is_some());
        }
        Ok(false)
    }
}

struct PendingJob {
    installation: i64,
    account: Option<i64>,
    session: String,
    report_at: i64,
    at: i64,
    sequence: i64,
    reading: JobReading,
}

impl PendingJob {
    fn get(db: &Connection, character: i64) -> Result<Option<Self>> {
        Ok(db.query_row("SELECT installation,account,session,report_at,at,sequence,job_type,level
            FROM pending_job_progress WHERE character=?1", [character], |row| Ok(Self {
            installation: row.get(0)?, account: row.get(1)?, session: row.get(2)?, report_at: row.get(3)?,
            at: row.get(4)?, sequence: row.get(5)?, reading: JobReading { job: row.get(6)?, level: row.get(7)? },
        })).optional()?)
    }
}

fn report_job(journal: &Journal<'_>, previous: Option<&Previous>, values: &Value) -> Result<()> {
    let pending = PendingJob::get(journal.db, journal.target)?;
    if pending.as_ref().is_some_and(|pending| pending.account == journal.account && journal.at <= pending.at) {
        return Ok(());
    }
    if pending.is_some() {
        journal.db.execute("DELETE FROM pending_job_progress WHERE character=?1", [journal.target])?;
    }
    let before = pending.filter(|pending| pending.account == journal.account).map(|pending| pending.reading)
        .or_else(|| previous.map(|previous| JobReading::new(previous.job_type.as_deref(), previous.job_level)));
    if let Some(before) = before {
        let next = JobReading::new(values["job_type"].as_str(), values["job_level"].as_i64());
        before.record(journal, &next, None)?;
    }
    Ok(())
}

pub(crate) struct LiveJob<'a> {
    pub character: i64,
    pub installation: i64,
    pub account: Option<i64>,
    pub session: &'a str,
    pub report_at: i64,
    pub observed_at: i64,
    pub sequence: i64,
    pub reading: JobReading,
}

impl LiveJob<'_> {
    pub(crate) fn record(self, db: &Connection) -> Result<bool> {
        let before = if let Some(pending) = PendingJob::get(db, self.character)? {
            if pending.installation != self.installation || pending.account != self.account || pending.session != self.session
                || self.report_at < pending.report_at || self.observed_at < pending.at
                || (self.report_at == pending.report_at && self.sequence <= pending.sequence)
            {
                return Ok(false);
            }
            pending.reading
        } else {
            db.query_row("SELECT latest->>'job_type',latest->>'job_level' FROM sroster_character WHERE id=?1",
                [self.character], |row| Ok(JobReading::new(row.get::<_, Option<String>>(0)?.as_deref(), row.get(1)?)))?
        };
        if before == self.reading {
            return Ok(false);
        }
        let journal = Journal { db, target: self.character, account: self.account, at: self.observed_at };
        let key = format!("live:job:{}:{}", self.report_at, self.sequence);
        let changed = before.record(&journal, &self.reading, Some(&key))?;
        db.execute("INSERT INTO pending_job_progress(character,installation,account,session,report_at,at,sequence,job_type,level)
            VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9) ON CONFLICT(character) DO UPDATE SET
            report_at=excluded.report_at,at=excluded.at,sequence=excluded.sequence,job_type=excluded.job_type,level=excluded.level",
            params![self.character,self.installation,self.account,self.session,self.report_at,self.observed_at,self.sequence,
                self.reading.job,self.reading.level])?;
        Ok(changed)
    }
}
