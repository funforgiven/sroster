pub(super) mod grid;

use super::{gallery::{self, Device, Surface}, repeated};
use crate::{
    auth,
    db::{ApiError, App, Result},
    telemetry::label,
};
use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
};
use grid::{Grids, Placement, PlacementPreview};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Kind {
    Today,
    Characters,
    Live,
    Console,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Block {
    kind: Kind,
    width: u8,
    visible: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Devices {
    computer: Vec<Block>,
    phone: Vec<Block>,
}

impl Default for Devices {
    fn default() -> Self {
        let computer: Vec<_> = [Kind::Today, Kind::Characters, Kind::Live, Kind::Console]
            .into_iter()
            .map(|kind| Block {
                kind,
                visible: true,
                width: if kind == Kind::Live { 1 } else { 2 },
            })
            .collect();
        let phone = [Kind::Characters, Kind::Today, Kind::Live, Kind::Console]
            .into_iter()
            .map(|kind| Block { kind, width: 2, visible: true })
            .collect();
        Self { computer, phone }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Layout {
    id: Uuid,
    name: String,
    devices: Devices,
    #[serde(default)]
    grid: Option<Grids>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    revision: u32,
    selected: Option<Uuid>,
    #[serde(default)]
    defaults: Option<Defaults>,
    #[serde(default)]
    live_hidden: Option<LiveHidden>,
    layouts: Vec<Layout>,
    #[serde(default, skip_serializing)]
    placement: Option<Placement>,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LiveHidden {
    computer: bool,
    phone: bool,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Defaults {
    computer: Option<Uuid>,
    phone: Option<Uuid>,
}

impl Defaults {
    fn shared(selected: Option<Uuid>) -> Self {
        Self { computer: selected, phone: selected }
    }

    fn device(&self, device: Device) -> Option<Uuid> {
        match device { Device::Computer => self.computer, Device::Phone => self.phone }
    }
}

fn invalid() -> ApiError {
    ApiError(
        StatusCode::BAD_REQUEST,
        "Invalid layout name, selection or blocks.",
    )
}

impl Settings {
    fn device_defaults(&self) -> Defaults {
        self.defaults.unwrap_or_else(|| Defaults::shared(self.selected))
    }

    fn validate(&mut self, old: &Self) -> Result<()> {
        let exists = |id| self.layouts.iter().any(|layout| layout.id == id);
        let defaults = self.defaults.unwrap_or_else(|| {
            if self.selected != old.selected {
                Defaults::shared(self.selected)
            } else {
                let prior = old.device_defaults();
                Defaults { computer: prior.computer, phone: prior.phone.filter(|id| exists(*id)) }
            }
        });
        if self
            .placement
            .as_ref()
            .is_some_and(|p| !exists(p.layout))
            || repeated(self.layouts.iter().map(|l| l.id))
            || [defaults.computer, defaults.phone].into_iter().flatten().any(|id| !exists(id))
        {
            return Err(invalid());
        }
        self.selected = defaults.computer;
        self.defaults = Some(defaults);
        self.live_hidden = Some(self.live_hidden.or(old.live_hidden).unwrap_or_default());
        for layout in &mut self.layouts {
            layout.name = layout.name.trim().to_string();
            if !label(&layout.name, 80) {
                return Err(invalid());
            }
            let grid = layout.grid.get_or_insert_with(|| {
                old.layouts
                    .iter()
                    .find(|l| l.id == layout.id)
                    .and_then(|l| l.grid.clone())
                    .unwrap_or_default()
            });
            grid.validate(self.placement.as_ref().filter(|p| p.layout == layout.id))?;
            for blocks in [&layout.devices.computer, &layout.devices.phone] {
                if blocks.len() != 4
                    || repeated(blocks.iter().map(|b| b.kind))
                    || blocks.iter().any(|b| !(1..=2).contains(&b.width))
                {
                    return Err(invalid());
                }
            }
        }
        Ok(())
    }
    fn publication_board(&self, source: Uuid, device: Device) -> Option<Value> {
        let layout = self.layouts.iter().find(|layout| layout.id == source)?;
        let phone = device == Device::Phone;
        let blocks = if phone { &layout.devices.phone } else { &layout.devices.computer };
        let grid = layout.grid.as_ref()?.publication_board(phone);
        Some(json!({"blocks":blocks,"grid":grid}))
    }

    fn response(&self, db: &Connection, player: i64) -> Result<Value> {
        Ok(json!({
            "settings":self,"preset":{"name":"As it comes","devices":Devices::default(),"grid":Grids::default()},
            "adoptions":gallery::adoptions(db,player,Surface::Roster)?,
        }))
    }
}

fn read(db: &Connection, player: i64) -> Result<Settings> {
    let stored: Option<String> = db
        .query_row(
            "SELECT settings FROM dashboard_layouts WHERE player=?1",
            [player],
            |row| row.get(0),
        )
        .optional()?;
    let Some(stored) = stored else {
        return Ok(Settings {
            defaults: Some(Defaults::default()),
            live_hidden: Some(LiveHidden::default()),
            ..Settings::default()
        });
    };
    let mut settings: Settings = serde_json::from_str(&stored).map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Layout settings unavailable.",
        )
    })?;
    let defaults = settings.device_defaults();
    settings.selected = defaults.computer;
    settings.defaults = Some(defaults);
    settings.live_hidden.get_or_insert_with(LiveHidden::default);
    for layout in &mut settings.layouts {
        layout.grid.get_or_insert_with(Grids::default);
    }
    Ok(settings)
}

fn store(db: &Connection, player: i64, settings: &Settings) -> Result<()> {
    db.execute(
        "INSERT INTO dashboard_layouts(player,revision,settings) VALUES(?1,?2,?3)
         ON CONFLICT(player) DO UPDATE SET revision=excluded.revision,settings=excluded.settings",
        params![player, settings.revision, json!(settings).to_string()],
    )?;
    Ok(())
}

pub(super) fn publication_board(db: &Connection, player: i64, source: Uuid, device: Device) -> Result<Option<Value>> {
    Ok(read(db, player)?.publication_board(source, device))
}

pub(super) fn clear_default(db: &Connection, player: i64, device: Device) -> Result<()> {
    let mut settings = read(db, player)?;
    let mut defaults = settings.device_defaults();
    if defaults.device(device).is_none() { return Ok(()); }
    match device { Device::Computer => defaults.computer = None, Device::Phone => defaults.phone = None }
    settings.selected = defaults.computer;
    settings.defaults = Some(defaults);
    settings.revision = settings.revision.checked_add(1).ok_or_else(invalid)?;
    store(db, player, &settings)
}

pub async fn get(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let player = auth::user(&app, &headers).await?.id;
    app.db(move |db| {
        let tx = db.transaction()?;
        snapshot(&tx, player).map(Json)
    }).await
}

pub(super) fn snapshot(db: &Connection, player: i64) -> Result<Value> {
    read(db, player)?.response(db, player)
}

pub(crate) async fn preview(
    State(app): State<App>,
    headers: HeaderMap,
    Json(placement): Json<PlacementPreview<Kind>>,
) -> Result<Json<Value>> {
    let player = auth::writer(&app, &headers).await?.id;
    app.db(move |db| {
        let mut settings = read(db, player)?;
        if settings.revision != placement.revision {
            return Err(ApiError(StatusCode::CONFLICT, "Layouts changed in another session. Reload the latest layouts."));
        }
        let layout = settings.layouts.iter_mut().find(|layout| layout.id == placement.layout)
            .ok_or(ApiError(StatusCode::NOT_FOUND, "Layout unavailable."))?;
        let board = layout.grid.get_or_insert_with(Grids::default).get_mut(placement.device);
        board.preview(&placement, 4)?;
        Ok(Json(json!(board)))
    }).await
}

pub async fn save(
    State(app): State<App>,
    headers: HeaderMap,
    Json(mut edit): Json<Settings>,
) -> Result<Json<Value>> {
    let player = auth::writer(&app, &headers).await?.id;
    let (response, publications, removed_use) = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let old = read(&tx, player)?;
        if old.revision != edit.revision {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "Layouts changed in another session. Reload the latest layouts.",
            ));
        }
        edit.validate(&old)?;
        edit.revision = old.revision.checked_add(1).ok_or_else(invalid)?;
        store(&tx, player, &edit)?;
        let mut removed_use = false;
        for device in [Device::Computer, Device::Phone] {
            if old.device_defaults().device(device) != edit.device_defaults().device(device) {
                removed_use |= gallery::clear_use(&tx, player, Surface::Roster, device)?;
            }
        }
        let publications = gallery::refresh_sources(&tx, player, Surface::Roster, |source, device| edit.publication_board(source, device))?;
        let response = edit.response(&tx, player)?;
        tx.commit()?;
        Ok((response, publications, removed_use))
    }).await?;
    gallery::notify_save(&app, player, Surface::Roster, publications, removed_use);
    Ok(Json(response))
}

#[cfg(test)]
mod tests;
