use super::{Envelope, PAGE_SIZE, Page, RETENTION};
use crate::{auth, db::{ApiError, App, Result}};
use axum::{Json, extract::{Query, State}, http::{HeaderMap, StatusCode}};
use chrono::Utc;
use rusqlite::params;
use serde::Serialize;

#[derive(Serialize)]
struct Source {
    character: i64,
    server: String,
    name: String,
    binding: String,
    key_id: String,
    oldest_sequence: Option<i64>,
}

#[derive(Serialize)]
struct Message {
    #[serde(flatten)]
    envelope: Envelope,
    character: i64,
    binding: String,
    received: i64,
}

#[derive(Serialize)]
pub struct Inbox {
    sources: Vec<Source>,
    messages: Vec<Message>,
    next_before: Option<i64>,
    retained_after: i64,
}

const CURRENT: &str = "WITH current_chat AS (
    SELECT c.id AS character,c.server,c.name,p.binding,p.key_id
    FROM sroster_character c
    JOIN chat_pairings p ON p.character=c.id AND p.installation=c.installation_id
        AND p.account IS c.account_id
    JOIN sroster_installation i ON i.id=p.installation AND i.revoked_at IS NULL
    WHERE c.owner_id=?1 AND p.binding IS NOT NULL
)";

pub async fn inbox(
    State(app): State<App>,
    headers: HeaderMap,
    Query(page): Query<Page>,
) -> Result<Json<Inbox>> {
    let owner = auth::user(&app, &headers).await?;
    if owner.locked {
        return Err(ApiError(StatusCode::LOCKED, "Unlock the dashboard to open chat."));
    }
    let before = page.before()?;
    Ok(Json(app.db(move |db| {
        let tx = db.transaction()?;
        let retained_after = Utc::now().timestamp() - RETENTION;
        let sources = tx.prepare(&format!("{CURRENT}
            SELECT c.character,c.server,c.name,c.binding,c.key_id,
                (SELECT min(sequence) FROM chat_messages m WHERE m.character=c.character AND m.received>?2)
            FROM current_chat c ORDER BY c.character"))?
            .query_map(params![owner.id, retained_after], |r| Ok(Source {
                character: r.get(0)?, server: r.get(1)?, name: r.get(2)?, binding: r.get(3)?,
                key_id: r.get(4)?, oldest_sequence: r.get(5)?,
            }))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let mut messages = tx.prepare(&format!("{CURRENT}
            SELECT m.sequence,m.id,m.at,m.nonce,m.ciphertext,m.character,c.binding,m.received
            FROM current_chat c JOIN chat_messages m ON m.character=c.character
            WHERE m.received>?2 AND m.sequence<?3 ORDER BY m.sequence DESC LIMIT ?4"))?
            .query_map(params![owner.id, retained_after, before, PAGE_SIZE as i64 + 1], |r| Ok(Message {
                envelope: Envelope::read(r)?, character: r.get(5)?, binding: r.get(6)?, received: r.get(7)?,
            }))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let has_more = messages.len() > PAGE_SIZE;
        messages.truncate(PAGE_SIZE);
        let next_before = messages.last().filter(|_| has_more).map(|row| row.envelope.sequence);
        Ok(Inbox { sources, messages, next_before, retained_after })
    }).await?))
}
