use crate::{
    auth,
    db::{ApiError, App, Result},
    roster::VISIBLE,
    telemetry::label,
};
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use uuid::Uuid;

fn missing() -> ApiError {
    ApiError(StatusCode::NOT_FOUND, "Mark unavailable.")
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewMark {
    id: Uuid,
    name: String,
    characters: BTreeSet<i64>,
}

pub async fn create(
    State(app): State<App>,
    headers: HeaderMap,
    Json(req): Json<NewMark>,
) -> Result<(StatusCode, Json<Value>)> {
    let viewer = auth::writer(&app, &headers).await?.id;
    let name = req.name.trim().to_string();
    if !label(&name, 80) || !(1..=100).contains(&req.characters.len()) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Name the mark and select 1–100 characters.",
        ));
    }
    let result = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let id = req.id.to_string();
        let at: Option<i64> = tx.query_row(
            "INSERT INTO history_marks(id,author,name,at) VALUES(?1,?2,?3,unixepoch())
             ON CONFLICT(id) DO NOTHING RETURNING at",
            params![id, viewer, name],
            |row| row.get(0),
        ).optional()?;
        let Some(at) = at else {
            // A retry is valid only for the same author's still-visible targets.
            let at = start(&tx, viewer, &id)?;
            let original_name:String=tx.query_row("SELECT name FROM history_marks WHERE id=?1",[&id],|r|r.get(0))?;
            let mut query=tx.prepare(&format!("SELECT t.character FROM history_mark_targets t
                JOIN sroster_character c ON c.id=t.character AND c.account_id IS t.account
                WHERE t.mark=?2 AND {VISIBLE}"))?;
            let visible=query.query_map(params![viewer,id],|r|r.get(0))?
                .collect::<rusqlite::Result<BTreeSet<i64>>>()?;
            let count:i64=tx.query_row("SELECT count(*) FROM history_mark_targets WHERE mark=?1",[&id],|r|r.get(0))?;
            if original_name!=name || visible!=req.characters || visible.len() as i64!=count {
                return Err(ApiError(StatusCode::CONFLICT,"Mark ID already used."));
            }
            return Ok((StatusCode::OK,Json(json!({"id":id,"name":name,"at":at}))));
        };
        let insert = format!("INSERT INTO history_mark_targets(mark,character,account,last_report) SELECT ?3,c.id,c.account_id,c.reported_at
            FROM sroster_character c WHERE {VISIBLE} AND c.id=?2");
        for target in req.characters {
            if tx.execute(&insert, params![viewer, target, id])? != 1 {
                return Err(ApiError(StatusCode::NOT_FOUND, "Character unavailable."));
            }
        }
        tx.execute(
            "INSERT INTO history_mark_existing(mark,event) SELECT t.mark,e.id FROM history_mark_targets t
             JOIN character_events e ON e.character=t.character AND e.account IS t.account
             JOIN sroster_character c ON c.id=t.character
             WHERE t.mark=?1 AND e.at>=?2 AND (e.private_owner IS NULL OR (e.private_owner=?3 AND c.owner_id=?3))",
            params![id, at, viewer],
        )?;
        tx.commit()?;
        Ok((StatusCode::CREATED,Json(json!({"id":id,"name":name,"at":at}))))
    }).await?;
    if result.0 == StatusCode::CREATED {
        let _ = app.view_changes.send(crate::live::Change::HistoryMarks(viewer));
    }
    Ok(result)
}

pub(super) fn start(db: &Connection, viewer: i64, id: &str) -> Result<i64> {
    db.query_row(
        &format!(
            "SELECT m.at FROM history_marks m JOIN history_mark_targets t ON t.mark=m.id
        JOIN sroster_character c ON c.id=t.character AND c.account_id IS t.account
        WHERE m.author=?1 AND m.id=?2 AND {VISIBLE} LIMIT 1"
        ),
        params![viewer, id],
        |row| row.get(0),
    )
    .optional()?
    .ok_or_else(missing)
}

#[derive(Serialize)]
struct Mark {
    id: String,
    name: String,
    at: i64,
    characters: Vec<Value>,
}

pub async fn list(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    Ok(Json(app.db(move |db| snapshot(db, viewer)).await?))
}

pub(crate) fn snapshot(db: &Connection, viewer: i64) -> Result<Value> {
    let mut query = db.prepare(&format!("SELECT m.id,m.name,m.at,c.id,c.name,c.server
        FROM history_marks m JOIN history_mark_targets t ON t.mark=m.id
        JOIN sroster_character c ON c.id=t.character AND c.account_id IS t.account
        WHERE m.author=?1 AND {VISIBLE} ORDER BY m.at DESC,m.id,c.server,c.name,c.id"))?;
    let mut rows = query.query([viewer])?;
    let mut marks: Vec<Mark> = Vec::new();
    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        let target = json!({"id":row.get::<_,i64>(3)?,"name":row.get::<_,String>(4)?,"server":row.get::<_,String>(5)?});
        match marks.last_mut() {
            Some(mark) if mark.id == id => mark.characters.push(target),
            _ => marks.push(Mark { id, name:row.get(1)?, at:row.get(2)?, characters:vec![target] }),
        }
    }
    Ok(json!({"marks":marks}))
}

pub async fn remove(
    State(app): State<App>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> Result<StatusCode> {
    let viewer = auth::writer(&app, &headers).await?.id;
    app.db(move |db| {
        if db.execute(
            "DELETE FROM history_marks WHERE id=?1 AND author=?2",
            params![id.to_string(), viewer],
        )? == 0
        {
            return Err(missing());
        }
        Ok(())
    })
    .await?;
    let _ = app.view_changes.send(crate::live::Change::HistoryMarks(viewer));
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests;
