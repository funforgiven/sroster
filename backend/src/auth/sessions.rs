use super::{User, deletion::live_unlocked, unauthenticated, user, writer};
use crate::db::{ApiError, App, Result};
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
};
use rusqlite::{Connection, TransactionBehavior, params};
use serde_json::{Value, json};
use uuid::Uuid;

// Keep only a coarse display label, independent of the session credential.
pub(super) fn device(headers: &HeaderMap) -> Option<String> {
    let agent = headers.get(header::USER_AGENT)?.to_str().ok()?;
    let browser = [
        ("Edg/", "Edge"),
        ("EdgA/", "Edge"),
        ("EdgiOS/", "Edge"),
        ("OPR/", "Opera"),
        ("Firefox/", "Firefox"),
        ("FxiOS/", "Firefox"),
        ("Chrome/", "Chrome"),
        ("CriOS/", "Chrome"),
        ("Safari/", "Safari"),
    ]
    .into_iter()
    .find(|(marker, _)| agent.contains(marker))
    .map_or("Browser", |(_, name)| name);
    let platform = [
        ("Android", "Android"),
        ("iPhone", "iOS"),
        ("iPad", "iPadOS"),
        ("Windows", "Windows"),
        ("CrOS", "ChromeOS"),
        ("Macintosh", "macOS"),
        ("Linux", "Linux"),
    ]
    .into_iter()
    .find(|(marker, _)| agent.contains(marker));
    Some(match platform {
        Some((_, name)) => format!("{browser} on {name}"),
        None => browser.to_owned(),
    })
}

pub async fn list(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let viewer = user(&app, &headers).await?;
    app.db(move |db| snapshot(db, &viewer).map(Json)).await
}

pub(crate) fn snapshot(db: &Connection, viewer: &User) -> Result<Value> {
    let mut query = db.prepare(
        "SELECT d.handle,d.device,d.started,d.last_used,s.expires,s.digest=?2 AS current
         FROM web_sessions s JOIN browser_session_details d ON d.session=s.digest
         WHERE s.player=?1 AND s.expires>unixepoch() ORDER BY current DESC,d.last_used DESC,d.handle",
    )?;
    let sessions = query
        .query_map(params![viewer.id, viewer.session_digest()], |row| {
            Ok(json!({
                "id": row.get::<_, String>(0)?, "device": row.get::<_, Option<String>>(1)?,
                "started": row.get::<_, Option<i64>>(2)?, "last_used": row.get::<_, Option<i64>>(3)?,
                "expires": row.get::<_, i64>(4)?, "current": row.get::<_, bool>(5)?
            }))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    // A separate request may revoke this browser between authentication and the read.
    if !sessions.first().is_some_and(|entry| entry["current"] == true) {
        return Err(unauthenticated());
    }
    Ok(json!({"sessions": sessions}))
}

pub async fn end_one(
    State(app): State<App>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Value>> {
    end(app, headers, Some(id)).await
}

pub async fn end_others(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    end(app, headers, None).await
}

async fn end(app: App, headers: HeaderMap, target: Option<Uuid>) -> Result<Json<Value>> {
    let viewer = writer(&app, &headers).await?;
    let count=app.db(move|db|{
        let tx=db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        // Recheck the initiating browser under the same lock as the revocation.
        let (player, _, _) = live_unlocked(&tx, viewer.session_digest())?;
        if player != viewer.id {
            return Err(unauthenticated());
        }
        let count = if let Some(id)=target {
            let id=id.simple().to_string();
            let current:bool=tx.query_row("SELECT s.digest=?2 FROM browser_session_details d JOIN web_sessions s ON s.digest=d.session
                WHERE d.handle=?1 AND s.player=?3 AND s.expires>unixepoch()",params![id,viewer.session,viewer.id],|row|row.get(0))?;
            if current {return Err(ApiError(StatusCode::CONFLICT,"Use Sign out for this browser."));}
            tx.execute("DELETE FROM push_devices WHERE player=?1 AND session=(
                SELECT session FROM browser_session_details WHERE handle=?2)",params![viewer.id,id])?;
            tx.execute("DELETE FROM web_sessions WHERE player=?1 AND digest=(SELECT session FROM browser_session_details WHERE handle=?2)",
                params![viewer.id,id])?
        } else {
            tx.execute("DELETE FROM push_devices WHERE player=?1 AND session IN (
                SELECT digest FROM web_sessions WHERE player=?1 AND digest!=?2 AND expires>unixepoch())",
                params![viewer.id,viewer.session])?;
            tx.execute("DELETE FROM web_sessions WHERE player=?1 AND digest!=?2 AND expires>unixepoch()",params![viewer.id,viewer.session])?
        };
        tx.commit()?;
        Ok(count)
    }).await?;
    if count > 0 {
        app.notify();
    }
    Ok(Json(json!({"signed_out":count})))
}

#[cfg(test)]
mod tests;
