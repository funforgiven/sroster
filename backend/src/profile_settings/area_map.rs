use std::collections::BTreeMap;

use axum::{Json, extract::{Path, Query, State}, http::{HeaderMap, StatusCode}};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

use crate::{
    auth,
    db::{ApiError, App, Result},
    map::{Layers, MonsterMarker, terrain::{CaveFloor, FloorRelation}},
    roster::{ONLINE_SECONDS, VISIBLE},
    telemetry::{label, profile_name},
};

use super::training::SavedArea;

#[derive(Deserialize)]
pub(crate) struct Selection {
    profile: String,
    area: String,
}

impl Selection {
    fn validate(&self) -> Result<()> {
        if !profile_name(&self.profile) || !label(&self.area, 120) {
            return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid training area selection."));
        }
        Ok(())
    }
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

pub(crate) fn terrain_position(db: &Connection, viewer: i64, id: i64, selection: &Selection) -> Result<(String, Position)> {
    selection.validate()?;
    let (server, areas): (String, String) = db.query_row(
        &format!("SELECT c.server,f.areas {TRAINING_FRAME}
            JOIN sroster_installation i ON i.id=c.installation_id AND i.revoked_at IS NULL
            WHERE {VISIBLE} AND c.id=?2"),
        params![viewer, id, selection.profile], |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let saved = selected_area(&areas, &selection.area)?;
    let center = Position::center(&saved).ok_or(ApiError(StatusCode::NOT_FOUND, "Training area position unavailable."))?;
    Ok((server, center))
}

#[derive(Serialize)]
struct Sighting {
    #[serde(flatten)]
    marker: MonsterMarker,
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
    at: i64,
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
    center: Option<Position>,
    live: Option<Position>,
    live_on_map: bool,
    radius: Option<f64>,
    pick_radius: Option<f64>,
    monsters: Option<Monsters>,
}

fn summarize(at: i64, markers: Vec<MonsterMarker>, center: Position, radius: Option<f64>, floor: &CaveFloor<'_>) -> Monsters {
    let mut species = BTreeMap::<_, Species>::new();
    let mut inside = 0;
    let mut unknown_floor = 0;
    let sightings: Vec<_> = markers.into_iter().filter(|marker| marker.position.region == center.region).filter_map(|marker| {
        match floor.compare(marker.z) {
            FloorRelation::Same => {}
            FloorRelation::Other => return None,
            FloorRelation::Unknown => {
                unknown_floor += 1;
                return None;
            }
        }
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
        Some(Sighting { marker, in_radius })
    }).collect();
    let mut species: Vec<_> = species.into_values().collect();
    species.sort_by_key(|row| (std::cmp::Reverse(row.in_radius), std::cmp::Reverse(row.nearby)));
    Monsters { at, nearby: sightings.len(), in_radius: radius.map(|_| inside), unknown_floor, species, sightings }
}

pub(crate) async fn get(
    State(app): State<App>,
    Path(id): Path<i64>,
    Query(selection): Query<Selection>,
    headers: HeaderMap,
) -> Result<Json<AreaMap>> {
    let viewer = auth::user(&app, &headers).await?;
    selection.validate()?;
    let Selection { profile, area } = selection;
    let terrain = app.terrain.clone();
    app.db(move |db| {
        let (server, areas, latest, map_at, map): (String, String, Option<String>, Option<i64>, Option<String>) = db.query_row(
            &format!("SELECT c.server,f.areas,
                CASE WHEN unixepoch(c.received_at)>=unixepoch()-{ONLINE_SECONDS} THEN c.latest END,
                m.at,m.layers {TRAINING_FRAME}
                LEFT JOIN map_frames m ON m.character=c.id AND m.at=c.reported_at
                    AND unixepoch(c.received_at)>=unixepoch()-{ONLINE_SECONDS}
                WHERE {VISIBLE} AND c.id=?2"),
            params![viewer.id, id, profile], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
        )?;
        let saved = selected_area(&areas, &area)?;
        let center = Position::center(&saved);
        let live: Option<Position> = latest.and_then(|raw| serde_json::from_str::<Position>(&raw).ok())
            .filter(|point| point.region != 0);
        let floor = center.zip(terrain.as_deref())
            .map(|(center, terrain)| terrain.cave_floor(&server, center.region, center.z))
            .unwrap_or_default();
        let live_on_map = center.zip(live).is_some_and(|(center, live)| {
            live.region == center.region && floor.compare(live.z) == FloorRelation::Same
        });
        let radius = saved.radius.filter(|radius| *radius > 0.0 && saved.radius_based == Some(true));
        let monsters = if let Some(((center, at), raw)) = center.zip(map_at).zip(map) && live_on_map {
            let layers: Layers = serde_json::from_str(&raw).map_err(|_| {
                ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Map observations unavailable.")
            })?;
            layers.monsters.map(|markers| summarize(at, markers, center, radius, &floor))
        } else {
            None
        };
        Ok(Json(AreaMap { profile, area, center, live, live_on_map, radius, pick_radius: saved.pick_radius, monsters }))
    }).await
}
