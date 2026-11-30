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

// Called before storing any character measurements or linking a Silkroad account.
pub fn check_new(
    db: &Connection,
    publisher: &Publisher,
    report: &Report,
    now: i64,
) -> Result<Option<&'static str>> {
    let owner = publisher.owner;
    let prior: Option<(String, String, bool, Option<i64>)> = db
        .query_row(
            "SELECT id,state,installation=?4 AND game_account IS ?5,report_after FROM character_admissions
         WHERE owner=?1 AND server=?2 AND name=?3",
            params![
                owner,
                report.server,
                report.name,
                publisher.id,
                report.game_account_id
            ],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()?;
    if prior
        .as_ref()
        .is_some_and(|(_, state, _, _)| state == "ignored")
    {
        return Ok(Some("The owner has ignored this character."));
    }
    if prior.as_ref().and_then(|(_, _, _, cutoff)| *cutoff).is_some_and(|cutoff| report.at <= cutoff) {
        return Ok(Some("Publish a new report after the character was deleted."));
    }
    if prior
        .as_ref()
        .is_some_and(|(_, state, same, _)| state == "approved" && *same)
        || !ask_first(db, owner)?
    {
        if let Some((id, ..)) = prior {
            db.execute(
                "UPDATE character_admissions SET state='admitted',admitted_at=?2 WHERE id=?1",
                params![id, report.at],
            )?;
        }
        return Ok(None);
    }
    if !prior.is_some_and(|(_, state, same, _)| state == "pending" && same) {
        // A different source needs its own decision. Old open forms cannot approve it.
        db.execute("INSERT INTO character_admissions(id,owner,server,name,installation,game_account,state,first_seen)
            VALUES(?1,?2,?3,?4,?5,?6,'pending',?7) ON CONFLICT(owner,server,name) DO UPDATE SET
            id=excluded.id,installation=excluded.installation,game_account=excluded.game_account,
            state='pending',first_seen=excluded.first_seen,admitted_at=NULL",
            params![Uuid::new_v4().to_string(),owner,report.server,report.name,publisher.id,report.game_account_id,now])?;
    }
    Ok(Some("The character is waiting for the owner's approval."))
}

pub(crate) fn ignore_deleted(db: &Connection, owner: i64, character: i64) -> Result<()> {
    db.execute(
        "INSERT INTO character_admissions(id,owner,server,name,installation,game_account,state,first_seen,report_after)
         SELECT ?1,c.owner_id,c.server,c.name,c.installation_id,a.number,'ignored',unixepoch(),max(c.reported_at,unixepoch())
         FROM sroster_character c LEFT JOIN sroster_gameaccount a ON a.id=c.account_id
         WHERE c.owner_id=?2 AND c.id=?3
         ON CONFLICT(owner,server,name) DO UPDATE SET id=excluded.id,state='ignored',
            installation=excluded.installation,game_account=excluded.game_account,admitted_at=NULL,
            report_after=excluded.report_after",
        params![Uuid::new_v4().to_string(), owner, character],
    )?;
    Ok(())
}

pub async fn list(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let owner = auth::user(&app, &headers).await?.id;
    app.db(move |db| {
        let tx = db.transaction()?;
        let mut query = tx.prepare("SELECT a.id,a.server,a.name,a.state,a.first_seen,i.name,i.revoked_at IS NULL
            FROM character_admissions a JOIN sroster_installation i ON i.id=a.installation
            WHERE a.owner=?1 AND a.state IN ('pending','approved','ignored') ORDER BY a.first_seen DESC,a.server,a.name")?;
        let characters = query.query_map([owner],|row| Ok(json!({
            "id": row.get::<_,String>(0)?, "server": row.get::<_,String>(1)?, "name": row.get::<_,String>(2)?,
            "state": row.get::<_,String>(3)?, "first_seen": row.get::<_,i64>(4)?,
            "installation": row.get::<_,String>(5)?, "installation_active": row.get::<_,bool>(6)?
        })))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(Json(json!({"ask_first":ask_first(&tx,owner)?,"characters":characters})))
    }).await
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
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests;
