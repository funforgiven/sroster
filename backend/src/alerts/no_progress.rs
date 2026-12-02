use crate::{db::Result, telemetry::Previous};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

pub(crate) struct Observation<'a> {
    pub character: i64,
    pub installation: i64,
    pub account: Option<i64>,
    pub at: i64,
    pub received: i64,
    pub session: Option<&'a str>,
    pub previous: Option<&'a Previous>,
    pub measurements: &'a Value,
}

struct Counters {
    level: i64,
    xp: f64,
    sp: f64,
    gold: i64,
    kills: i64,
}

impl Counters {
    fn observed(values: &Value) -> Option<Self> {
        if values["botting"].as_bool() != Some(true)
            || values["tracing"].as_bool() != Some(false)
            || values["dead"].as_bool() != Some(false)
        {
            return None;
        }
        Some(Self {
            level: values["level"].as_i64()?,
            xp: values["xp"].as_f64().filter(|n| *n >= 0.0)?,
            sp: values["sp"].as_f64().filter(|n| *n >= 0.0)?,
            gold: values["gold"].as_i64().filter(|n| *n >= 0)?,
            kills: values["kill_count"].as_i64().filter(|n| *n >= 0)?,
        })
    }

    fn still_stalled(&self, old: &Previous) -> bool {
        old.level == Some(self.level)
            && old.xp == Some(self.xp)
            && old.sp.is_some_and(|value| value >= self.sp)
            && old.gold.is_some_and(|value| value >= self.gold)
            && old.kills == Some(self.kills)
    }
}

pub(crate) fn report(db: &Connection, sample: Observation<'_>) -> Result<()> {
    let Some((counters, session)) = Counters::observed(sample.measurements).zip(
        sample.session.filter(|s| {
            s.len() == 32 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        }),
    ) else {
        return clear(db, sample.character);
    };
    if db.prepare("SELECT 1 FROM social_frames WHERE character=?1 AND game_disconnected_at IS NOT NULL")?
        .exists([sample.character])? {
        return clear(db, sample.character);
    }
    let continuous = sample.previous.is_some_and(|old| {
        old.account == sample.account
            && old.installation == Some(sample.installation)
            && (1..=90).contains(&(sample.at - old.at))
            && (0..=90).contains(&(sample.received - old.received))
            && old.botting == Some(true)
            && old.tracing == Some(false)
            && old.dead == Some(false)
            && counters.still_stalled(old)
    });
    let episode = if continuous {
        db.query_row(
            "SELECT started,received FROM alert_no_progress_episodes WHERE character=?1 AND session=?2",
            params![sample.character, session],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
        )
        .optional()?
    } else {
        None
    };
    let Some((started, first_received)) = episode else {
        clear(db, sample.character)?;
        db.execute(
            "INSERT INTO alert_no_progress_episodes(character,session,started,received) VALUES(?1,?2,?3,?4)",
            params![sample.character, session, sample.at, sample.received],
        )?;
        return Ok(());
    };
    let minutes = (sample.at - started).min(sample.received - first_received) / 60;
    if minutes >= super::PROGRESS_MINUTES[0] {
        notify(db, &sample, minutes)?;
    }
    Ok(())
}

pub(crate) fn can_end_live(
    db: &Connection,
    character: i64,
    session: &str,
    values: &Map<String, Value>,
) -> Result<bool> {
    let stopped = values.get("botting").and_then(Value::as_bool) == Some(false)
        || values.get("tracing").and_then(Value::as_bool) == Some(true)
        || values.get("dead").and_then(Value::as_bool) == Some(true);
    let level = values.get("level").and_then(Value::as_i64);
    let xp = values.get("xp").and_then(Value::as_f64);
    let sp = values.get("sp").and_then(Value::as_f64);
    let gold = values.get("gold").and_then(Value::as_i64);
    let kills = values.get("kill_count").and_then(Value::as_i64);
    if !stopped && level.is_none() && xp.is_none() && sp.is_none() && gold.is_none() && kills.is_none() {
        return Ok(false);
    }
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM alert_no_progress_episodes e
         JOIN sroster_character c ON c.id=e.character
         WHERE e.character=?1 AND e.session=?2 AND (
            ?3 OR ?4 != c.latest->>'level' OR ?5 != c.latest->>'xp'
               OR ?6 > c.latest->>'sp' OR ?7 > c.latest->>'gold' OR ?8 != c.latest->>'kill_count'))",
        params![character, session, stopped, level, xp, sp, gold, kills],
        |r| r.get(0),
    )?)
}

pub(crate) fn clear(db: &Connection, character: i64) -> Result<()> {
    db.execute("DELETE FROM alert_no_progress_episodes WHERE character=?1", [character])?;
    Ok(())
}

fn notify(db: &Connection, sample: &Observation<'_>, minutes: i64) -> Result<()> {
    let due = db
        .prepare(
            "WITH eligible AS (
                SELECT owner_id AS recipient FROM sroster_character WHERE id=?1
                UNION SELECT g.grantee_id FROM active_character_grants g
                JOIN alert_preferences p ON p.player=g.grantee_id AND p.shared=1 WHERE g.character_id=?1
             )
             SELECT p.no_progress_minutes,p.player FROM eligible r JOIN alert_preferences p ON p.player=r.recipient
             WHERE p.no_progress_minutes<=?2
               AND EXISTS(SELECT 1 FROM json_each(p.kinds) WHERE value='no_progress')
               AND NOT EXISTS(SELECT 1 FROM alert_no_progress_notices n WHERE n.character=?1 AND n.recipient=p.player)",
        )?
        .query_map(params![sample.character, minutes], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut thresholds = BTreeMap::<i64, Vec<i64>>::new();
    for (threshold, recipient) in due {
        thresholds.entry(threshold).or_default().push(recipient);
    }
    for (threshold, recipients) in thresholds {
        let event: i64 = db.query_row(
            "INSERT INTO character_events(character,account,event_key,at,kind,amount)
             VALUES(?1,?2,?3,?4,'no_progress',?5) RETURNING id",
            params![
                sample.character, sample.account, format!("no-progress:{}:{threshold}", sample.at),
                sample.at, threshold,
            ],
            |r| r.get(0),
        )?;
        for recipient in recipients {
            db.execute(
                "INSERT INTO alert_no_progress_notices(character,recipient,event) VALUES(?1,?2,?3)",
                params![sample.character, recipient, event],
            )?;
        }
        super::event(db, event, "no_progress")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
