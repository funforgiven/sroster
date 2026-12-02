use crate::{
    auth,
    db::{ApiError, App, Result},
};
use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::Response,
};
use rusqlite::{Transaction, TransactionBehavior};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Confirmation {
    confirmation: String,
}

fn purge(tx: &Transaction<'_>, player: i64) -> Result<()> {
    // The initial receiver's foreign keys use NO ACTION for these relationships.
    // Newer character and player records cascade from their parents.
    for statement in [
        "DELETE FROM gameplay_commands WHERE actor=?1 OR target IN
         (SELECT id FROM sroster_character WHERE owner_id=?1)",
        "DELETE FROM schedules WHERE actor=?1",
        "DELETE FROM notes WHERE owner=?1",
        "DELETE FROM character_admissions WHERE owner=?1",
        "DELETE FROM sroster_publiclink WHERE character_id IN
         (SELECT id FROM sroster_character WHERE owner_id=?1)",
        "DELETE FROM sroster_friendgrant WHERE grantee_id=?1 OR all_accounts_owner=?1
            OR character_id IN (SELECT id FROM sroster_character WHERE owner_id=?1)
            OR account_id IN (SELECT id FROM sroster_gameaccount WHERE owner_id=?1)",
        "DELETE FROM sroster_character WHERE owner_id=?1",
        "DELETE FROM sroster_gameaccount WHERE owner_id=?1",
        "DELETE FROM sroster_installation WHERE owner_id=?1",
        "DELETE FROM sroster_player WHERE id=?1",
    ] {
        tx.execute(statement, [player])?;
    }
    Ok(())
}

pub async fn remove(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<Confirmation>,
) -> Result<Response> {
    let viewer = auth::writer(&app, &headers).await?;
    if input.confirmation != "DELETE" {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Type DELETE to confirm account deletion."));
    }
    let proof = auth::deletion::proof_digest(&headers);
    app.db(move |db| {
        db.pragma_update(None, "secure_delete", true)?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        auth::deletion::require_proof(&tx, &viewer, proof.as_deref())?;
        purge(&tx, viewer.id)?;
        tx.commit()?;
        Ok(())
    }).await?;
    app.notify();
    let _ = app.view_changes.send(crate::live::Change::LayoutGallery);
    Ok(auth::deletion::deleted(&app))
}

#[cfg(test)]
mod tests;
