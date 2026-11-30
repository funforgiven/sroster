use crate::{
    auth,
    db::{ApiError, App, Result},
    roster::VISIBLE,
};
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::Deserialize;
use serde_json::{Value, json};

pub(crate) const PLAY:&str="(c.owner_id=?1 OR EXISTS(SELECT 1 FROM sroster_friendgrant g WHERE g.grantee_id=?1 AND g.access='play'
    AND (g.character_id=c.id OR g.account_id=c.account_id)))";

#[derive(Deserialize)]
pub struct NewCommand {
    action: String,
    request_id: uuid::Uuid,
}
#[derive(Deserialize)]
pub struct Target {
    server: String,
    name: String,
}
#[derive(Deserialize)]
pub struct Ack {
    server: String,
    name: String,
    success: bool,
}

fn hidden() -> ApiError {
    ApiError(StatusCode::NOT_FOUND, "Target unavailable.")
}

pub async fn list(
    State(app): State<App>,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> Result<Json<Value>> {
    let user = auth::user(&app, &headers).await?;
    Ok(Json(app.db(move|db|{
        db.query_row(&format!("SELECT c.id FROM sroster_character c WHERE {VISIBLE} AND c.id=?2"),params![user.id,id],|_|Ok(()))?;
        let mut q=db.prepare("SELECT id,action,CASE WHEN expires<=unixepoch() AND status='queued' THEN 'expired'
            WHEN expires<=unixepoch() AND status='dispatched' THEN 'unconfirmed' ELSE status END,
            created,completed FROM gameplay_commands WHERE target=?1 ORDER BY rowid DESC LIMIT 20")?;
        let rows=q.query_map([id],|r|Ok(json!({"id":r.get::<_,String>(0)?,"action":r.get::<_,String>(1)?,"status":r.get::<_,String>(2)?,
            "created":r.get::<_,i64>(3)?,"completed":r.get::<_,Option<i64>>(4)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(json!({"commands":rows}))
    }).await?))
}

pub async fn queue(
    State(app): State<App>,
    Path(id): Path<i64>,
    headers: HeaderMap,
    Json(req): Json<NewCommand>,
) -> Result<(StatusCode, Json<Value>)> {
    let user = auth::writer(&app, &headers).await?;
    if !matches!(req.action.as_str(), "start_bot" | "stop_bot") {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Unknown gameplay command.",
        ));
    }
    let key = req.request_id.to_string();
    let command=app.db(move|db|{
        let tx=db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let q=format!("SELECT c.installation_id,unixepoch()-unixepoch(c.received_at),(i.revoked_at IS NULL AND coalesce(json_extract(c.latest,'$.bot_controls'),0)=1) FROM sroster_character c
            JOIN sroster_installation i ON i.id=c.installation_id WHERE {PLAY} AND c.id=?2");
        let (installation,age,active):(i64,i64,bool)=tx.query_row(&q,params![user.id,id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional()?.ok_or_else(hidden)?;
        let prior:Option<(String,i64,String)>=tx.query_row("SELECT id,target,action FROM gameplay_commands WHERE actor=?1 AND request_id=?2",
            params![user.id,key],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional()?;
        if let Some((old,target,action))=prior{
            return if target==id && req.action==action {Ok(old)}else{Err(ApiError(StatusCode::CONFLICT,"Request ID already used."))};
        }
        if age>90||!active{return Err(ApiError(StatusCode::CONFLICT,"The target is offline or has not enabled bot controls."));}
        let cmd=uuid::Uuid::new_v4().to_string();
        tx.execute("INSERT INTO gameplay_commands (id,request_id,actor,target,installation,action,status,created,expires)
            VALUES (?1,?2,?3,?4,?5,?6,'queued',unixepoch(),unixepoch()+60)",params![cmd,key,user.id,id,installation,req.action])?;
        tx.commit()?;Ok(cmd)
    }).await?;
    Ok((StatusCode::ACCEPTED, Json(json!({"id":command}))))
}

fn target(db: &Connection, hash: &str, server: &str, name: &str) -> Result<(i64, i64)> {
    let install: i64 = db
        .query_row(
            "SELECT id FROM sroster_installation WHERE credential_digest=?1 AND revoked_at IS NULL",
            [hash],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(auth::unauthenticated)?;
    let id = db
        .query_row(
            "SELECT id FROM sroster_character WHERE installation_id=?1 AND server=?2 AND name=?3
        AND unixepoch(received_at)>=unixepoch()-90",
            params![install, server, name],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(hidden)?;
    Ok((install, id))
}

pub async fn next(
    State(app): State<App>,
    headers: HeaderMap,
    Json(me): Json<Target>,
) -> Result<Json<Value>> {
    let hash = crate::telemetry::installation_hash(&headers)?;
    let command=app.db(move|db|{
        let tx=db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (installation,id)=target(&tx,&hash,&me.server,&me.name)?;
        // Failed deliveries never re-run. A later request can explicitly queue a new command.
        loop{
            let row:Option<(String,String,i64,i64)>=tx.query_row("SELECT id,action,actor,expires FROM gameplay_commands
                WHERE target=?1 AND installation=?2 AND status='queued' AND expires>unixepoch() ORDER BY rowid LIMIT 1",
                params![id,installation],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).optional()?;
            let Some((cmd,action,actor,expires))=row else {tx.commit()?; return Ok(Value::Null);};
            let permitted=tx.query_row(&format!("SELECT EXISTS(SELECT 1 FROM sroster_character c WHERE {PLAY} AND c.id=?2 AND coalesce(json_extract(c.latest,'$.bot_controls'),0)=1)"),
                params![actor,id],|r|r.get::<_,bool>(0))?;
            if !permitted{
                tx.execute("UPDATE gameplay_commands SET status='cancelled',completed=unixepoch() WHERE id=?1",[cmd])?;
                continue;
            }
            tx.execute("UPDATE gameplay_commands SET status='dispatched' WHERE id=?1",[&cmd])?;
            tx.commit()?;
            return Ok(json!({"id":cmd,"action":action,"expires":expires,"server":me.server,"name":me.name}));
        }
    }).await?;
    Ok(Json(json!({"command":command})))
}

pub async fn ack(
    State(app): State<App>,
    Path(cmd): Path<String>,
    headers: HeaderMap,
    Json(result): Json<Ack>,
) -> Result<StatusCode> {
    let hash = crate::telemetry::installation_hash(&headers)?;
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (install, id) = target(&tx, &hash, &result.server, &result.name)?;
        let state = if result.success { "done" } else { "failed" };
        let action:Option<String> = tx.query_row(
            "UPDATE gameplay_commands SET status=?1,completed=unixepoch()
             WHERE id=?2 AND target=?3 AND installation=?4 AND status='dispatched' RETURNING action",
            params![state, cmd, id, install], |r|r.get(0)
        ).optional()?;
        if result.success {
            if let Some(action)=action.as_deref() {crate::history::command(&tx,id,&cmd,action)?;}
        }
        match action.as_deref(){
            Some("stop_bot") if result.success => crate::reminders::bot_stopped(&tx,id,chrono::Utc::now().timestamp())?,
            Some(_) => {},
            None => {
                let already:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM gameplay_commands
                    WHERE id=?1 AND target=?2 AND installation=?3 AND status=?4)",params![cmd,id,install,state],|r|r.get(0))?;
                if !already{return Err(hidden());}
            }
        }
        tx.commit()?;
        Ok(())
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}
