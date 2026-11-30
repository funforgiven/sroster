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
use rusqlite::params;
use serde::Deserialize;
use serde_json::{Value, json};

pub async fn list(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let u = auth::user(&app, &headers).await?;
    Ok(Json(app.db(move|db|{
        let mut s=db.prepare("SELECT id,name,unixepoch(created_at),unixepoch(revoked_at) FROM sroster_installation WHERE owner_id=?1 ORDER BY id")?;
        let rows=s.query_map([u.id],|r|Ok(json!({"id":r.get::<_,i64>(0)?,"name":r.get::<_,String>(1)?,"created_at":r.get::<_,i64>(2)?,"revoked_at":r.get::<_,Option<i64>>(3)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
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
        if db.execute("UPDATE sroster_installation SET revoked_at=coalesce(revoked_at,CURRENT_TIMESTAMP) WHERE id=?1 AND owner_id=?2",params![id,u.id])?==0{
            return Err(ApiError(StatusCode::NOT_FOUND,"Resource unavailable."));
        } Ok(())
    }).await?;
    Ok(StatusCode::NO_CONTENT)
}
