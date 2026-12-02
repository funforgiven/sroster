use super::{BASE64, changed, invalid, json_body, owned};
use crate::{
    auth,
    db::{ApiError, App, Result},
    roster::GAME_DISCONNECTED_AT,
    telemetry::{ReportTarget, installation_hash},
};
use axum::{
    Json,
    extract::{Path, State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode},
};
use base64::Engine;
use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use uuid::Uuid;

const TTL: i64 = 60;
const CHANNELS: &[&str] = &["all", "private", "party", "guild", "union", "stall", "note", "global"];
const AWAITING_AUTHORIZATION: &str = "(status='dispatched' AND EXISTS(
    SELECT 1 FROM chat_dispatch WHERE message=chat_outbox.id AND authorized=0))";

fn valid_session(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub(crate) fn record(db: &Connection, character: i64, at: i64, input: &Map<String, Value>) -> Result<()> {
    let state = input.get("game_session").and_then(Value::as_str).filter(|id| valid_session(id))
        .zip(input.get("chat_send_binding").and_then(Value::as_str)
            .and_then(|binding| Uuid::parse_str(binding).ok()).filter(|binding| binding.get_version_num() == 4))
        .zip(input.get("chat_send_channels").and_then(Value::as_array)).map(|((session, binding), offered)| {
            let channels = CHANNELS.iter().filter(|channel| {
                offered.iter().any(|value| value.as_str() == Some(**channel))
            }).collect::<Vec<_>>();
            (session, binding.to_string(), channels)
        }).filter(|(_, _, channels)| input.get("chat_send_authorization").and_then(Value::as_bool) == Some(true)
            && !channels.is_empty());
    if let Some((session, binding, channels)) = state {
        let channels = json!(channels).to_string();
        db.execute(
            &format!("UPDATE chat_outbox SET status='cancelled',ciphertext=NULL,finished=unixepoch()
             WHERE character=?1 AND (status='queued' OR {AWAITING_AUTHORIZATION})
               AND (game_session!=?2 OR binding!=?3 OR EXISTS(
                SELECT 1 FROM chat_publishers p WHERE p.character=?1 AND p.channels!=?4))"),
            params![character, session, binding, channels],
        )?;
        db.execute(
            "INSERT INTO chat_publishers(character,report_at,game_session,binding,channels)
             SELECT ?1,?2,?3,?4,?5 FROM chat_pairings WHERE character=?1 AND binding=?4
             ON CONFLICT(character) DO UPDATE SET report_at=excluded.report_at,
                 game_session=excluded.game_session,binding=excluded.binding,channels=excluded.channels",
            params![character, at, session, binding, channels],
        )?;
    } else {
        db.execute(
            &format!("UPDATE chat_outbox SET status='cancelled',ciphertext=NULL,finished=unixepoch()
             WHERE character=?1 AND (status='queued' OR {AWAITING_AUTHORIZATION})"),
            [character],
        )?;
        db.execute("DELETE FROM chat_publishers WHERE character=?1", [character])?;
    }
    Ok(())
}

pub(crate) fn cancel_disconnected(db: &Connection, character: i64, session: &str) -> Result<()> {
    db.execute(
        &format!("UPDATE chat_outbox SET status='cancelled',ciphertext=NULL,finished=unixepoch()
         WHERE character=?1 AND game_session=?2 AND (status='queued' OR {AWAITING_AUTHORIZATION})"),
        params![character, session],
    )?;
    Ok(())
}

fn publisher(db: &Connection, character: i64, binding: &str, now: i64) -> Result<Option<(String, String)>> {
    Ok(db.query_row(
        &format!("SELECT p.game_session,p.channels FROM chat_publishers p
         JOIN sroster_character c ON c.id=p.character AND c.reported_at=p.report_at
         JOIN sroster_installation i ON i.id=c.installation_id AND i.revoked_at IS NULL
         WHERE p.character=?1 AND p.binding=?2 AND p.channels!='[]' AND unixepoch(c.received_at)>?3-75
           AND {GAME_DISCONNECTED_AT} IS NULL"),
        params![character, binding, now], |r| Ok((r.get(0)?, r.get(1)?)),
    ).optional()?)
}

pub async fn status(
    State(app): State<App>,
    Path(character): Path<i64>,
    headers: HeaderMap,
) -> Result<Json<Value>> {
    let owner = auth::user(&app, &headers).await?.id;
    app.db(move |db| {
        let tx = db.transaction()?;
        snapshot(&tx, owner, character).map(Json)
    }).await
}

pub(crate) fn snapshot(tx: &Connection, owner: i64, character: i64) -> Result<Value> {
        let scope = owned(tx, owner, character)?;
        let Some(binding) = scope.pairing.binding else {
            return Ok(json!({"binding":null,"session":null,"channels":[],"receipts":[]}));
        };
        let now = Utc::now().timestamp();
        let (session, channels) = publisher(tx, character, &binding, now)?
            .map(|(session, channels)| (Some(session), channels))
            .unwrap_or((None, "[]".into()));
        let mut q = tx.prepare(
            &format!("SELECT id,created,expires,finished,CASE
                WHEN (status='queued' OR {AWAITING_AUTHORIZATION}) AND browser_session IS NULL THEN 'cancelled'
                WHEN (status='queued' OR {AWAITING_AUTHORIZATION}) AND expires<=?3 THEN 'expired'
                WHEN status='dispatched' AND expires<=?3 THEN 'unconfirmed'
                ELSE status END
             FROM chat_outbox WHERE character=?1 AND binding=?2 AND created>?3-86400
             ORDER BY created DESC,id DESC LIMIT 20"),
        )?;
        let receipts = q.query_map(params![character, binding, now], |r| Ok(json!({
            "id":r.get::<_, String>(0)?,"created":r.get::<_, i64>(1)?,"expires":r.get::<_, i64>(2)?,
            "finished":r.get::<_, Option<i64>>(3)?,"status":r.get::<_, String>(4)?,
        })))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let channels = serde_json::from_str::<Value>(&channels)
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Chat channels unavailable."))?;
        Ok(json!({"binding":binding,"session":session,"channels":channels,"receipts":receipts}))
}

const SESSION_VALID: &str = "EXISTS(SELECT 1 FROM web_sessions s
    LEFT JOIN dashboard_pins p ON p.player=s.player LEFT JOIN dashboard_unlocks u ON u.session=s.digest
    WHERE s.digest=?1 AND s.player=?2 AND s.expires>?3 AND (p.player IS NULL OR u.session IS NOT NULL))";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Send {
    id: Uuid,
    binding: Uuid,
    session: String,
    nonce: String,
    ciphertext: String,
}

pub async fn queue(
    State(app): State<App>,
    Path(character): Path<i64>,
    headers: HeaderMap,
    body: std::result::Result<Json<Send>, JsonRejection>,
) -> Result<(StatusCode, Json<Value>)> {
    let user = auth::writer(&app, &headers).await?;
    let request = json_body(body)?;
    if request.id.get_version_num() != 4 || request.binding.get_version_num() != 4
        || !valid_session(&request.session) || request.nonce.len() != 16 || request.ciphertext.len() > 1366
    {
        return Err(invalid());
    }
    let nonce = BASE64.decode(&request.nonce).map_err(|_| invalid())?;
    let ciphertext = BASE64.decode(&request.ciphertext).map_err(|_| invalid())?;
    if nonce.len() != 12 || !(17..=1024).contains(&ciphertext.len()) {
        return Err(invalid());
    }
    let owner = user.id;
    let browser_session = user.session_digest().to_owned();
    let id = request.id.to_string();
    let response_id = id.clone();
    let binding = request.binding.to_string();
    let fingerprint = auth::digest(&format!("chat-send:{binding}:{}:{}:{}",
        request.session, request.nonce, request.ciphertext));
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let now = Utc::now().timestamp();
        let scope = owned(&tx, owner, character)?;
        if scope.pairing.binding.as_deref() != Some(binding.as_str()) {
            return Err(changed());
        }
        let prior: Option<(i64,String)> = tx.query_row(
            "SELECT character,digest FROM chat_outbox WHERE id=?1", [&id],
            |r| Ok((r.get(0)?,r.get(1)?)),
        ).optional()?;
        if let Some(prior) = prior {
            return if prior == (character, fingerprint) { Ok(()) } else { Err(changed()) };
        }
        if !publisher(&tx, character, &binding, now)?.is_some_and(|(session, _)| session == request.session) {
            return Err(ApiError(StatusCode::CONFLICT, "Chat sender is offline, disabled or changed."));
        }
        let allowed: bool = tx.query_row(&format!("SELECT {SESSION_VALID}"),
            params![browser_session, owner, now], |r| r.get(0))?;
        if !allowed { return Err(auth::unauthenticated()); }
        let busy: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM chat_outbox WHERE character=?1 AND binding=?2 AND
               (created>?3-2 OR (expires>?3 AND status IN ('queued','dispatched'))))",
            params![character,binding,now], |r| r.get(0),
        )?;
        if busy {
            return Err(ApiError(StatusCode::TOO_MANY_REQUESTS, "Wait for the pending chat send."));
        }
        let added = tx.execute(
            "INSERT INTO chat_outbox(id,character,binding,game_session,browser_session,nonce,digest,ciphertext,status,created,expires)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,'queued',?9,?10) ON CONFLICT DO NOTHING",
            params![id,character,binding,request.session,browser_session,nonce,fingerprint,ciphertext,now,now+TTL],
        )?;
        if added != 1 { return Err(changed()); }
        tx.commit()?;
        Ok(())
    }).await?;
    let _ = app.view_changes.send(crate::live::Change::ChatOutgoing(character));
    Ok((StatusCode::ACCEPTED, Json(json!({"id":response_id}))))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Poll {
    target: ReportTarget,
    binding: Uuid,
    session: String,
    #[serde(default)]
    authorize_dispatch: bool,
}

pub async fn next(
    State(app): State<App>,
    headers: HeaderMap,
    body: std::result::Result<Json<Poll>, JsonRejection>,
) -> Result<Json<Value>> {
    let hash = installation_hash(&headers)?;
    let request = json_body(body)?;
    if request.binding.get_version_num() != 4 || !valid_session(&request.session) {
        return Err(invalid());
    }
    let (changed, message) = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (character, installation, account) = request.target.resolve(&tx, &hash)?;
        let binding = request.binding.to_string();
        let now = Utc::now().timestamp();
        let owner: Option<i64> = tx.query_row(
            "SELECT c.owner_id FROM chat_pairings p JOIN sroster_character c ON c.id=p.character
             WHERE p.character=?1 AND p.binding=?2 AND p.installation=?3 AND p.account IS ?4",
            params![character,binding,installation,account], |r| r.get(0),
        ).optional()?;
        let Some(owner) = owner else { return Ok((None, Value::Null)); };
        let Some((_, channels)) = publisher(&tx, character, &binding, now)?
            .filter(|(session, _)| request.authorize_dispatch && session == &request.session)
        else { return Ok((None, Value::Null)); };
        type Row = (String, Option<String>, Vec<u8>, Vec<u8>, i64);
        let row: Option<Row> = tx.query_row(
            "SELECT id,browser_session,nonce,ciphertext,expires FROM chat_outbox
             WHERE character=?1 AND binding=?2 AND game_session=?3 AND status='queued'
               AND expires>?4 AND ciphertext IS NOT NULL ORDER BY created,id LIMIT 1",
            params![character,binding,request.session,now],
            |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?)),
        ).optional()?;
        let Some((id, session, nonce, ciphertext, expires)) = row else { return Ok((None, Value::Null)); };
        let allowed: bool = tx.query_row(&format!("SELECT {SESSION_VALID}"),
            params![session,owner,now], |r| r.get(0))?;
        if !allowed {
            tx.execute("UPDATE chat_outbox SET status='cancelled',ciphertext=NULL,finished=?2 WHERE id=?1",
                params![id,now])?;
            tx.commit()?;
            return Ok((Some(character), Value::Null));
        }
        tx.execute("UPDATE chat_outbox SET status='dispatched',ciphertext=NULL WHERE id=?1", [&id])?;
        tx.execute("INSERT INTO chat_dispatch(message,channels) VALUES(?1,?2)", params![id,channels])?;
        tx.commit()?;
        Ok((Some(character), json!({"id":id,"nonce":BASE64.encode(nonce),"ciphertext":BASE64.encode(ciphertext),
            "binding":binding,"session":request.session,"expires":expires,"authorize_dispatch":true})))
    }).await?;
    if let Some(character) = changed {
        let _ = app.view_changes.send(crate::live::Change::ChatOutgoing(character));
    }
    Ok(Json(json!({"message":message})))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dispatch {
    server: String,
    name: String,
    binding: Uuid,
    session: String,
}

pub async fn authorize(
    State(app): State<App>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    body: std::result::Result<Json<Dispatch>, JsonRejection>,
) -> Result<StatusCode> {
    let hash = installation_hash(&headers)?;
    let request = json_body(body)?;
    if request.binding.get_version_num() != 4 || !valid_session(&request.session) {
        return Err(invalid());
    }
    let (character, allowed) = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (installation, character) = crate::commands::target(&tx, &hash, &request.server, &request.name)?;
        let now = Utc::now().timestamp();
        let (id, binding) = (id.to_string(), request.binding.to_string());
        let (session, owner, channels): (Option<String>, i64, String) = tx.query_row(
            "SELECT o.browser_session,c.owner_id,d.channels FROM chat_outbox o
             JOIN chat_dispatch d ON d.message=o.id AND d.authorized=0
             JOIN sroster_character c ON c.id=o.character
             JOIN chat_pairings p ON p.character=c.id AND p.installation=?3
                AND p.account IS c.account_id AND p.binding=o.binding
             WHERE o.id=?1 AND o.character=?2 AND o.binding=?4 AND o.game_session=?5
                AND o.status='dispatched' AND o.expires>?6",
            params![id,character,installation,binding,request.session,now],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        ).optional()?.ok_or_else(changed)?;
        let active: bool = tx.query_row(&format!("SELECT {SESSION_VALID}"),
            params![session,owner,now], |r| r.get(0))?;
        let allowed = active && publisher(&tx, character, &binding, now)?
            .is_some_and(|scope| scope == (request.session, channels));
        if allowed {
            tx.execute("UPDATE chat_dispatch SET authorized=1 WHERE message=?1", [&id])?;
        } else {
            tx.execute("UPDATE chat_outbox SET status='cancelled',finished=?2 WHERE id=?1", params![id,now])?;
        }
        tx.commit()?;
        Ok((character, allowed))
    }).await?;
    if !allowed {
        let _ = app.view_changes.send(crate::live::Change::ChatOutgoing(character));
        return Err(ApiError(StatusCode::FORBIDDEN, "Chat sender is offline, disabled or changed."));
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    server: String,
    name: String,
    binding: Uuid,
    session: String,
    success: bool,
}

pub async fn ack(
    State(app): State<App>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    body: std::result::Result<Json<Receipt>, JsonRejection>,
) -> Result<StatusCode> {
    let hash = installation_hash(&headers)?;
    let receipt = json_body(body)?;
    if !valid_session(&receipt.session) { return Err(invalid()); }
    let character = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (installation, character) = crate::commands::target(&tx, &hash, &receipt.server, &receipt.name)?;
        let status = if receipt.success { "sent" } else { "failed" };
        let binding = receipt.binding.to_string();
        let id = id.to_string();
        let matched = tx.execute(
            "UPDATE chat_outbox SET status=?1,finished=coalesce(finished,unixepoch())
             WHERE id=?2 AND character=?3 AND binding=?4 AND game_session=?5
               AND status IN ('dispatched',?1) AND expires>unixepoch()-90
               AND NOT EXISTS(SELECT 1 FROM chat_dispatch WHERE message=?2 AND authorized=0)
               AND EXISTS(SELECT 1 FROM chat_pairings p JOIN sroster_character c ON c.id=p.character
                 WHERE p.character=?3 AND p.binding=?4 AND p.installation=?6 AND p.account IS c.account_id)
               AND EXISTS(SELECT 1 FROM chat_publishers s WHERE s.character=?3 AND s.binding=?4 AND s.game_session=?5)",
            params![status,id,character,binding,receipt.session,installation],
        )?;
        if matched == 0 { return Err(changed()); }
        tx.commit()?;
        Ok(character)
    }).await?;
    let _ = app.view_changes.send(crate::live::Change::ChatOutgoing(character));
    Ok(StatusCode::NO_CONTENT)
}

pub(crate) fn prune(db: &Connection, now: i64) -> Result<()> {
    db.execute("DELETE FROM chat_outbox WHERE created<=?1-86400", [now])?;
    db.execute("UPDATE chat_outbox SET ciphertext=NULL WHERE expires<=?1 AND ciphertext IS NOT NULL", [now])?;
    Ok(())
}

#[cfg(test)]
mod tests;
