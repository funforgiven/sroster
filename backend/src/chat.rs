use crate::{
    auth,
    db::{ApiError, App, Result},
    telemetry::{ReportTarget, installation_hash},
};
use axum::{
    Json,
    extract::{Path, Query, State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as BASE64};
use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

pub(crate) mod console;
pub(crate) mod outgoing;
pub(crate) mod preferences;

const RETENTION: i64 = 7 * 86400;
const MAX_MESSAGES: i64 = 1000;
const PAGE_SIZE: usize = 100;
const MAX_BATCH: usize = 12;

fn invalid() -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, "Invalid encrypted chat request.")
}

fn hidden() -> ApiError {
    ApiError(StatusCode::NOT_FOUND, "Chat unavailable.")
}

fn changed() -> ApiError {
    ApiError(StatusCode::CONFLICT, "Chat pairing or encrypted message has changed.")
}

fn inbox_owner(db: &Connection, session: &str) -> Result<i64> {
    match auth::deletion::live_unlocked(db, session) {
        Ok((owner, _, _)) => Ok(owner),
        Err(ApiError(StatusCode::LOCKED, _)) => {
            Err(ApiError(StatusCode::LOCKED, "Unlock the dashboard to open chat."))
        }
        Err(error) => Err(error),
    }
}

fn key_id(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn json_body<T>(body: std::result::Result<Json<T>, JsonRejection>) -> Result<T> {
    match body {
        Ok(Json(value)) => Ok(value),
        Err(err) if err.status() == StatusCode::PAYLOAD_TOO_LARGE => {
            Err(ApiError(StatusCode::PAYLOAD_TOO_LARGE, "Encrypted chat batch too large."))
        }
        Err(_) => Err(invalid()),
    }
}

#[derive(Serialize)]
struct Pairing {
    revision: i64,
    key_id: Option<String>,
    binding: Option<String>,
}

struct OwningCharacter {
    installation: Option<i64>,
    account: Option<i64>,
    active_installation: bool,
    has_key: bool,
    pairing: Pairing,
}

fn owned(db: &Connection, owner: i64, character: i64) -> Result<OwningCharacter> {
    db.query_row(
        "SELECT c.installation_id,c.account_id,i.id IS NOT NULL AND i.revoked_at IS NULL,
                coalesce(p.revision,0),p.key_id,p.binding,
                p.installation=c.installation_id AND p.account IS c.account_id
         FROM sroster_character c LEFT JOIN sroster_installation i ON i.id=c.installation_id
         LEFT JOIN chat_pairings p ON p.character=c.id
         WHERE c.id=?1 AND c.owner_id=?2",
        params![character, owner],
        |r| {
            let active_installation: bool = r.get(2)?;
            let key_id = r.get::<_, Option<String>>(4)?;
            let has_key = key_id.is_some();
            let current = active_installation && r.get::<_, Option<bool>>(6)? == Some(true);
            Ok(OwningCharacter {
                installation: r.get(0)?,
                account: r.get(1)?,
                active_installation,
                has_key,
                pairing: Pairing {
                    revision: r.get(3)?,
                    key_id: if current { key_id } else { None },
                    binding: if current { r.get(5)? } else { None },
                },
            })
        },
    ).optional()?.ok_or_else(hidden)
}

#[derive(Deserialize)]
pub struct Page {
    before: Option<i64>,
}

impl Page {
    fn before(&self) -> Result<i64> {
        let before = self.before.unwrap_or(i64::MAX);
        if before <= 0 { return Err(invalid()); }
        Ok(before)
    }
}

#[derive(Serialize)]
struct Envelope {
    sequence: i64,
    id: String,
    at: i64,
    nonce: String,
    ciphertext: String,
}

impl Envelope {
    fn read(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            sequence: row.get(0)?,
            id: row.get(1)?,
            at: row.get(2)?,
            nonce: BASE64.encode(row.get::<_, Vec<u8>>(3)?),
            ciphertext: BASE64.encode(row.get::<_, Vec<u8>>(4)?),
        })
    }
}

pub async fn inbox(
    State(app): State<App>,
    Path(character): Path<i64>,
    headers: HeaderMap,
    Query(page): Query<Page>,
) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?;
    let before = page.before()?;
    Ok(Json(app.db(move |db| {
        let tx = db.transaction()?;
        let owner = inbox_owner(&tx, viewer.session_digest())?;
        let scope = owned(&tx, owner, character)?;
        let (messages, next_before, oldest_sequence) = if scope.pairing.binding.is_some() {
            let cutoff = Utc::now().timestamp() - RETENTION;
            let oldest_sequence: Option<i64> = tx.query_row(
                "SELECT min(sequence) FROM chat_messages WHERE character=?1 AND received>?2",
                params![character, cutoff], |r| r.get(0),
            )?;
            let mut query = tx.prepare(
                "SELECT sequence,id,at,nonce,ciphertext FROM chat_messages
                 WHERE character=?1 AND sequence<?2 AND received>?3
                 ORDER BY sequence DESC LIMIT ?4",
            )?;
            let mut rows = query.query_map(
                params![character, before, cutoff, PAGE_SIZE as i64 + 1],
                Envelope::read,
            )?.collect::<rusqlite::Result<Vec<_>>>()?;
            let has_more = rows.len() > PAGE_SIZE;
            rows.truncate(PAGE_SIZE);
            let cursor = rows.last().filter(|_| has_more).map(|row| row.sequence);
            (rows, cursor, oldest_sequence)
        } else {
            (Vec::new(), None, None)
        };
        Ok(json!({"pairing":scope.pairing,"messages":messages,"next_before":next_before,
            "oldest_sequence":oldest_sequence}))
    }).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangePairing {
    revision: i64,
    key_id: Value,
}

pub async fn save_pairing(
    State(app): State<App>,
    Path(character): Path<i64>,
    headers: HeaderMap,
    body: std::result::Result<Json<ChangePairing>, JsonRejection>,
) -> Result<Json<Value>> {
    let owner = auth::writer(&app, &headers).await?.id;
    let request = json_body(body)?;
    let requested = match request.key_id {
        Value::Null => None,
        Value::String(value) if key_id(&value) => Some(value),
        _ => return Err(invalid()),
    };
    let result = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let scope = owned(&tx, owner, character)?;
        if request.revision != scope.pairing.revision {
            return Err(changed());
        }
        if requested == scope.pairing.key_id && (requested.is_some() || !scope.has_key) {
            return Ok(scope.pairing);
        }
        let revision = scope.pairing.revision + 1;
        let binding = if let Some(id) = requested.as_ref() {
            let installation = scope.installation.filter(|_| scope.active_installation)
                .ok_or(ApiError(StatusCode::CONFLICT, "Connect an active publisher before pairing chat."))?;
            let binding = Uuid::new_v4().to_string();
            tx.execute(
                "INSERT INTO chat_pairings(character,installation,account,revision,key_id,binding)
                 VALUES (?1,?2,?3,?4,?5,?6) ON CONFLICT(character) DO UPDATE SET
                    installation=excluded.installation,account=excluded.account,revision=excluded.revision,
                    key_id=excluded.key_id,binding=excluded.binding",
                params![character, installation, scope.account, revision, id, binding],
            )?;
            Some(binding)
        } else {
            tx.execute(
                "UPDATE chat_pairings SET revision=?2,key_id=NULL,binding=NULL WHERE character=?1",
                params![character, revision],
            )?;
            None
        };
        tx.execute("DELETE FROM chat_messages WHERE character=?1", [character])?;
        tx.commit()?;
        Ok(Pairing { revision, key_id: requested, binding })
    }).await?;
    app.notify();
    Ok(Json(json!({"pairing":result})))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Probe {
    target: ReportTarget,
    key_id: String,
}

pub async fn publisher_binding(
    State(app): State<App>,
    headers: HeaderMap,
    body: std::result::Result<Json<Probe>, JsonRejection>,
) -> Result<Json<Value>> {
    let hash = installation_hash(&headers)?;
    let probe = json_body(body)?;
    if !key_id(&probe.key_id) {
        return Err(invalid());
    }
    let binding: Option<String> = app.db(move |db| {
        let tx = db.transaction()?;
        let (character, installation, account) = probe.target.resolve(&tx, &hash)?;
        Ok(tx.query_row(
            "SELECT binding FROM chat_pairings WHERE character=?1 AND installation=?2 AND account IS ?3 AND key_id=?4",
            params![character, installation, account, probe.key_id], |r| r.get(0),
        ).optional()?)
    }).await?;
    Ok(Json(json!({"binding":binding,"authorize_dispatch":true})))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EncryptedPacket {
    id: Uuid,
    at: i64,
    nonce: String,
    ciphertext: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChatBatch {
    target: ReportTarget,
    binding: Uuid,
    messages: Vec<EncryptedPacket>,
}

pub async fn ingest(
    State(app): State<App>,
    headers: HeaderMap,
    body: std::result::Result<Json<ChatBatch>, JsonRejection>,
) -> Result<StatusCode> {
    let hash = installation_hash(&headers)?;
    let batch = json_body(body)?;
    if !(1..=MAX_BATCH).contains(&batch.messages.len()) || batch.binding.get_version_num() != 4 {
        return Err(invalid());
    }
    let now = Utc::now().timestamp();
    let messages = batch.messages.into_iter().map(|packet| {
        if packet.id.get_version_num() != 4 || !(now-600..=now+75).contains(&packet.at)
            || packet.nonce.len() != 16 || packet.ciphertext.len() > 4096
        {
            return Err(invalid());
        }
        let nonce = BASE64.decode(packet.nonce).map_err(|_| invalid())?;
        let ciphertext = BASE64.decode(packet.ciphertext).map_err(|_| invalid())?;
        if nonce.len() != 12 || !(17..=3072).contains(&ciphertext.len()) {
            return Err(invalid());
        }
        Ok((packet.id.to_string(), packet.at, nonce, ciphertext))
    }).collect::<Result<Vec<_>>>()?;
    let inserted = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (character, installation, account) = batch.target.resolve(&tx, &hash)?;
        let binding = batch.binding.to_string();
        let current: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM chat_pairings
              WHERE character=?1 AND installation=?2 AND account IS ?3 AND binding=?4)",
            params![character, installation, account, binding], |r| r.get(0),
        )?;
        if !current {
            return Err(changed());
        }
        let mut inserted = false;
        for (id, at, nonce, ciphertext) in messages {
            let added = tx.execute(
                "INSERT INTO chat_messages(character,id,at,received,nonce,ciphertext) VALUES(?1,?2,?3,?4,?5,?6)
                 ON CONFLICT DO NOTHING",
                params![character, id, at, now, nonce, ciphertext],
            )?;
            inserted |= added != 0;
            if added == 0 {
                let same: bool = tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM chat_messages
                      WHERE character=?1 AND id=?2 AND at=?3 AND nonce=?4 AND ciphertext=?5)",
                    params![character, id, at, nonce, ciphertext], |r| r.get(0),
                )?;
                if !same {
                    return Err(changed());
                }
            }
        }
        tx.execute("DELETE FROM chat_messages WHERE character=?1 AND sequence < (
            SELECT sequence FROM chat_messages WHERE character=?1 ORDER BY sequence DESC LIMIT 1 OFFSET ?2)",
            params![character, MAX_MESSAGES - 1])?;
        tx.commit()?;
        Ok(inserted)
    }).await?;
    if inserted {
        app.notify();
    }
    Ok(StatusCode::NO_CONTENT)
}

type InboxVersion = (i64, i64, Option<i64>, Option<i64>);

pub(crate) fn inbox_version(db: &Connection, session: &str) -> Result<Option<Vec<InboxVersion>>> {
    match inbox_owner(db, session) {
        Ok(owner) => versions(db, owner).map(Some),
        Err(ApiError(StatusCode::LOCKED, _)) => Ok(None),
        Err(error) => Err(error),
    }
}

fn versions(db: &Connection, owner: i64) -> Result<Vec<InboxVersion>> {
    let cutoff = Utc::now().timestamp() - RETENTION;
    let mut query = db.prepare(
        "SELECT c.id,p.revision,
            (SELECT min(sequence) FROM chat_messages m WHERE m.character=c.id AND m.received>?2),
            (SELECT max(sequence) FROM chat_messages m WHERE m.character=c.id AND m.received>?2)
         FROM chat_pairings p JOIN sroster_character c ON c.id=p.character
         WHERE c.owner_id=?1 ORDER BY c.id",
    )?;
    Ok(query.query_map(params![owner, cutoff], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?)
}

pub(crate) fn prune(db: &Connection, now: i64) -> Result<()> {
    db.execute("DELETE FROM chat_messages WHERE received<=?1", [now-RETENTION])?;
    Ok(())
}

#[cfg(test)]
mod tests;
