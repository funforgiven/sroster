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

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Components {
    pub picked_up: bool,
    pub stall_sales: bool,
    pub exchange: bool,
    pub town_sales: bool,
    pub town_spend: bool,
    pub other: bool,
}

impl Default for Components {
    fn default() -> Self {
        Self { picked_up: true, stall_sales: true, exchange: true, town_sales: true, town_spend: true, other: true }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ComponentUpdate {
    picked_up: Option<bool>,
    stall_sales: Option<bool>,
    exchange: Option<bool>,
    town_sales: Option<bool>,
    town_spend: Option<bool>,
    other: Option<bool>,
}

impl ComponentUpdate {
    fn apply(self, saved: Components) -> Components {
        Components {
            picked_up: self.picked_up.unwrap_or(saved.picked_up),
            stall_sales: self.stall_sales.unwrap_or(saved.stall_sales),
            exchange: self.exchange.unwrap_or(saved.exchange),
            town_sales: self.town_sales.unwrap_or(saved.town_sales),
            town_spend: self.town_spend.unwrap_or(saved.town_spend),
            other: self.other.unwrap_or(saved.other),
        }
    }
}

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Preferences {
    revision: i64,
    pub(super) aggregation: Aggregation,
    pub(super) excluded: Vec<i64>,
    pub(super) components: Components,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Update {
    revision: i64,
    aggregation: Aggregation,
    excluded: Vec<i64>,
    components: Option<ComponentUpdate>,
}

pub(super) fn load(db: &Connection, viewer: i64) -> Result<Preferences> {
    let saved = db
        .query_row(
            "SELECT json_object('revision',revision,'aggregation',aggregation,
                     'excluded',json(excluded),'components',json(components))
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
    app.db(move |db| {
        let tx = db.transaction()?;
        snapshot(&tx, viewer).map(Json)
    }).await
}

pub(crate) fn snapshot(db: &Connection, viewer: i64) -> Result<Value> {
    let mut prefs = load(db, viewer)?;
    let mut query = db.prepare(&format!(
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
}

pub async fn save(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<Update>,
) -> Result<Json<Preferences>> {
    let viewer = auth::writer(&app, &headers).await?.id;
    let excluded: BTreeSet<_> = input.excluded.iter().copied().collect();
    if excluded.len() != input.excluded.len() {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Repeated character."));
    }
    let saved = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let previous = load(&tx, viewer)?;
        if previous.revision != input.revision {
            return Err(ApiError(StatusCode::CONFLICT, "Gold preferences changed in another session. Reload to edit."));
        }
        if !excluded.is_empty() {
            let visible = accessible(&tx, viewer)?;
            if !excluded.iter().all(|id| visible.contains(id)) {
                return Err(ApiError(StatusCode::NOT_FOUND, "Character unavailable."));
            }
        }
        let saved = Preferences {
            revision: input.revision + 1,
            aggregation: input.aggregation,
            excluded: excluded.into_iter().collect(),
            components: input.components.map_or(previous.components, |values| values.apply(previous.components)),
        };
        tx.execute(
            "INSERT INTO gold_preferences(player,revision,aggregation,excluded,components) VALUES(?1,?2,?3,?4,?5)
             ON CONFLICT(player) DO UPDATE SET revision=excluded.revision,aggregation=excluded.aggregation,
             excluded=excluded.excluded,components=excluded.components",
            params![viewer, saved.revision, json!(saved.aggregation).as_str(),
                json!(saved.excluded).to_string(), json!(saved.components).to_string()],
        )?;
        tx.commit()?;
        Ok(saved)
    }).await?;
    let _ = app.view_changes.send(crate::live::Change::GoldHistorySettings(viewer));
    Ok(Json(saved))
}
