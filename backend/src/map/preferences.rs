use crate::{
    auth,
    db::{ApiError, App, Result},
    live::Change,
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

pub(crate) fn snapshot(db: &Connection, player: i64) -> Result<Value> {
    let hidden = db
        .prepare("SELECT layer FROM hidden_map_layers WHERE player=?1 ORDER BY layer")?
        .query_map([player], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let minutes = db.query_row("SELECT minutes FROM map_idle_preferences WHERE player=?1", [player],
        |row| row.get::<_, u8>(0)).optional()?.unwrap_or(DEFAULT_IDLE_MINUTES);
    Ok(json!({"layers":LAYERS,"hidden":hidden,"events":super::events::preferences(db,player)?,
        "idle":{"minutes":minutes,"choices":IDLE_CHOICES}}))
}

pub async fn get(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let user = auth::user(&app, &headers).await?;
    app.db(move |db| {
        let tx = db.transaction()?;
        snapshot(&tx, user.id).map(Json)
    }).await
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
    let player = auth::writer(&app, &headers).await?.id;
    if !LAYERS.contains(&layer.as_str()) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Unknown map layer."));
    }
    let view = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if setting.visible {
            tx.execute(
                "DELETE FROM hidden_map_layers WHERE player=?1 AND layer=?2",
                params![player, layer],
            )?;
        } else {
            tx.execute(
                "INSERT INTO hidden_map_layers(player,layer) VALUES(?1,?2) ON CONFLICT DO NOTHING",
                params![player, layer],
            )?;
        }
        let view = snapshot(&tx, player)?;
        tx.commit()?;
        Ok(view)
    })
    .await?;
    let _ = app.view_changes.send(Change::MapPreferences(player));
    Ok(Json(view))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IdleSetting {
    minutes: u8,
}

pub async fn set_idle(
    State(app): State<App>, headers: HeaderMap, Json(setting): Json<IdleSetting>,
) -> Result<Json<Value>> {
    let player = auth::writer(&app, &headers).await?.id;
    if !IDLE_CHOICES.contains(&setting.minutes) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Choose 5, 15, 30 or 60 minutes."));
    }
    let view = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute("INSERT INTO map_idle_preferences(player,minutes) VALUES(?1,?2)
            ON CONFLICT(player) DO UPDATE SET minutes=excluded.minutes", params![player, setting.minutes])?;
        let view = snapshot(&tx, player)?;
        tx.commit()?;
        Ok(view)
    }).await?;
    let _ = app.view_changes.send(Change::MapPreferences(player));
    Ok(Json(view))
}
