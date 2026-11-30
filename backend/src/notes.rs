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
#[derive(Deserialize)]
pub struct Filter {
    #[serde(default)]
    q: String,
    done: Option<bool>,
    character: Option<i64>,
    #[serde(default)]
    offset: u32,
}
#[derive(Deserialize)]
pub struct Version {
    revision: u32,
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
    let characters = app.db(move |db| {
        let mut statement = db.prepare(&format!(
            "SELECT c.id,c.name,c.server FROM sroster_character c WHERE {VISIBLE} ORDER BY c.server,c.name,c.id"
        ))?;
        let rows = statement.query_map([user.id], |r| Ok(json!({
            "id":r.get::<_,i64>(0)?,"name":r.get::<_,String>(1)?,"server":r.get::<_,String>(2)?
        })))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }).await?;
    Ok(Json(json!({"characters":characters})))
}

pub async fn list(
    State(app): State<App>,
    headers: HeaderMap,
    Query(filter): Query<Filter>,
) -> Result<Json<Value>> {
    let user = auth::user(&app, &headers).await?;
    if filter.q.chars().count() > 200 || filter.offset > 1_000_000 {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid note search."));
    }
    let needle = filter.q.trim().to_lowercase();
    let sql=format!("SELECT {} FROM notes n WHERE n.owner=?1 AND (?2 IS NULL OR n.done=?2)
        AND (?3 IS NULL OR EXISTS(SELECT 1 FROM note_characters nc JOIN sroster_character c ON c.id=nc.character
        WHERE nc.note=n.id AND c.id=?3 AND {VISIBLE})) ORDER BY n.updated DESC,n.id",columns());
    let data = app
        .db(move |db| {
            let mut stmt = db.prepare(&sql)?;
            let mut rows = stmt.query(params![user.id, filter.done, filter.character])?;
            let mut notes = Vec::new();
            let mut skip = filter.offset;
            let mut next = None;
            while let Some(row) = rows.next()? {
                let value = note(row)?;
                let matches = |v: &Value| {
                    v.as_str()
                        .is_some_and(|s| s.to_lowercase().contains(&needle))
                };
                if !matches(&value["title"])
                    && !matches(&value["body"])
                    && !value["todos"]
                        .as_array()
                        .is_some_and(|todos| todos.iter().any(|t| matches(&t["text"])))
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
        })
        .await?;
    Ok(Json(data))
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
    let mut ids = BTreeSet::new();
    if !label(edit.title.trim(), 180)
        || edit.body.chars().count() > 16000
        || edit.characters.len() > 100
        || edit.todos.len() > 100
        || edit
            .todos
            .iter()
            .any(|t| !label(t.text.trim(), 240) || !ids.insert(t.id))
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Invalid note title, text, tasks or characters.",
        ));
    }
    let id = id.to_string();
    let (created,value)=app.db(move|db|{
        let tx=db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let prior:Option<u32>=tx.query_row("SELECT revision FROM notes WHERE owner=?1 AND id=?2",params![user.id,id],|r|r.get(0)).optional()?;
        match prior {
            Some(current) if current!=edit.revision=>return Err(conflict()),
            None if edit.revision!=0=>return Err(ApiError(StatusCode::NOT_FOUND,"Note unavailable.")),
            _=>{}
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
    Ok((
        if created {
            StatusCode::CREATED
        } else {
            StatusCode::OK
        },
        Json(value),
    ))
}
pub async fn remove(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Query(version): Query<Version>,
) -> Result<StatusCode> {
    let user = auth::writer(&app, &headers).await?;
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
    Ok(StatusCode::NO_CONTENT)
}
