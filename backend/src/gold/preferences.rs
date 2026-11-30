use std::collections::BTreeSet;

use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    auth,
    db::{ApiError, App, Result},
    organization::accessible,
    roster::VISIBLE,
};

#[derive(Clone, Copy, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Aggregation {
    #[default]
    Summed,
    ByGroup,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Preferences {
    revision: i64,
    pub(super) aggregation: Aggregation,
    pub(super) excluded: Vec<i64>,
}

pub(super) fn load(db: &Connection, viewer: i64) -> Result<Preferences> {
    let saved = db
        .query_row(
            "SELECT json_object('revision',revision,'aggregation',aggregation,'excluded',json(excluded))
             FROM gold_preferences WHERE player=?1",
            [viewer],
            |r| r.get::<_, String>(0),
        )
        .optional()?;
    saved.map_or_else(
        || Ok(Preferences::default()),
        |raw| {
            serde_json::from_str(&raw).map_err(|_| {
                ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Gold preferences unavailable.")
            })
        },
    )
}

pub async fn get(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    Ok(Json(app.db(move |db| {
        let tx = db.transaction()?;
        let mut prefs = load(&tx, viewer)?;
        let mut query = tx.prepare(&format!(
            "SELECT c.id,c.name,c.server FROM sroster_character c WHERE {VISIBLE} ORDER BY c.server,c.name,c.id"
        ))?;
        let characters = query.query_map([viewer], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
        })?.collect::<rusqlite::Result<Vec<_>>>()?;
        let visible: BTreeSet<_> = characters.iter().map(|row| row.0).collect();
        prefs.excluded.retain(|id| visible.contains(id));
        let mut view = json!(prefs);
        view["characters"] = json!(characters.into_iter().map(|(id, name, server)| {
            json!({"id":id,"name":name,"server":server})
        }).collect::<Vec<_>>());
        Ok(view)
    }).await?))
}

pub async fn save(
    State(app): State<App>,
    headers: HeaderMap,
    Json(mut input): Json<Preferences>,
) -> Result<Json<Preferences>> {
    let viewer = auth::writer(&app, &headers).await?.id;
    let excluded: BTreeSet<_> = input.excluded.iter().copied().collect();
    if excluded.len() != input.excluded.len() {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Repeated character."));
    }
    Ok(Json(app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if load(&tx, viewer)?.revision != input.revision {
            return Err(ApiError(StatusCode::CONFLICT, "Gold preferences changed in another session. Reload to edit."));
        }
        if !excluded.is_empty() {
            let visible = accessible(&tx, viewer)?;
            if !excluded.iter().all(|id| visible.contains(id)) {
                return Err(ApiError(StatusCode::NOT_FOUND, "Character unavailable."));
            }
        }
        input.revision += 1;
        input.excluded = excluded.into_iter().collect();
        tx.execute(
            "INSERT INTO gold_preferences(player,revision,aggregation,excluded) VALUES(?1,?2,?3,?4)
             ON CONFLICT(player) DO UPDATE SET revision=excluded.revision,aggregation=excluded.aggregation,excluded=excluded.excluded",
            params![viewer, input.revision, json!(input.aggregation).as_str(), json!(input.excluded).to_string()],
        )?;
        tx.commit()?;
        Ok(input)
    }).await?))
}
