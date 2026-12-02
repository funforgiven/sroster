use std::collections::BTreeMap;

use axum::{Json, extract::{Path, Query, State}, http::{HeaderMap, StatusCode}};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

use crate::{
    auth,
    db::{ApiError, App, Result},
    live_measurements::Point,
    map::{MonsterMarker, decode_layers, terrain::{CaveFloor, FloorRelation}},
    roster::{GAME_DISCONNECTED_AT, ONLINE_SECONDS, VISIBLE},
    telemetry::{hex_revision, label, profile_name},
};

use super::training::SavedArea;

#[derive(Clone, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub(crate) struct Selection {
    profile: String,
    area: String,
}

impl Selection {
    pub(crate) fn validate(&self) -> Result<()> {
        if !profile_name(&self.profile) || !label(&self.area, 120) {
            return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid training area selection."));
        }
        Ok(())
    }
}

#[derive(Deserialize)]
pub(crate) struct AreaMapQuery {
    #[serde(flatten)]
    selection: Selection,
    #[serde(default)]
    include_spawns: bool,
    geometry_revision: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct TerrainSelection {
    #[serde(flatten)]
    pub selection: Selection,
    pub geometry_revision: Option<String>,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
pub(crate) struct Position {
    pub region: u16,
    pub x: f64,
    pub y: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub z: Option<f64>,
}

impl Position {
    fn center(saved: &SavedArea) -> Option<Self> {
        Some(Self { region: saved.region.filter(|region| *region != 0)?, x: saved.x?, y: saved.y?, z: saved.z })
    }
}

impl From<Point> for Position {
    fn from(point: Point) -> Self {
        Self { region: point.region, x: point.x, y: point.y, z: Some(point.z) }
    }
}

#[derive(Clone, Copy, Serialize)]
struct Geometry {
    center: Option<Position>,
    radius: Option<f64>,
    pick_radius: Option<f64>,
}

impl Geometry {
    fn saved(area: &SavedArea) -> Self {
        Self {
            center: Position::center(area),
            radius: area.radius.filter(|radius| *radius > 0.0 && area.radius_based == Some(true)),
            pick_radius: area.pick_radius,
        }
    }

    fn revision(&self, server: &str, selection: &Selection, expected: Option<&str>) -> Result<String> {
        if expected.is_some_and(|value| !hex_revision(value)) {
            return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid training area selection."));
        }
        let revision = auth::digest(&serde_json::json!([server, selection, self]).to_string());
        if expected.is_some_and(|value| value != revision.as_str()) {
            return Err(ApiError(StatusCode::CONFLICT, "Training area changed. Refresh the map."));
        }
        Ok(revision)
    }
}

const TRAINING_FRAME: &str = "FROM sroster_character c
    JOIN training_frames f ON f.character=c.id AND f.installation=c.installation_id AND f.account IS c.account_id
        AND f.profile=json_extract(c.latest,'$.profile') AND f.profile=?3 AND f.areas IS NOT NULL";

fn selected_area(raw: &str, name: &str) -> Result<SavedArea> {
    let areas: Vec<SavedArea> = serde_json::from_str(raw).map_err(|_| {
        ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Saved training areas unavailable.")
    })?;
    areas.into_iter().find(|saved| saved.name == name)
        .ok_or(ApiError(StatusCode::NOT_FOUND, "Training area unavailable."))
}

pub(crate) fn terrain_position(db: &Connection, viewer: i64, id: i64, query: &TerrainSelection) -> Result<(String, Position)> {
    let selection = &query.selection;
    selection.validate()?;
    let (server, areas): (String, String) = db.query_row(
        &format!("SELECT c.server,f.areas {TRAINING_FRAME}
            JOIN sroster_installation i ON i.id=c.installation_id AND i.revoked_at IS NULL
            WHERE {VISIBLE} AND c.id=?2"),
        params![viewer, id, selection.profile], |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let saved = selected_area(&areas, &selection.area)?;
    let geometry = Geometry::saved(&saved);
    if query.geometry_revision.is_some() {
        geometry.revision(&server, selection, query.geometry_revision.as_deref())?;
    }
    let center = geometry.center.ok_or(ApiError(StatusCode::NOT_FOUND, "Training area position unavailable."))?;
    Ok((server, center))
}

#[derive(Serialize)]
struct Sighting {
    #[serde(flatten)]
    marker: MonsterMarker,
    #[serde(skip_serializing_if = "Option::is_none")]
    spawn_id: Option<u32>,
    in_radius: Option<bool>,
}

#[derive(Serialize)]
struct Species {
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    model: Option<u32>,
    level: Option<u8>,
    nearby: usize,
    in_radius: Option<usize>,
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum SpeciesIdentity {
    Model(u32),
    Name(String),
}

#[derive(Serialize)]
struct Monsters {
    #[serde(skip_serializing_if = "Option::is_none")]
    at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    total: Option<usize>,
    nearby: usize,
    in_radius: Option<usize>,
    unknown_floor: usize,
    species: Vec<Species>,
    sightings: Vec<Sighting>,
}

#[derive(Serialize)]
pub(crate) struct AreaMap {
    profile: String,
    area: String,
    geometry_revision: String,
    #[serde(flatten)]
    geometry: Geometry,
    live: Option<Position>,
    live_fast: bool,
    live_on_map: bool,
    monsters: Option<Monsters>,
    spawn_catalog: bool,
    spawns: Option<Monsters>,
}

fn summarize(
    markers: impl IntoIterator<Item = (Option<u32>, MonsterMarker)>, center: Position, radius: Option<f64>,
) -> Monsters {
    let mut species = BTreeMap::<_, Species>::new();
    let mut inside = 0;
    let sightings: Vec<_> = markers.into_iter().map(|(spawn_id, marker)| {
        let in_radius = radius.map(|radius| (marker.position.x - center.x).hypot(marker.position.y - center.y) <= radius);
        let identity = marker.model.map(SpeciesIdentity::Model)
            .unwrap_or_else(|| SpeciesIdentity::Name(marker.position.name.clone()));
        let row = species.entry((identity, marker.level)).or_insert_with(|| Species {
            name: marker.position.name.clone(),
            model: marker.model,
            level: marker.level,
            nearby: 0,
            in_radius: radius.map(|_| 0),
        });
        row.nearby += 1;
        if in_radius == Some(true) {
            row.in_radius = row.in_radius.map(|count| count + 1);
            inside += 1;
        }
        Sighting { marker, spawn_id, in_radius }
    }).collect();
    let mut species: Vec<_> = species.into_values().collect();
    species.sort_by_key(|row| (std::cmp::Reverse(row.in_radius), std::cmp::Reverse(row.nearby)));
    Monsters { at: None, total: None, nearby: sightings.len(), in_radius: radius.map(|_| inside),
        unknown_floor: 0, species, sightings }
}

fn live_monsters(at: i64, markers: Vec<MonsterMarker>, center: Position, radius: Option<f64>, floor: &CaveFloor<'_>) -> Monsters {
    let mut unknown_floor = 0;
    let matches = markers.into_iter()
        .filter(|marker| marker.position.region == center.region)
        .filter_map(|marker| match floor.compare(marker.z) {
            FloorRelation::Same => Some((None, marker)),
            FloorRelation::Other => None,
            FloorRelation::Unknown => {
                unknown_floor += 1;
                None
            }
        });
    let mut monsters = summarize(matches, center, radius);
    monsters.at = Some(at);
    monsters.unknown_floor = unknown_floor;
    monsters
}

pub(crate) async fn get(
    State(app): State<App>,
    Path(id): Path<i64>,
    Query(query): Query<AreaMapQuery>,
    headers: HeaderMap,
) -> Result<Json<AreaMap>> {
    let viewer = auth::user(&app, &headers).await?;
    let state = app.clone();
    app.db(move |db| {
        let tx = db.transaction()?;
        snapshot(&tx, &state, viewer.id, id, &query.selection, query.include_spawns,
            query.geometry_revision.as_deref()).map(Json)
    }).await
}

pub(crate) fn snapshot(
    db: &Connection, app: &App, viewer: i64, id: i64, selection: &Selection, include_spawns: bool,
    expected_geometry: Option<&str>,
) -> Result<AreaMap> {
    selection.validate()?;
    let active = format!("i.id IS NOT NULL AND unixepoch(c.received_at)>=unixepoch()-{ONLINE_SECONDS}
        AND {GAME_DISCONNECTED_AT} IS NULL");
    let (server, areas, latest, map_at, map, locale):
        (String, String, Option<String>, Option<i64>, Option<String>, Option<u8>) = db.query_row(
        &format!("SELECT c.server,f.areas,
            CASE WHEN {active} THEN c.latest END,
            m.at,m.layers,json_extract(c.latest,'$.game_locale') {TRAINING_FRAME}
            LEFT JOIN sroster_installation i ON i.id=c.installation_id AND i.revoked_at IS NULL
            LEFT JOIN map_frames m ON m.character=c.id AND m.at=c.reported_at AND {active}
            WHERE {VISIBLE} AND c.id=?2"),
        params![viewer, id, selection.profile], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?,
            row.get(3)?, row.get(4)?, row.get(5)?)),
    )?;
    let saved = selected_area(&areas, &selection.area)?;
    let geometry = Geometry::saved(&saved);
    let geometry_revision = geometry.revision(&server, selection, expected_geometry)?;
    let Geometry { center, radius, pick_radius } = geometry;
    let reported = latest.and_then(|raw| serde_json::from_str::<Position>(&raw).ok())
        .filter(|point| point.region != 0);
    let fast = app.live_measurements.current_map_observation(db, id)?;
    let live_fast = fast.is_some();
    let live = fast.as_ref().map(|observation| Position::from(observation.position)).or(reported);
    let floor = center.zip(app.terrain.as_deref())
        .map(|(center, terrain)| terrain.cave_floor(&server, center.region, center.z))
        .unwrap_or_default();
    let on_map = |position: Position| center.is_some_and(|center| {
        position.region == center.region && floor.compare(position.z) == FloorRelation::Same
    });
    let live_on_map = live.is_some_and(on_map);
    let monsters = if let Some(center) = center.filter(|_| live_on_map) {
        let observation = fast.and_then(|observation| {
            let observer_matches = observation.observer
                .map_or_else(|| floor.compare(None) == FloorRelation::Same, |observer| on_map(observer.into()));
            observer_matches.then_some(observation.monsters).flatten()
        });
        let observation = match observation {
            Some(observation) => Some(observation),
            None if reported.is_some_and(on_map) => map_at.zip(map.as_deref()).map(|(at, raw)| {
                decode_layers(raw).map(|layers| layers.monsters.map(|markers| (at, markers)))
            }).transpose()?.flatten(),
            None => None,
        };
        observation.map(|(at, markers)| live_monsters(at, markers, center, radius, &floor))
    } else {
        None
    };
    let catalog = app.monster_spawns.as_deref().filter(|catalog| catalog.matches(&server, locale));
    let spawns = if let Some((center, catalog)) = center.zip(catalog)
        && include_spawns && floor.compare(center.z) == FloorRelation::Same
    {
        catalog.nearby(&server, center.region, [center.x, center.y],
            radius.unwrap_or(0.).max(pick_radius.unwrap_or(0.)), &floor).map(|nearby| {
            let mut overlay = summarize(nearby.points.into_iter().map(|(id, marker)| (Some(id), marker)), center, radius);
            overlay.total = Some(nearby.total);
            overlay.unknown_floor = nearby.unknown_floor;
            overlay
        })
    } else {
        None
    };
    Ok(AreaMap {
        profile: selection.profile.clone(), area: selection.area.clone(), geometry_revision, geometry,
        live, live_fast, live_on_map, monsters, spawn_catalog: catalog.is_some(), spawns,
    })
}
