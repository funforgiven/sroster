use crate::{
    auth,
    db::{ApiError, App, Result},
    live::Change,
    roster::ONLINE_SECONDS,
    telemetry::{hex_revision, label},
};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::Deserialize;
use serde_json::{Value, json};

pub async fn list(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let owner = auth::user(&app, &headers).await?.id;
    app.db(move |db| snapshot(db, owner, chrono::Utc::now().timestamp()).map(Json)).await
}

fn rotation_reference(digest: &str) -> String {
    auth::digest(&format!("installation-rotation-reference:{digest}"))
}

pub(crate) fn snapshot(db: &Connection, owner: i64, now: i64) -> Result<Value> {
    let mut statement = db.prepare(
        "SELECT i.id,i.name,unixepoch(i.created_at),unixepoch(i.revoked_at),reports.last_report_at,
            CASE WHEN r.expires>?2 AND i.revoked_at IS NULL THEN r.pending_digest END,r.expires,r.completed
         FROM sroster_installation i
         LEFT JOIN installation_rotations r ON r.installation=i.id
         LEFT JOIN installation_reports reports ON reports.installation=i.id
         WHERE i.owner_id=?1 ORDER BY i.id",
    )?;
    let rows = statement.query_map(params![owner, now], |row| {
        let revoked_at: Option<i64> = row.get(3)?;
        let last_report_at: Option<i64> = row.get(4)?;
        let pending: Option<String> = row.get(5)?;
        let rotation_expires: Option<i64> = row.get(6)?;
        let status = match (revoked_at, last_report_at) {
            (Some(_), _) => "revoked",
            (None, None) => "awaiting_report",
            (None, Some(at)) if at >= now - ONLINE_SECONDS => "reporting",
            (None, Some(_)) => "stale",
        };
        Ok(json!({
            "id": row.get::<_, i64>(0)?, "name": row.get::<_, String>(1)?,
            "created_at": row.get::<_, i64>(2)?, "revoked_at": revoked_at, "last_report_at": last_report_at,
            "status": status, "rotation_expires": pending.as_ref().and(rotation_expires),
            "rotation_id": pending.as_deref().map(rotation_reference), "rotated_at": row.get::<_, Option<i64>>(7)?,
        }))
    })?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(json!({"installations": rows, "now": now}))
}

pub(crate) fn snapshot_due(previous: &Value, now: i64) -> bool {
    previous["installations"].as_array().is_some_and(|rows| rows.iter().any(|row| {
        row["rotation_expires"].as_i64().is_some_and(|end| end <= now)
            || (row["status"] == "reporting"
                && row["last_report_at"].as_i64().is_some_and(|at| at < now - ONLINE_SECONDS))
    }))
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
    let owner = auth::writer(&app, &headers).await?.id;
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
        db.execute("INSERT INTO sroster_installation (name,credential_digest,created_at,owner_id) VALUES (?1,?2,CURRENT_TIMESTAMP,?3)",params![name,hash,owner])?;
        Ok(db.last_insert_rowid())
    }).await?;
    let _ = app.view_changes.send(Change::Installations(owner));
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
    app.notify();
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
    let rotation_id = rotation_reference(&digest);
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
    let _ = app.view_changes.send(Change::Installations(owner));
    Ok((
        StatusCode::CREATED,
        Json(json!({"id":id,"token":token,"expires":expires,"rotation_id":rotation_id})),
    ))
}

#[derive(Deserialize)]
pub struct CancelRotation {
    rotation_id: Option<String>,
}

pub async fn cancel_rotation(
    State(app): State<App>,
    Path(id): Path<i64>,
    headers: HeaderMap,
    Query(confirmation): Query<CancelRotation>,
) -> Result<StatusCode> {
    let owner = auth::writer(&app, &headers).await?.id;
    if confirmation.rotation_id.as_deref().is_some_and(|reference| !hex_revision(reference)) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Installation rotation changed."));
    }
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let pending: Option<String> = tx.query_row(
            "SELECT r.pending_digest FROM installation_rotations r JOIN sroster_installation i ON i.id=r.installation
             WHERE i.id=?1 AND i.owner_id=?2 AND i.revoked_at IS NULL AND r.pending_digest IS NOT NULL",
            params![id, owner], |row| row.get(0),
        ).optional()?;
        let Some(pending) = pending else {
            return Err(ApiError(StatusCode::NOT_FOUND, "No pending rotation."));
        };
        if confirmation.rotation_id.is_some_and(|reference| reference != rotation_reference(&pending)) {
            return Err(ApiError(StatusCode::CONFLICT, "Installation rotation changed."));
        }
        tx.execute("UPDATE installation_rotations SET pending_digest=NULL WHERE installation=?1", [id])?;
        tx.commit()?;
        Ok(())
    }).await?;
    let _ = app.view_changes.send(Change::Installations(owner));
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

    pub(crate) fn is_replacement(&self) -> bool {
        self.replacement
    }

    /// Record progress and activate a replacement inside the accepted report transaction.
    pub fn accept(&self, db: &Connection, digest: &str, now: i64) -> Result<()> {
        db.execute(
            "INSERT INTO installation_reports(installation,last_report_at) VALUES(?1,?2)
             ON CONFLICT(installation) DO UPDATE SET last_report_at=max(last_report_at,excluded.last_report_at)",
            params![self.id, now],
        )?;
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
