use std::collections::HashSet;

use axum::{Json, extract::State, http::{HeaderMap, StatusCode}};
use rusqlite::{TransactionBehavior, params};
use serde::{Deserialize, Serialize};

use crate::{admissions, auth, db::{ApiError, App, Result}, overlays};

#[derive(Serialize)]
pub struct OwnedCharacter {
    id: i64,
    name: String,
    server: String,
    received_at: i64,
}

pub async fn list(State(app): State<App>, headers: HeaderMap) -> Result<Json<Vec<OwnedCharacter>>> {
    let viewer = auth::user(&app, &headers).await?;
    Ok(Json(app.db(move |db| {
        let mut query = db.prepare(
            "SELECT id,name,server,unixepoch(received_at) FROM sroster_character
             WHERE owner_id=?1 ORDER BY server,name,id",
        )?;
        let rows = query.query_map([viewer.id], |row| Ok(OwnedCharacter {
            id: row.get(0)?,
            name: row.get(1)?,
            server: row.get(2)?,
            received_at: row.get(3)?,
        }))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Confirmation {
    characters: Vec<i64>,
    confirmation: String,
    #[serde(default)]
    mode: DeleteMode,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum DeleteMode {
    Delete,
    #[default]
    DeleteAndIgnore,
}

pub async fn remove(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<Confirmation>,
) -> Result<StatusCode> {
    let viewer = auth::writer(&app, &headers).await?;
    if input.confirmation != "DELETE" {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Type DELETE to confirm character deletion."));
    }
    let ids: HashSet<_> = input.characters.iter().copied().collect();
    if ids.is_empty() || ids.len() != input.characters.len() || ids.iter().any(|id| *id <= 0) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Select distinct characters to delete."));
    }
    let ignore = matches!(input.mode, DeleteMode::DeleteAndIgnore);
    let selection = serde_json::json!(input.characters).to_string();
    app.db(move |db| {
        db.pragma_update(None, "secure_delete", true)?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (owner, _, _) = auth::deletion::live_unlocked(&tx, viewer.session_digest())?;
        if owner != viewer.id {
            return Err(auth::unauthenticated());
        }
        let count: i64 = tx.query_row(
            "SELECT count(*) FROM sroster_character WHERE owner_id=?1 AND id IN (SELECT value FROM json_each(?2))",
            params![owner,selection],
            |row| row.get(0),
        )?;
        if usize::try_from(count).ok() != Some(ids.len()) {
            return Err(ApiError(StatusCode::NOT_FOUND, "One or more selected characters are unavailable."));
        }
        for &id in &ids {
            admissions::record_deletion(&tx, owner, id, ignore)?;
        }
        // The original receiver uses NO ACTION for these relationships.
        for statement in [
            "DELETE FROM gameplay_commands WHERE target IN (SELECT value FROM json_each(?1))",
            "DELETE FROM sroster_publiclink WHERE character_id IN (SELECT value FROM json_each(?1))",
            "DELETE FROM sroster_friendgrant WHERE character_id IN (SELECT value FROM json_each(?1))",
            "DELETE FROM sroster_character WHERE id IN (SELECT value FROM json_each(?1))",
        ] {
            tx.execute(statement, [&selection])?;
        }
        overlays::remove_characters(&tx, owner, &ids)?;
        tx.commit()?;
        Ok(())
    }).await?;
    app.notify();
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests;
