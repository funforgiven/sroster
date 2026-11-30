use axum::{Json, extract::State, http::{HeaderMap, StatusCode}};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

use super::{accessible, repeated};
use crate::{auth, db::{ApiError, App, Result}, telemetry::label};

#[derive(Clone, Copy, Eq, Hash, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Card {
    Now, Map, Pace, Drops, Deaths, Controls, Supplies, Training, Party, Stall, Pets, Details, Console,
}

const CARDS: [Card; 13] = [
    Card::Now, Card::Map, Card::Pace, Card::Drops, Card::Deaths, Card::Controls,
    Card::Supplies, Card::Training, Card::Party, Card::Stall, Card::Pets, Card::Details, Card::Console,
];

#[derive(Clone, Copy, Eq, Hash, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Device { Computer, Phone }

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Devices<T> { computer: T, phone: T }

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Block { kind: Card, width: u8, visible: bool }

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Layout { id: Uuid, name: String, devices: Devices<Vec<Block>> }

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Override { character_id: i64, device: Device, layout: Option<Uuid> }

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    revision: u32,
    defaults: Devices<Option<Uuid>>,
    layouts: Vec<Layout>,
    overrides: Vec<Override>,
}

fn invalid() -> ApiError { ApiError(StatusCode::BAD_REQUEST, "Invalid Overview layouts or selection.") }

fn preset() -> Devices<Vec<Block>> {
    let board = |phone| CARDS.into_iter().map(|kind| Block {
        kind,
        width: if phone || matches!(kind, Card::Map | Card::Console) { 2 } else { 1 },
        visible: true,
    }).collect();
    Devices { computer: board(false), phone: board(true) }
}

fn response(settings: Settings) -> Json<Value> {
    Json(json!({"settings":settings,"preset":{"name":"As it comes","devices":preset()}}))
}

fn load(db: &Connection, viewer: i64) -> Result<Settings> {
    let stored: Option<String> = db.query_row(
        "SELECT settings FROM overview_layouts WHERE player=?1", [viewer], |r| r.get(0),
    ).optional()?;
    stored.map_or_else(|| Ok(Settings::default()), |raw| {
        serde_json::from_str(&raw).map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Overview layouts unavailable."))
    })
}

impl Settings {
    fn validate(&mut self) -> Result<()> {
        let references = [self.defaults.computer, self.defaults.phone].into_iter()
            .chain(self.overrides.iter().map(|pick| pick.layout)).flatten();
        if repeated(self.layouts.iter().map(|layout| layout.id))
            || repeated(self.overrides.iter().map(|pick| (pick.character_id, pick.device)))
            || !references.into_iter().all(|id| self.layouts.iter().any(|layout| layout.id == id))
        {
            return Err(invalid());
        }
        for layout in &mut self.layouts {
            layout.name = layout.name.trim().to_owned();
            if !label(&layout.name, 80) { return Err(invalid()); }
            for blocks in [&layout.devices.computer, &layout.devices.phone] {
                if blocks.len() != CARDS.len() || repeated(blocks.iter().map(|b| b.kind))
                    || blocks.iter().any(|b| !(1..=2).contains(&b.width)) {
                    return Err(invalid());
                }
            }
        }
        Ok(())
    }
}

pub async fn get(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    app.db(move |db| {
        let tx = db.transaction()?;
        let mut settings = load(&tx, viewer)?;
        if !settings.overrides.is_empty() {
            let visible = accessible(&tx, viewer)?;
            settings.overrides.retain(|pick| visible.contains(&pick.character_id));
        }
        Ok(response(settings))
    }).await
}

pub async fn save(State(app): State<App>, headers: HeaderMap, Json(mut settings): Json<Settings>) -> Result<Json<Value>> {
    let viewer = auth::writer(&app, &headers).await?.id;
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if load(&tx, viewer)?.revision != settings.revision {
            return Err(ApiError(StatusCode::CONFLICT, "Overview layouts changed in another session. Reload to edit."));
        }
        settings.validate()?;
        if !settings.overrides.is_empty() {
            let visible = accessible(&tx, viewer)?;
            if settings.overrides.iter().any(|pick| !visible.contains(&pick.character_id)) {
                return Err(ApiError(StatusCode::NOT_FOUND, "Character unavailable."));
            }
        }
        settings.revision = settings.revision.checked_add(1).ok_or_else(invalid)?;
        tx.execute(
            "INSERT INTO overview_layouts(player,settings) VALUES(?1,?2)
             ON CONFLICT(player) DO UPDATE SET settings=excluded.settings",
            params![viewer,json!(&settings).to_string()],
        )?;
        tx.commit()?;
        Ok(response(settings))
    }).await
}

#[cfg(test)]
mod tests;
