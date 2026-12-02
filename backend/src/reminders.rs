use crate::{
    auth,
    db::{ApiError, App, Result},
    live::Change,
    roster::{GAME_DISCONNECTED_AT, INSTALLATION_ACTIVE, ONLINE_SECONDS, VISIBLE},
};
use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use uuid::Uuid;

#[derive(Deserialize)]
pub struct Definition {
    id: Uuid,
    kind: String,
    character: Option<i64>,
    threshold: Option<i64>,
}

pub fn projection() -> String {
    format!("(SELECT json_group_array(json_object('id',r.id,'kind',r.kind,'character',r.character,
        'threshold',r.threshold,'fired',r.fired,'cause',r.cause)) FROM note_reminders r
        WHERE r.note=n.id AND (r.character IS NULL OR EXISTS(SELECT 1 FROM sroster_character c WHERE c.id=r.character AND {VISIBLE})))")
}

pub fn sync(
    db: &Connection,
    note: &str,
    characters: &BTreeSet<i64>,
    definitions: Option<&[Definition]>,
) -> Result<()> {
    db.execute(
        "DELETE FROM note_reminders WHERE note=?1 AND character IS NOT NULL AND character NOT IN
        (SELECT character FROM note_characters WHERE note=?1)",
        [note],
    )?;
    let Some(definitions) = definitions else {
        return Ok(());
    };
    let mut keep = BTreeSet::new();
    if definitions.len() > 50 {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Too many reminders."));
    }
    for def in definitions {
        let allowed = match def.kind.as_str() {
            "time" => def
                .threshold
                .is_some_and(|t| (1..=253402300799).contains(&t)),
            "level" => matches!(def.threshold, Some(1..=255)) && def.character.is_some(),
            "gold" => matches!(def.threshold, Some(0..)) && def.character.is_some(),
            "death" | "offline" | "bot_stop" => def.threshold.is_none() && def.character.is_some(),
            _ => false,
        };
        if !allowed
            || def.character.is_some_and(|id| !characters.contains(&id))
            || !keep.insert(def.id.to_string())
        {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "Invalid reminder or linked character.",
            ));
        }
        // Estimate the publisher's clock so a buffered event from before this reminder cannot deliver it.
        let online_at: Option<i64> = db
            .query_row(
                &format!("SELECT c.reported_at+max(0,unixepoch()-unixepoch(c.received_at))
                 FROM sroster_character c WHERE c.id=?1 AND {INSTALLATION_ACTIVE}
                   AND unixepoch(c.received_at)>=unixepoch()-?2
                   AND (NOT ?3 OR {GAME_DISCONNECTED_AT} IS NULL)"),
                params![def.character, ONLINE_SECONDS, def.kind == "offline"],
                |r| r.get(0),
            )
            .optional()?;
        let armed_after = online_at.filter(|_| def.kind != "time");
        // Edits with an unchanged definition preserve a prior one-shot delivery.
        db.execute("INSERT INTO note_reminders(note,id,kind,character,threshold,armed,armed_after)
            VALUES (?1,?2,?3,?4,?5,?6,?7)
            ON CONFLICT(note,id) DO UPDATE SET kind=excluded.kind,character=excluded.character,
            threshold=excluded.threshold,armed=excluded.armed,armed_after=excluded.armed_after,
            fired=NULL,read_at=NULL,cause=NULL
            WHERE note_reminders.kind!=excluded.kind OR note_reminders.character IS NOT excluded.character
            OR note_reminders.threshold IS NOT excluded.threshold",
            params![note,def.id.to_string(),def.kind,def.character,def.threshold,online_at.is_some(),armed_after])?;
    }
    let mut query = db.prepare("SELECT id FROM note_reminders WHERE note=?1")?;
    let stored = query
        .query_map([note], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for id in stored {
        if !keep.contains(&id) {
            db.execute(
                "DELETE FROM note_reminders WHERE note=?1 AND id=?2",
                params![note, id],
            )?;
        }
    }
    Ok(())
}

// At delivery time the note author must still be able to read the linked character.
fn deliver(
    db: &Connection,
    condition: &str,
    cause: &str,
    parameters: impl rusqlite::Params,
) -> Result<usize> {
    let visible = VISIBLE.replace("?1", "n.owner");
    let sql=format!("UPDATE note_reminders AS r SET fired=?1,cause={cause} WHERE r.fired IS NULL AND ({condition})
        AND (r.character IS NULL OR EXISTS(SELECT 1 FROM notes n JOIN sroster_character c ON c.id=r.character
          JOIN note_characters nc ON nc.note=n.id AND nc.character=c.id WHERE n.id=r.note AND {visible}))");
    Ok(db.execute(&sql, parameters)?)
}

pub(crate) struct LiveReading {
    at: i64,
    level: Option<i64>,
    gold: Option<i64>,
    reports_stopped: bool,
}

impl LiveReading {
    const MATCH: &str = "r.character=?2 AND r.armed_after<?3
        AND ((r.kind='level' AND ?4>=r.threshold) OR (r.kind='gold' AND ?5>r.threshold)
             OR (r.kind='bot_stop' AND ?6))";

    pub(crate) fn from_sample(at: i64, values: &Map<String, Value>) -> Option<Self> {
        let level = values.get("level").and_then(Value::as_i64);
        let gold = values.get("gold").and_then(Value::as_i64);
        let reports_stopped = values.get("botting").and_then(Value::as_bool) == Some(false);
        (level.is_some() || gold.is_some() || reports_stopped).then_some(Self { at, level, gold, reports_stopped })
    }

    pub(crate) fn has_pending(&self, db: &Connection, target: i64) -> Result<bool> {
        let visible = VISIBLE.replace("?1", "n.owner");
        Ok(db.prepare(&format!("SELECT ?1 FROM note_reminders r JOIN notes n ON n.id=r.note
            JOIN sroster_character c ON c.id=r.character
            JOIN note_characters nc ON nc.note=n.id AND nc.character=c.id
            WHERE r.fired IS NULL AND {} AND {visible}", Self::MATCH))?
            .exists(params![1, target, self.at, self.level, self.gold, self.reports_stopped])?)
    }

    pub(crate) fn deliver(&self, db: &Connection, target: i64, now: i64, was_botting: Option<bool>) -> Result<bool> {
        let stopped = self.reports_stopped && was_botting == Some(true);
        if !stopped && self.level.is_none() && self.gold.is_none() {
            return Ok(false);
        }
        Ok(deliver(db, Self::MATCH, "NULL", params![now, target, self.at, self.level, self.gold, stopped])? > 0)
    }
}

pub fn report(
    db: &Connection,
    target: i64,
    now: i64,
    values: &Value,
    was_alive: bool,
    was_botting: bool,
) -> Result<()> {
    db.execute(
        &format!("UPDATE note_reminders AS r SET armed=1,armed_after=c.reported_at
         FROM sroster_character c WHERE c.id=?1 AND r.character=c.id AND r.kind!='time'
           AND (r.armed=0 OR r.armed_after IS NULL) AND r.fired IS NULL
           AND (r.kind!='offline' OR {GAME_DISCONNECTED_AT} IS NULL)"),
        [target],
    )?;
    let died = was_alive && values["dead"].as_bool() == Some(true);
    let stopped = was_botting && values["botting"].as_bool() == Some(false);
    deliver(
        db,
        "r.character=?2 AND ((r.kind='level' AND ?3>=r.threshold) OR (r.kind='gold' AND ?4>r.threshold)
         OR (r.kind='death' AND ?5) OR (r.kind='bot_stop' AND ?6 AND r.armed_after<=(
            SELECT reported_at FROM sroster_character WHERE id=?2)))",
        "NULL",
        params![now, target, values["level"].as_i64(), values["gold"].as_i64(), died, stopped],
    )?;
    Ok(())
}
pub fn bot_stopped(db: &Connection, target: i64, now: i64) -> Result<bool> {
    Ok(deliver(
        db,
        "r.character=?2 AND r.kind='bot_stop'",
        "NULL",
        params![now, target],
    )? > 0)
}
pub fn native_event(db: &Connection, target: i64, kind: &str, event_at: i64, now: i64) -> Result<bool> {
    let (reminder, cause) = match kind {
        "game_disconnect" => ("offline", "'game_disconnect'"),
        "death" => ("death", "NULL"),
        _ => return Ok(false),
    };
    Ok(deliver(
        db,
        "r.character=?2 AND r.kind=?4 AND r.armed=1 AND r.armed_after<=?3",
        cause,
        params![now, target, event_at, reminder],
    )? > 0)
}
pub(crate) fn settle_due(db: &Connection, now: i64, target: Option<i64>) -> Result<usize> {
    deliver(
        db,
        &format!("(?3 IS NULL AND r.kind='time' AND r.threshold<=?1)
         OR (r.kind='offline' AND r.armed=1 AND (?3 IS NULL OR r.character=?3) AND EXISTS
          (SELECT 1 FROM sroster_character c WHERE c.id=r.character AND {INSTALLATION_ACTIVE}
            AND {GAME_DISCONNECTED_AT} IS NULL AND unixepoch(c.received_at)<?1-?2))"),
        "CASE WHEN r.kind='offline' THEN 'report_timeout' END",
        params![now, ONLINE_SECONDS, target],
    )
}

pub fn tick(db: &Connection, now: i64) -> Result<usize> {
    settle_due(db, now, None)
}
pub async fn notifications(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    app.db(move |db| {
        let tx = db.transaction()?;
        inbox_snapshot(&tx, viewer).map(Json)
    }).await
}

pub(crate) fn inbox_snapshot(db: &Connection, viewer: i64) -> Result<Value> {
    let predicate = format!("r.fired IS NOT NULL AND n.owner=?1 AND (c.id IS NULL OR {VISIBLE})");
    let from = "FROM note_reminders r JOIN notes n ON n.id=r.note LEFT JOIN sroster_character c ON c.id=r.character";
    let unread: i64 = db.query_row(
        &format!("SELECT count(*) {from} WHERE {predicate} AND r.read_at IS NULL"),
        [viewer], |row| row.get(0),
    )?;
    let mut stmt = db.prepare(&format!("SELECT n.id,n.title,r.id,r.kind,r.threshold,r.fired,r.read_at,c.name,c.server,r.cause
        {from} WHERE {predicate} ORDER BY r.fired DESC,r.id LIMIT 100"))?;
    let rows = stmt.query_map([viewer], |r| {
        Ok(json!({"note":r.get::<_,String>(0)?,"title":r.get::<_,String>(1)?,
            "id":r.get::<_,String>(2)?,"kind":r.get::<_,String>(3)?,"threshold":r.get::<_,Option<i64>>(4)?,
            "fired":r.get::<_,i64>(5)?,"read":r.get::<_,Option<i64>>(6)?.is_some(),"character":r.get::<_,Option<String>>(7)?,
            "server":r.get::<_,Option<String>>(8)?,"cause":r.get::<_,Option<String>>(9)?}))
    })?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(json!({"unread":unread,"notifications":rows}))
}
#[derive(Deserialize)]
pub struct MarkRead {
    note: Uuid,
    id: Uuid,
}
pub async fn mark_read(
    State(app): State<App>,
    headers: HeaderMap,
    Json(mark): Json<MarkRead>,
) -> Result<StatusCode> {
    let viewer = auth::writer(&app, &headers).await?.id;
    app.db(move|db|{
        let sql=format!("UPDATE note_reminders AS r SET read_at=coalesce(read_at,unixepoch()) WHERE r.note=?2 AND r.id=?3 AND fired IS NOT NULL
            AND EXISTS(SELECT 1 FROM notes n WHERE n.id=r.note AND n.owner=?1)
            AND (r.character IS NULL OR EXISTS (SELECT 1 FROM sroster_character c WHERE c.id=r.character AND {VISIBLE}))");
        if db.execute(&sql,params![viewer,mark.note.to_string(),mark.id.to_string()])?==0{
            return Err(ApiError(StatusCode::NOT_FOUND,"Notification unavailable."));
        }
        Ok(())
    }).await?;
    let _ = app.view_changes.send(Change::ReminderInbox(Some(viewer)));
    Ok(StatusCode::NO_CONTENT)
}
