use crate::{
    auth,
    db::{ApiError, App, Result},
};
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, params};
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

pub(super) fn selection(db: &Connection, player: i64) -> Result<Json<Value>> {
    let hidden = db
        .prepare("SELECT layer FROM hidden_map_layers WHERE player=?1 ORDER BY layer")?
        .query_map([player], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(Json(json!({"layers":LAYERS,"hidden":hidden,"events":super::events::preferences(db,player)?})))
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
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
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
