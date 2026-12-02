use crate::{
    auth,
    db::{ApiError, App, Result},
    roster::VISIBLE,
    telemetry::label,
};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, OptionalExtension, Row, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use uuid::Uuid;

const BODY_LIMIT: usize = 5000;
const LEGACY_BODY_LIMIT: usize = 16000;

#[cfg(test)]
mod tests;

#[derive(Serialize, Deserialize)]
pub struct Todo {
    id: Uuid,
    text: String,
    #[serde(default)]
    done: bool,
}
#[derive(Deserialize)]
pub struct Edit {
    revision: u32,
    title: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    done: bool,
    #[serde(default)]
    todos: Vec<Todo>,
    #[serde(default)]
    characters: BTreeSet<i64>,
    reminders: Option<Vec<crate::reminders::Definition>>,
}
#[derive(Clone, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub struct Filter {
    #[serde(default)]
    q: String,
    done: Option<bool>,
    character: Option<String>,
    #[serde(default)]
    offset: u32,
}

impl Filter {
    fn character_scope(&self) -> Result<(Option<i64>, bool)> {
        if self.q.chars().count() > 200 || self.offset > 1_000_000 {
            return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid note search."));
        }
        match self.character.as_deref() {
            None => Ok((None, false)),
            Some("none") => Ok((None, true)),
            Some(id) => id.parse::<i64>().ok().filter(|id| *id > 0)
                .map(|id| (Some(id), false))
                .ok_or(ApiError(StatusCode::BAD_REQUEST, "Invalid note character filter.")),
        }
    }

    pub(crate) fn valid(&self) -> bool {
        self.character_scope().is_ok()
    }
}
#[derive(Deserialize)]
pub struct Version {
    revision: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Completion {
    revision: u32,
    done: bool,
}

fn columns() -> String {
    format!(
        "n.id,n.title,n.body,n.done,n.todos,n.revision,n.updated,
        (SELECT json_group_array(json_object('id',c.id,'name',c.name,'server',c.server))
        FROM note_characters nc JOIN sroster_character c ON c.id=nc.character
        WHERE nc.note=n.id AND {VISIBLE}),{}",
        crate::reminders::projection()
    )
}
fn note(row: &Row<'_>) -> rusqlite::Result<Value> {
    let parse = |i| -> rusqlite::Result<Value> {
        let raw: String = row.get(i)?;
        serde_json::from_str(&raw).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, Box::new(e))
        })
    };
    Ok(
        json!({"id":row.get::<_,String>(0)?,"title":row.get::<_,String>(1)?,"body":row.get::<_,String>(2)?,
        "done":row.get::<_,bool>(3)?,"todos":parse(4)?,"revision":row.get::<_,u32>(5)?,"updated":row.get::<_,i64>(6)?,"characters":parse(7)?,"reminders":parse(8)?}),
    )
}
fn get(db: &Connection, user: i64, id: &str) -> Result<Value> {
    let sql = format!(
        "SELECT {} FROM notes n WHERE n.owner=?1 AND n.id=?2",
        columns()
    );
    Ok(db.query_row(&sql, params![user, id], note)?)
}

pub(crate) fn detail_snapshot(db: &Connection, viewer: i64, id: Uuid) -> Result<Value> {
    match get(db, viewer, &id.to_string()) {
        Ok(note) => Ok(json!({"note":note})),
        Err(ApiError(StatusCode::NOT_FOUND, _)) => Ok(json!({"note":null})),
        Err(error) => Err(error),
    }
}

pub async fn detail(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>> {
    let user = auth::user(&app, &headers).await?;
    Ok(Json(
        app.db(move |db| get(db, user.id, &id.to_string())).await?,
    ))
}
pub async fn characters(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let user = auth::user(&app, &headers).await?;
    Ok(Json(app.db(move |db| characters_snapshot(db, user.id)).await?))
}

pub(crate) fn characters_snapshot(db: &Connection, viewer: i64) -> Result<Value> {
    let mut statement = db.prepare(&format!(
        "SELECT c.id,c.name,c.server FROM sroster_character c WHERE {VISIBLE} ORDER BY c.server,c.name,c.id"
    ))?;
    let rows = statement.query_map([viewer], |r| Ok(json!({
        "id":r.get::<_,i64>(0)?,"name":r.get::<_,String>(1)?,"server":r.get::<_,String>(2)?
    })))?;
    Ok(json!({"characters":rows.collect::<rusqlite::Result<Vec<_>>>()?}))
}

pub async fn list(
    State(app): State<App>,
    headers: HeaderMap,
    Query(filter): Query<Filter>,
) -> Result<Json<Value>> {
    let user = auth::user(&app, &headers).await?;
    Ok(Json(app.db(move |db| list_snapshot(db, user.id, &filter)).await?))
}

pub(crate) fn list_snapshot(db: &Connection, viewer: i64, filter: &Filter) -> Result<Value> {
    let (character, unlinked) = filter.character_scope()?;
    let needle = filter.q.trim().to_lowercase();
    let linked = format!("EXISTS(SELECT 1 FROM note_characters nc JOIN sroster_character c ON c.id=nc.character
        WHERE nc.note=n.id AND (?3 IS NULL OR c.id=?3) AND {VISIBLE})");
    let sql = format!("SELECT {} FROM notes n WHERE n.owner=?1 AND (?2 IS NULL OR n.done=?2)
        AND CASE WHEN ?4 THEN NOT {linked} ELSE (?3 IS NULL OR {linked}) END
        ORDER BY n.updated DESC,n.id", columns());
    let mut stmt = db.prepare(&sql)?;
    let mut rows = stmt.query(params![viewer, filter.done, character, unlinked])?;
    let mut notes = Vec::new();
    let mut skip = filter.offset;
    let mut next = None;
    while let Some(row) = rows.next()? {
        let value = note(row)?;
        let matches = |v: &Value| {
            v.as_str().is_some_and(|s| s.to_lowercase().contains(&needle))
        };
        if !matches(&value["title"])
            && !matches(&value["body"])
            && !value["todos"].as_array().is_some_and(|todos| todos.iter().any(|t| matches(&t["text"])))
        {
            continue;
        }
        if skip > 0 {
            skip -= 1;
            continue;
        }
        if notes.len() == 50 {
            next = Some(filter.offset + 50);
            break;
        }
        notes.push(value);
    }
    Ok(json!({"notes":notes,"next_offset":next}))
}

fn conflict() -> ApiError {
    ApiError(
        StatusCode::CONFLICT,
        "The note has changed. Reopen it to see the latest version.",
    )
}
pub async fn save(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(edit): Json<Edit>,
) -> Result<(StatusCode, Json<Value>)> {
    let user = auth::writer(&app, &headers).await?;
    let viewer = user.id;
    let mut ids = BTreeSet::new();
    let body_length = edit.body.chars().count();
    if !label(edit.title.trim(), 200)
        || body_length > LEGACY_BODY_LIMIT
        || edit.characters.len() > 100
        || edit.todos.len() > 100
        || edit
            .todos
            .iter()
            .any(|t| !label(t.text.trim(), 300) || !ids.insert(t.id))
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Invalid note title, text, tasks or characters.",
        ));
    }
    let (created,value)=app.db(move|db|{
        let id = id.to_string();
        let tx=db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let prior: Option<(u32, String)> = tx.query_row(
            "SELECT revision,body FROM notes WHERE owner=?1 AND id=?2", params![user.id,id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        ).optional()?;
        match &prior {
            Some((current, _)) if *current!=edit.revision=>return Err(conflict()),
            None if edit.revision!=0=>return Err(ApiError(StatusCode::NOT_FOUND,"Note unavailable.")),
            _=>{}
        }
        let body_limit = prior.as_ref().map_or(BODY_LIMIT, |(_, body)| body.chars().count().max(BODY_LIMIT));
        if body_length > body_limit {
            return Err(ApiError(StatusCode::BAD_REQUEST, "Note text exceeds its length limit."));
        }
        for cid in &edit.characters {
            let sql=format!("SELECT c.id FROM sroster_character c WHERE c.id=?2 AND {VISIBLE}");
            tx.query_row(&sql,params![user.id,cid],|_|Ok(()))?;
        }
        // The WHERE guard on conflict preserves isolation even if another user supplies the same UUID.
        let count=tx.execute("INSERT INTO notes(id,owner,title,body,done,todos,revision,updated)
            VALUES (?1,?2,?3,?4,?5,?6,1,unixepoch()) ON CONFLICT(id) DO UPDATE SET title=excluded.title,
            body=excluded.body,done=excluded.done,todos=excluded.todos,revision=notes.revision+1,updated=excluded.updated
            WHERE notes.owner=excluded.owner AND notes.revision=?7",
            params![id,user.id,edit.title.trim(),edit.body,edit.done,json!(edit.todos).to_string(),edit.revision])?;
        if count==0{return Err(ApiError(StatusCode::NOT_FOUND,"Note unavailable."));}
        tx.execute("DELETE FROM note_characters WHERE note=?1",[&id])?;
        for cid in &edit.characters{tx.execute("INSERT INTO note_characters(note,character) VALUES (?1,?2)",params![id,cid])?;}
        crate::reminders::sync(&tx,&id,&edit.characters,edit.reminders.as_deref())?;
        let saved=get(&tx,user.id,&id)?;
        tx.commit()?;
        Ok((prior.is_none(),saved))
    }).await?;
    let _ = app.view_changes.send(crate::live::Change::Notes(viewer, id));
    let _ = app.view_changes.send(crate::live::Change::ReminderInbox(Some(viewer)));
    Ok((
        if created {
            StatusCode::CREATED
        } else {
            StatusCode::OK
        },
        Json(value),
    ))
}

pub async fn complete(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(completion): Json<Completion>,
) -> Result<Json<Value>> {
    let user = auth::writer(&app, &headers).await?;
    let viewer = user.id;
    let (saved, changed) = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let id = id.to_string();
        let (revision, done): (u32, bool) = tx.query_row(
            "SELECT revision,done FROM notes WHERE owner=?1 AND id=?2",
            params![user.id, id], |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        if revision != completion.revision {
            return Err(conflict());
        }
        if done != completion.done {
            tx.execute("UPDATE notes SET done=?3,revision=revision+1,updated=unixepoch()
                WHERE owner=?1 AND id=?2", params![user.id, id, completion.done])?;
        }
        let saved = get(&tx, user.id, &id)?;
        tx.commit()?;
        Ok((saved, done != completion.done))
    }).await?;
    if changed {
        let _ = app.view_changes.send(crate::live::Change::Notes(viewer, id));
    }
    Ok(Json(saved))
}
pub async fn remove(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Query(version): Query<Version>,
) -> Result<StatusCode> {
    let user = auth::writer(&app, &headers).await?;
    let viewer = user.id;
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let id = id.to_string();
        let current: u32 = tx.query_row(
            "SELECT revision FROM notes WHERE owner=?1 AND id=?2",
            params![user.id, id],
            |r| r.get(0),
        )?;
        if current != version.revision {
            return Err(conflict());
        }
        tx.execute("DELETE FROM notes WHERE id=?1", [id])?;
        tx.commit()?;
        Ok(())
    })
    .await?;
    let _ = app.view_changes.send(crate::live::Change::Notes(viewer, id));
    let _ = app.view_changes.send(crate::live::Change::ReminderInbox(Some(viewer)));
    Ok(StatusCode::NO_CONTENT)
}
