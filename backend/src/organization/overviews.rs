use axum::{Json, extract::State, http::{HeaderMap, StatusCode}};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

use super::{accessible, gallery::{self, Device, Surface}, repeated};
use super::layouts::grid::{Board, COLUMNS, Cell, Mode, PlacementPreview};
use crate::{auth, db::{ApiError, App, Result}, telemetry::label};

#[derive(Clone, Copy, Eq, Hash, Ord, PartialEq, PartialOrd, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Card {
    Now, Map, Pace, Drops, Deaths, Controls, Supplies, Training, Party, Stall, Pets, Details, Console,
    SpPerHour, JobXpPerHour, XpGained, SpGained, JobXpGained, KillCount, LootCount, InGameTime,
}

const CARDS: [Card; 13] = [
    Card::Now, Card::Map, Card::Pace, Card::Drops, Card::Deaths, Card::Controls,
    Card::Supplies, Card::Training, Card::Party, Card::Stall, Card::Pets, Card::Details, Card::Console,
];

const METRICS: [(Card, &str); 8] = [
    (Card::SpPerHour, "sp_per_hour"), (Card::JobXpPerHour, "job_xp_per_hour"),
    (Card::XpGained, "xp_gained"), (Card::SpGained, "sp_gained"),
    (Card::JobXpGained, "job_xp_gained"), (Card::KillCount, "kill_count"),
    (Card::LootCount, "loot_count"), (Card::InGameTime, "in_game_time"),
];
const LIVE_NOW: &[&str] = &["hp_vitals", "mp_vitals", "xp_percent", "gold", "job"];
const NOW: &[&str] = &[
    "hp_vitals", "mp_vitals", "xp_percent", "gold", "job",
    "hp", "hp_max", "mp", "mp_max", "dead", "xp", "max_xp", "xp_rate", "sp",
];
const LIVE_PACE: &[&str] = &[
    "xp_percent_per_hour", "level_eta_seconds", "gold_per_hour", "kills_per_hour",
    "botting_seconds", "session_deaths", "gold_today",
];
const ADDED_PACE: &[&str] = &[
    "xp_percent_per_hour", "level_eta_seconds", "botting_seconds", "session_deaths", "gold_today",
];
const PACE: &[&str] = &[
    "xp_percent_per_hour", "level_eta_seconds", "gold_per_hour", "kills_per_hour",
    "botting_seconds", "session_deaths", "gold_today", "xp_per_hour", "sp_per_hour",
];

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Devices<T> { computer: T, phone: T }

impl<T> Devices<T> {
    fn get(&self, device: Device) -> &T {
        match device { Device::Computer => &self.computer, Device::Phone => &self.phone }
    }

    fn get_mut(&mut self, device: Device) -> &mut T {
        match device { Device::Computer => &mut self.computer, Device::Phone => &mut self.phone }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Tile { kind: String, visible: bool }

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Block {
    kind: Card,
    width: u8,
    visible: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tiles: Option<Vec<Tile>>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct PublishedBoard {
    blocks: Vec<Block>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    grid: Option<Board<Card>>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Layout {
    id: Uuid,
    name: String,
    devices: Devices<Vec<Block>>,
    #[serde(default)]
    grid: Option<Devices<Board<Card>>>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Override { character_id: i64, device: Device, layout: Option<Uuid> }

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Placement { layout: Uuid, device: Device, kind: Card }

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    revision: u32,
    defaults: Devices<Option<Uuid>>,
    layouts: Vec<Layout>,
    overrides: Vec<Override>,
    #[serde(default, skip_serializing)]
    placement: Option<Placement>,
}

fn invalid() -> ApiError { ApiError(StatusCode::BAD_REQUEST, "Invalid Overview layouts or selection.") }

fn base_tiles(card: Card) -> Option<&'static [&'static str]> {
    match card {
        Card::Now => Some(NOW),
        Card::Pace => Some(PACE),
        _ => None,
    }
}

fn default_tiles(card: Card) -> Option<Vec<Tile>> {
    let visible = match card {
        Card::Now => LIVE_NOW,
        Card::Pace => LIVE_PACE,
        _ => return None,
    };
    base_tiles(card).map(|tiles| tiles.iter().map(|kind| Tile {
        kind: (*kind).into(),
        visible: visible.contains(kind),
    }).collect())
}

fn block(kind: Card, device: Device, visible: bool) -> Block {
    Block {
        kind, visible,
        width: if device == Device::Phone || matches!(kind, Card::Map | Card::Console) { 2 } else { 1 },
        tiles: default_tiles(kind),
    }
}

fn extra_blocks(device: Device) -> impl Iterator<Item=Block> {
    METRICS.into_iter().map(move |(kind, _)| block(kind, device, false))
}

fn preset() -> Devices<Vec<Block>> {
    let board = |device| CARDS.into_iter().map(|kind| block(kind, device, true)).chain(extra_blocks(device)).collect();
    Devices { computer: board(Device::Computer), phone: board(Device::Phone) }
}

fn seed_grid(blocks: &[Block], device: Device) -> Board<Card> {
    let (mut x, mut y) = (0, 0);
    let height = 8;
    let blocks = blocks.iter().map(|block| {
        let width = if device == Device::Phone { COLUMNS } else { u16::from(block.width) * (COLUMNS / 2) };
        if x + width > COLUMNS {
            x = 0;
            y += height;
        }
        let cell = Cell { kind: block.kind, x, y, width, height, visible: block.visible };
        x += width;
        cell
    }).collect();
    Board { mode: Mode::Simple, blocks }
}

fn seed_grids(devices: &Devices<Vec<Block>>) -> Devices<Board<Card>> {
    Devices {
        computer: seed_grid(&devices.computer, Device::Computer),
        phone: seed_grid(&devices.phone, Device::Phone),
    }
}

fn settle_grid(grid: &mut Board<Card>, blocks: &[Block], anchor: Option<Card>) -> Result<()> {
    for cell in &mut grid.blocks {
        cell.visible = blocks.iter().find(|block| block.kind == cell.kind).ok_or_else(invalid)?.visible;
    }
    grid.settle(blocks.len(), anchor).map_err(|_| invalid())
}

fn normalize_board(blocks: &mut Vec<Block>, device: Device) -> Result<()> {
    if blocks.len() == CARDS.len()
        && blocks.iter().all(|block| CARDS.contains(&block.kind) && block.tiles.is_none())
        && !repeated(blocks.iter().map(|block| block.kind))
    {
        for block in blocks.iter_mut() {
            block.tiles = default_tiles(block.kind);
        }
        blocks.extend(extra_blocks(device));
    }
    if blocks.len() != CARDS.len() + METRICS.len() || repeated(blocks.iter().map(|block| block.kind))
        || blocks.iter().any(|block| !(1..=2).contains(&block.width)) {
        return Err(invalid());
    }
    let mut placed = std::collections::HashSet::new();
    for block in blocks.iter_mut() {
        match (base_tiles(block.kind), &mut block.tiles) {
            (Some(base), Some(tiles)) => {
                let added = match block.kind {
                    Card::Now => LIVE_NOW,
                    Card::Pace => ADDED_PACE,
                    _ => &[],
                };
                for kind in added {
                    if !tiles.iter().any(|tile| tile.kind == *kind) {
                        tiles.push(Tile { kind: (*kind).into(), visible: false });
                    }
                }
                if repeated(tiles.iter().map(|tile| tile.kind.as_str()))
                    || !base.iter().all(|kind| *kind == "sp_per_hour" || tiles.iter().any(|tile| tile.kind.as_str() == *kind)) {
                    return Err(invalid());
                }
                for tile in tiles {
                    if let Some((kind, _)) = METRICS.iter().find(|(_, name)| *name == tile.kind.as_str()) {
                        if !placed.insert(*kind) { return Err(invalid()); }
                    } else if !base.contains(&tile.kind.as_str()) {
                        return Err(invalid());
                    }
                }
            }
            (None, None) => (),
            _ => return Err(invalid()),
        }
    }
    if blocks.iter().any(|block| block.visible && placed.contains(&block.kind)) {
        return Err(invalid());
    }
    Ok(())
}

fn response(db: &Connection, viewer: i64, settings: &Settings) -> Result<Value> {
    let devices = preset();
    let grid = seed_grids(&devices);
    Ok(json!({"settings":settings,"preset":{"name":"As it comes","devices":devices,"grid":grid},
        "adoptions":gallery::adoptions(db,viewer,Surface::Overview)?,
    }))
}

fn normalize_layout(layout: &mut Layout, old: Option<&Layout>, placement: Option<&Placement>) -> Result<()> {
    for device in [Device::Computer, Device::Phone] {
        normalize_board(layout.devices.get_mut(device), device)?;
    }
    let devices = &layout.devices;
    let grid = layout.grid.get_or_insert_with(|| old.and_then(|layout| layout.grid.clone())
        .unwrap_or_else(|| seed_grids(devices)));
    for device in [Device::Computer, Device::Phone] {
        let anchor = placement.filter(|p| p.device == device).map(|p| p.kind);
        settle_grid(grid.get_mut(device), devices.get(device), anchor)?;
    }
    Ok(())
}

fn load(db: &Connection, viewer: i64) -> Result<Settings> {
    let stored: Option<String> = db.query_row(
        "SELECT settings FROM overview_layouts WHERE player=?1", [viewer], |r| r.get(0),
    ).optional()?;
    let unavailable = || ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Overview layouts unavailable.");
    let Some(raw) = stored else { return Ok(Settings::default()); };
    let mut settings: Settings = serde_json::from_str(&raw).map_err(|_| unavailable())?;
    for layout in &mut settings.layouts {
        normalize_layout(layout, None, None).map_err(|_| unavailable())?;
    }
    Ok(settings)
}

impl Settings {
    fn publication_board(&self, source: Uuid, device: Device) -> Option<Value> {
        let layout = self.layouts.iter().find(|layout| layout.id == source)?;
        let blocks = layout.devices.get(device);
        let grid = layout.grid.as_ref().map(|grid| grid.get(device)).filter(|grid| grid.mode == Mode::Advanced);
        Some(match grid {
            Some(grid) => json!({"blocks":blocks,"grid":grid}),
            None => json!({"blocks":blocks}),
        })
    }

    fn validate(&mut self, old: &Self) -> Result<()> {
        let references = [self.defaults.computer, self.defaults.phone].into_iter()
            .chain(self.overrides.iter().map(|pick| pick.layout)).flatten();
        if repeated(self.layouts.iter().map(|layout| layout.id))
            || repeated(self.overrides.iter().map(|pick| (pick.character_id, pick.device)))
            || self.placement.as_ref().is_some_and(|p| !self.layouts.iter().any(|layout| layout.id == p.layout))
            || !references.into_iter().all(|id| self.layouts.iter().any(|layout| layout.id == id))
        {
            return Err(invalid());
        }
        for layout in &mut self.layouts {
            layout.name = layout.name.trim().to_owned();
            if !label(&layout.name, 80) { return Err(invalid()); }
            let previous = old.layouts.iter().find(|existing| existing.id == layout.id);
            let placement = self.placement.as_ref().filter(|p| p.layout == layout.id);
            normalize_layout(layout, previous, placement)?;
        }
        Ok(())
    }
}

fn store(db: &Connection, viewer: i64, settings: &Settings) -> Result<()> {
    db.execute(
        "INSERT INTO overview_layouts(player,settings) VALUES(?1,?2)
         ON CONFLICT(player) DO UPDATE SET settings=excluded.settings",
        params![viewer,json!(settings).to_string()],
    )?;
    Ok(())
}

pub(super) fn publication_board(db: &Connection, viewer: i64, source: Uuid, device: Device) -> Result<Option<Value>> {
    Ok(load(db, viewer)?.publication_board(source, device))
}

pub(super) fn normalize_publication_board(raw: &str, device: Device) -> Result<Value> {
    let mut board: PublishedBoard = serde_json::from_str(raw).map_err(|_| invalid())?;
    normalize_board(&mut board.blocks, device)?;
    if let Some(grid) = &mut board.grid {
        settle_grid(grid, &board.blocks, None)?;
        if grid.mode == Mode::Simple { board.grid = None; }
    }
    Ok(json!(board))
}

pub(super) fn clear_default(db: &Connection, viewer: i64, device: Device) -> Result<()> {
    let mut settings = load(db, viewer)?;
    if settings.defaults.get(device).is_none() { return Ok(()); }
    match device { Device::Computer => settings.defaults.computer = None, Device::Phone => settings.defaults.phone = None }
    settings.revision = settings.revision.checked_add(1).ok_or_else(invalid)?;
    store(db, viewer, &settings)
}

pub async fn get(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    app.db(move |db| {
        let tx = db.transaction()?;
        snapshot(&tx, viewer).map(Json)
    }).await
}

pub(super) fn snapshot(db: &Connection, viewer: i64) -> Result<Value> {
    let mut settings = load(db, viewer)?;
    if !settings.overrides.is_empty() {
        let visible = accessible(db, viewer)?;
        settings.overrides.retain(|pick| visible.contains(&pick.character_id));
    }
    response(db, viewer, &settings)
}

pub(crate) async fn preview(
    State(app): State<App>, headers: HeaderMap, Json(placement): Json<PlacementPreview<Card>>,
) -> Result<Json<Value>> {
    let viewer = auth::writer(&app, &headers).await?.id;
    app.db(move |db| {
        let mut settings = load(db, viewer)?;
        if settings.revision != placement.revision {
            return Err(ApiError(StatusCode::CONFLICT, "Overview layouts changed in another session. Reload the latest layouts."));
        }
        let layout = settings.layouts.iter_mut().find(|layout| layout.id == placement.layout)
            .ok_or(ApiError(StatusCode::NOT_FOUND, "Layout unavailable."))?;
        let devices = &layout.devices;
        let board = layout.grid.get_or_insert_with(|| seed_grids(devices)).get_mut(placement.device);
        board.preview(&placement, devices.get(placement.device).len()).map_err(|_| invalid())?;
        Ok(Json(json!(board)))
    }).await
}

pub async fn save(State(app): State<App>, headers: HeaderMap, Json(mut settings): Json<Settings>) -> Result<Json<Value>> {
    let viewer = auth::writer(&app, &headers).await?.id;
    let (response, publications, removed_use) = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let old = load(&tx, viewer)?;
        if old.revision != settings.revision {
            return Err(ApiError(StatusCode::CONFLICT, "Overview layouts changed in another session. Reload to edit."));
        }
        settings.validate(&old)?;
        if !settings.overrides.is_empty() {
            let visible = accessible(&tx, viewer)?;
            if settings.overrides.iter().any(|pick| !visible.contains(&pick.character_id)) {
                return Err(ApiError(StatusCode::NOT_FOUND, "Character unavailable."));
            }
        }
        settings.revision = settings.revision.checked_add(1).ok_or_else(invalid)?;
        store(&tx, viewer, &settings)?;
        let mut removed_use = false;
        for device in [Device::Computer, Device::Phone] {
            if old.defaults.get(device) != settings.defaults.get(device) {
                removed_use |= gallery::clear_use(&tx, viewer, Surface::Overview, device)?;
            }
        }
        let publications = gallery::refresh_sources(&tx, viewer, Surface::Overview, |source, device| settings.publication_board(source, device))?;
        let response = response(&tx, viewer, &settings)?;
        tx.commit()?;
        Ok((response, publications, removed_use))
    }).await?;
    gallery::notify_save(&app, viewer, Surface::Overview, publications, removed_use);
    Ok(Json(response))
}

#[cfg(test)]
mod tests;
