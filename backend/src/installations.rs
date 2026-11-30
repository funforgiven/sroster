use crate::{
    auth,
    db::{ApiError, App, Result},
    telemetry::label,
};
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::Deserialize;
use serde_json::{Value, json};

pub async fn list(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let u = auth::user(&app, &headers).await?;
    Ok(Json(app.db(move|db|{
        let mut s=db.prepare("SELECT i.id,i.name,unixepoch(i.created_at),unixepoch(i.revoked_at),
            CASE WHEN r.pending_digest IS NOT NULL AND r.expires>unixepoch() AND i.revoked_at IS NULL THEN r.expires END,r.completed
            FROM sroster_installation i LEFT JOIN installation_rotations r ON r.installation=i.id WHERE i.owner_id=?1 ORDER BY i.id")?;
        let rows=s.query_map([u.id],|r|Ok(json!({"id":r.get::<_,i64>(0)?,"name":r.get::<_,String>(1)?,"created_at":r.get::<_,i64>(2)?,"revoked_at":r.get::<_,Option<i64>>(3)?,"rotation_expires":r.get::<_,Option<i64>>(4)?,"rotated_at":r.get::<_,Option<i64>>(5)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(json!({"installations":rows}))
    }).await?))
}

#[derive(Deserialize)]
pub struct NewInstallation {
    name: String,
}

pub async fn create(
    State(app): State<App>,
    headers: HeaderMap,
    Json(body): Json<NewInstallation>,
) -> Result<(StatusCode, Json<Value>)> {
    let u = auth::writer(&app, &headers).await?;
    if !label(&body.name, 100) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Enter a PC name (1 to 100 characters).",
        ));
    }
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let name = body.name.trim().to_string();
    let id=app.db(move|db|{
        db.execute("INSERT INTO sroster_installation (name,credential_digest,created_at,owner_id) VALUES (?1,?2,CURRENT_TIMESTAMP,?3)",params![name,hash,u.id])?;
        Ok(db.last_insert_rowid())
    }).await?;
    Ok((
        StatusCode::CREATED,
        Json(json!({"id":id,"name":body.name.trim(),"token":token})),
    ))
}

pub async fn revoke(
    State(app): State<App>,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> Result<StatusCode> {
    let u = auth::writer(&app, &headers).await?;
    app.db(move|db|{
        let tx=db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if tx.execute("UPDATE sroster_installation SET revoked_at=coalesce(revoked_at,CURRENT_TIMESTAMP) WHERE id=?1 AND owner_id=?2",params![id,u.id])?==0{
            return Err(ApiError(StatusCode::NOT_FOUND,"Resource unavailable."));
        }
        tx.execute("UPDATE installation_rotations SET pending_digest=NULL WHERE installation=?1",[id])?;
        tx.commit()?;
        Ok(())
    }).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn rotate(
    State(app): State<App>,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> Result<(StatusCode, Json<Value>)> {
    let owner = auth::writer(&app, &headers).await?.id;
    let token = format!("sroster_{}", auth::random());
    let digest = auth::digest(&token);
    let expires = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.query_row("SELECT id FROM sroster_installation WHERE id=?1 AND owner_id=?2 AND revoked_at IS NULL",
            params![id,owner], |_| Ok(()))?;
        let expires: Option<i64> = tx.query_row(
            "INSERT INTO installation_rotations(installation,pending_digest,expires) VALUES(?1,?2,unixepoch()+900)
             ON CONFLICT(installation) DO UPDATE SET pending_digest=excluded.pending_digest,expires=excluded.expires
             WHERE pending_digest IS NULL OR expires<=unixepoch() RETURNING expires",
            params![id,digest], |row| row.get(0)
        ).optional()?;
        let expires = expires.ok_or(ApiError(StatusCode::CONFLICT,"A replacement credential is already pending."))?;
        tx.commit()?;
        Ok(expires)
    }).await?;
    Ok((
        StatusCode::CREATED,
        Json(json!({"id":id,"token":token,"expires":expires})),
    ))
}

pub async fn cancel_rotation(
    State(app): State<App>,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> Result<StatusCode> {
    let owner = auth::writer(&app, &headers).await?.id;
    app.db(move |db| {
        if db.execute("UPDATE installation_rotations SET pending_digest=NULL WHERE installation=?1 AND pending_digest IS NOT NULL
            AND installation IN (SELECT id FROM sroster_installation WHERE owner_id=?2 AND revoked_at IS NULL)",params![id,owner])?==0 {
            return Err(ApiError(StatusCode::NOT_FOUND,"No pending rotation."));
        }
        Ok(())
    }).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub struct Publisher {
    pub id: i64,
    pub owner: i64,
    replacement: bool,
}

impl Publisher {
    pub fn for_report(db: &Connection, digest: &str, now: i64) -> Result<Self> {
        db.query_row("SELECT i.id,i.owner_id,i.credential_digest!=?1 FROM sroster_installation i
            LEFT JOIN installation_rotations r ON r.installation=i.id
            WHERE i.revoked_at IS NULL AND (i.credential_digest=?1 OR (r.pending_digest=?1 AND r.expires>?2))",
            params![digest,now],|r|Ok(Self{id:r.get(0)?,owner:r.get(1)?,replacement:r.get(2)?}))
            .optional()?.ok_or_else(auth::unauthenticated)
    }

    /// Activate only inside the transaction accepting this new character report.
    pub fn accept(&self, db: &Connection, digest: &str, now: i64) -> Result<()> {
        if self.replacement {
            db.execute(
                "UPDATE sroster_installation SET credential_digest=?1 WHERE id=?2",
                params![digest, self.id],
            )?;
            db.execute("UPDATE installation_rotations SET pending_digest=NULL,completed=?2 WHERE installation=?1",params![self.id,now])?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
