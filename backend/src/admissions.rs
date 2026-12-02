use crate::{
    auth,
    db::{ApiError, App, Result},
    installations::Publisher,
    telemetry::Report,
};
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

fn ask_first(db: &Connection, owner: i64) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM admission_preferences WHERE owner=?1 AND ask_first=1)",
        [owner],
        |row| row.get(0),
    )?)
}

struct PriorAdmission {
    id: String,
    state: String,
    same_source: bool,
    report_after: Option<i64>,
    deleted_game_session: Option<String>,
}

pub(crate) struct Rejection {
    pub reason: &'static str,
    pub changed: bool,
}

impl Rejection {
    fn unchanged(reason: &'static str) -> Self {
        Self { reason, changed: false }
    }
}

// Called before storing any character measurements or linking a Silkroad account.
pub(crate) fn check_new(
    db: &Connection,
    publisher: &Publisher,
    report: &Report,
    now: i64,
) -> Result<Option<Rejection>> {
    let owner = publisher.owner;
    let prior = db
        .query_row(
            "SELECT id,state,installation=?4 AND game_account IS ?5,report_after,deleted_game_session
             FROM character_admissions WHERE owner=?1 AND server=?2 AND name=?3",
            params![
                owner,
                report.server,
                report.name,
                publisher.id,
                report.game_account_id
            ],
            |row| Ok(PriorAdmission {
                id: row.get(0)?,
                state: row.get(1)?,
                same_source: row.get(2)?,
                report_after: row.get(3)?,
                deleted_game_session: row.get(4)?,
            }),
        )
        .optional()?;
    if let Some(previous) = &prior {
        if previous.state == "ignored" {
            return Ok(Some(Rejection::unchanged("The owner has ignored this character.")));
        }
        if previous.report_after.is_some_and(|cutoff| report.at <= cutoff) {
            return Ok(Some(Rejection::unchanged("Publish a new report after the character was deleted.")));
        }
        // Publishers without a session identifier still use the timestamp cutoff.
        if let Some(session) = previous.deleted_game_session.as_deref()
            && report.measurements.get("game_session").and_then(Value::as_str) == Some(session)
        {
            return Ok(Some(Rejection::unchanged("The character can report again in a new game session.")));
        }
    }
    if prior
        .as_ref()
        .is_some_and(|entry| entry.state == "approved" && entry.same_source)
        || !ask_first(db, owner)?
    {
        if let Some(entry) = prior {
            db.execute(
                "UPDATE character_admissions SET state='admitted',admitted_at=?2,deleted_game_session=NULL WHERE id=?1",
                params![entry.id, report.at],
            )?;
        }
        return Ok(None);
    }
    let changed = !prior.is_some_and(|entry| entry.state == "pending" && entry.same_source);
    if changed {
        // A different source needs its own decision. Old open forms cannot approve it.
        db.execute("INSERT INTO character_admissions(id,owner,server,name,installation,game_account,state,first_seen)
            VALUES(?1,?2,?3,?4,?5,?6,'pending',?7) ON CONFLICT(owner,server,name) DO UPDATE SET
            id=excluded.id,installation=excluded.installation,game_account=excluded.game_account,
            state='pending',first_seen=excluded.first_seen,admitted_at=NULL",
            params![Uuid::new_v4().to_string(),owner,report.server,report.name,publisher.id,report.game_account_id,now])?;
    }
    Ok(Some(Rejection { reason: "The character is waiting for the owner's approval.", changed }))
}

pub(crate) fn record_deletion(db: &Connection, owner: i64, character: i64, ignore: bool) -> Result<()> {
    let state = if ignore { "ignored" } else { "reconsidered" };
    db.execute(
        "INSERT INTO character_admissions(id,owner,server,name,installation,game_account,state,first_seen,report_after,deleted_game_session)
         SELECT ?1,c.owner_id,c.server,c.name,c.installation_id,a.number,?4,unixepoch(),max(c.reported_at,unixepoch()),
            CASE WHEN ?4='reconsidered' THEN f.session END
         FROM sroster_character c LEFT JOIN sroster_gameaccount a ON a.id=c.account_id
         LEFT JOIN social_frames f ON f.character=c.id AND f.installation=c.installation_id AND f.account IS c.account_id
         WHERE c.owner_id=?2 AND c.id=?3
         ON CONFLICT(owner,server,name) DO UPDATE SET id=excluded.id,state=excluded.state,
            installation=excluded.installation,game_account=excluded.game_account,admitted_at=NULL,
            report_after=excluded.report_after,deleted_game_session=excluded.deleted_game_session",
        params![Uuid::new_v4().to_string(), owner, character, state],
    )?;
    Ok(())
}

pub async fn list(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let owner = auth::user(&app, &headers).await?.id;
    let data = app.db(move |db| {
        let tx = db.transaction()?;
        list_snapshot(&tx, owner)
    }).await?;
    Ok(Json(data))
}

pub(crate) fn list_snapshot(db: &Connection, owner: i64) -> Result<Value> {
    let mut query = db.prepare("SELECT a.id,a.server,a.name,a.state,a.first_seen,i.name,i.revoked_at IS NULL
        FROM character_admissions a JOIN sroster_installation i ON i.id=a.installation
        WHERE a.owner=?1 AND a.state IN ('pending','approved','ignored') ORDER BY a.first_seen DESC,a.server,a.name")?;
    let characters = query.query_map([owner], |row| Ok(json!({
        "id": row.get::<_,String>(0)?, "server": row.get::<_,String>(1)?, "name": row.get::<_,String>(2)?,
        "state": row.get::<_,String>(3)?, "first_seen": row.get::<_,i64>(4)?,
        "installation": row.get::<_,String>(5)?, "installation_active": row.get::<_,bool>(6)?
    })))?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(json!({"ask_first":ask_first(db,owner)?,"characters":characters}))
}

pub async fn review_count(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let owner = auth::user(&app, &headers).await?.id;
    Ok(Json(app.db(move |db| review_count_snapshot(db, owner)).await?))
}

pub(crate) fn review_count_snapshot(db: &Connection, owner: i64) -> Result<Value> {
    let count: i64 = db.query_row(
        "SELECT count(*) FROM character_admissions a
         JOIN sroster_installation i ON i.id=a.installation AND i.owner_id=a.owner
         JOIN admission_preferences p ON p.owner=a.owner AND p.ask_first=1
         WHERE a.owner=?1 AND a.state='pending' AND i.revoked_at IS NULL",
        [owner],
        |row| row.get(0),
    )?;
    Ok(json!({"pending": count}))
}

pub(crate) fn notify(app: &App, owner: i64) {
    let _ = app.view_changes.send(crate::live::Change::Admissions(owner));
}

#[derive(Deserialize)]
pub struct Policy {
    ask_first: bool,
}

pub async fn policy(
    State(app): State<App>,
    headers: HeaderMap,
    Json(edit): Json<Policy>,
) -> Result<StatusCode> {
    let owner = auth::writer(&app, &headers).await?.id;
    app.db(move |db| {
        db.execute(
            "INSERT INTO admission_preferences VALUES(?1,?2)
            ON CONFLICT(owner) DO UPDATE SET ask_first=excluded.ask_first",
            params![owner, edit.ask_first],
        )?;
        Ok(())
    })
    .await?;
    notify(&app, owner);
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Action {
    Approve,
    Ignore,
    Reconsider,
}

#[derive(Deserialize)]
pub struct Decision {
    action: Action,
    expected: String,
}

pub async fn decide(
    State(app): State<App>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(edit): Json<Decision>,
) -> Result<StatusCode> {
    let owner = auth::writer(&app, &headers).await?.id;
    let id = id.to_string();
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (state, active): (String, bool) = tx.query_row(
            "SELECT a.state,i.revoked_at IS NULL FROM character_admissions a
            JOIN sroster_installation i ON i.id=a.installation WHERE a.id=?1 AND a.owner=?2 AND a.state IN ('pending','approved','ignored')",
            params![id, owner],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        if state != edit.expected {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "This request has changed. Reload the list.",
            ));
        }
        match edit.action {
            Action::Approve if state == "pending" && active => {
                tx.execute(
                    "UPDATE character_admissions SET state='approved' WHERE id=?1",
                    [id],
                )?;
            }
            Action::Ignore if state != "ignored" => {
                tx.execute(
                    "UPDATE character_admissions SET state='ignored' WHERE id=?1",
                    [id],
                )?;
            }
            Action::Reconsider if state == "ignored" => {
                tx.execute("UPDATE character_admissions SET state='reconsidered',id=?2 WHERE id=?1",
                    params![id,Uuid::new_v4().to_string()])?;
            }
            _ => {
                return Err(ApiError(
                    StatusCode::CONFLICT,
                    "That choice is unavailable for this character.",
                ));
            }
        }
        tx.commit()?;
        Ok(())
    })
    .await?;
    notify(&app, owner);
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests;
