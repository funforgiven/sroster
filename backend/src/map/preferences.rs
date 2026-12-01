use crate::{
    auth,
    db::{ApiError, App, Result},
};
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::Deserialize;
use serde_json::{Value, json};

const LAYERS: &[&str] = &[
    "characters",
    "names",
    "training_radius",
    "party",
    "players",
    "monsters",
    "npcs",
    "drops",
];
const IDLE_CHOICES: &[u8] = &[5, 15, 30, 60];
const DEFAULT_IDLE_MINUTES: u8 = 15;

pub(super) fn selection(db: &Connection, player: i64) -> Result<Json<Value>> {
    let hidden = db
        .prepare("SELECT layer FROM hidden_map_layers WHERE player=?1 ORDER BY layer")?
        .query_map([player], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let minutes = db.query_row("SELECT minutes FROM map_idle_preferences WHERE player=?1", [player],
        |row| row.get::<_, u8>(0)).optional()?.unwrap_or(DEFAULT_IDLE_MINUTES);
    Ok(Json(json!({"layers":LAYERS,"hidden":hidden,"events":super::events::preferences(db,player)?,
        "idle":{"minutes":minutes,"choices":IDLE_CHOICES}})))
}

pub async fn get(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let user = auth::user(&app, &headers).await?;
    app.db(move |db| selection(db, user.id)).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setting {
    visible: bool,
}

pub async fn set(
    State(app): State<App>,
    Path(layer): Path<String>,
    headers: HeaderMap,
    Json(setting): Json<Setting>,
) -> Result<Json<Value>> {
    let user = auth::writer(&app, &headers).await?;
    if !LAYERS.contains(&layer.as_str()) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Unknown map layer."));
    }
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if setting.visible {
            tx.execute(
                "DELETE FROM hidden_map_layers WHERE player=?1 AND layer=?2",
                params![user.id, layer],
            )?;
        } else {
            tx.execute(
                "INSERT INTO hidden_map_layers(player,layer) VALUES(?1,?2) ON CONFLICT DO NOTHING",
                params![user.id, layer],
            )?;
        }
        let view = selection(&tx, user.id)?;
        tx.commit()?;
        Ok(view)
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IdleSetting {
    minutes: u8,
}

pub async fn set_idle(
    State(app): State<App>, headers: HeaderMap, Json(setting): Json<IdleSetting>,
) -> Result<Json<Value>> {
    let user = auth::writer(&app, &headers).await?;
    if !IDLE_CHOICES.contains(&setting.minutes) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Choose 5, 15, 30 or 60 minutes."));
    }
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute("INSERT INTO map_idle_preferences(player,minutes) VALUES(?1,?2)
            ON CONFLICT(player) DO UPDATE SET minutes=excluded.minutes", params![user.id, setting.minutes])?;
        let view = selection(&tx, user.id)?;
        tx.commit()?;
        Ok(view)
    }).await
}
