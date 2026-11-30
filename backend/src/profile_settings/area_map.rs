use std::collections::BTreeMap;

use axum::{Json, extract::{Path, Query, State}, http::{HeaderMap, StatusCode}};
use rusqlite::params;
use serde::{Deserialize, Serialize};

use crate::{
    auth,
    db::{ApiError, App, Result},
    map::{Layers, MonsterMarker},
    roster::{ONLINE_SECONDS, VISIBLE},
    telemetry::{label, profile_name},
};

use super::training::SavedArea;

#[derive(Deserialize)]
pub(crate) struct Selection {
    profile: String,
    area: String,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
struct Position {
    region: u16,
    x: f64,
    y: f64,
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
    level: Option<u8>,
    nearby: usize,
    in_radius: Option<usize>,
}

#[derive(Serialize)]
struct Monsters {
    at: i64,
    nearby: usize,
    in_radius: Option<usize>,
    species: Vec<Species>,
    sightings: Vec<Sighting>,
}

#[derive(Serialize)]
pub(crate) struct AreaMap {
    profile: String,
    area: String,
    center: Option<Position>,
    live: Option<Position>,
    radius: Option<f64>,
    pick_radius: Option<f64>,
    monsters: Option<Monsters>,
}

fn summarize(at: i64, markers: Vec<MonsterMarker>, center: Position, radius: Option<f64>) -> Monsters {
    let mut counts = BTreeMap::<_, (usize, usize)>::new();
    let mut inside = 0;
    let sightings: Vec<_> = markers.into_iter().filter(|marker| marker.position.region == center.region).map(|marker| {
        let in_radius = radius.map(|radius| (marker.position.x - center.x).hypot(marker.position.y - center.y) <= radius);
        let counts = counts.entry((marker.position.name.clone(), marker.level)).or_default();
        counts.0 += 1;
        if in_radius == Some(true) {
            counts.1 += 1;
            inside += 1;
        }
        Sighting { marker, in_radius }
    }).collect();
    let mut species: Vec<_> = counts.into_iter().map(|((name, level), (nearby, inside))| {
        Species { name, level, nearby, in_radius: radius.map(|_| inside) }
    }).collect();
    species.sort_by_key(|row| (std::cmp::Reverse(row.in_radius), std::cmp::Reverse(row.nearby)));
    Monsters { at, nearby: sightings.len(), in_radius: radius.map(|_| inside), species, sightings }
}

pub(crate) async fn get(
    State(app): State<App>,
    Path(id): Path<i64>,
    Query(selection): Query<Selection>,
    headers: HeaderMap,
) -> Result<Json<AreaMap>> {
    let viewer = auth::user(&app, &headers).await?;
    let Selection { profile, area } = selection;
    if !profile_name(&profile) || !label(&area, 120) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid training area selection."));
    }
    app.db(move |db| {
        let (areas, latest, map_at, map): (String, Option<String>, Option<i64>, Option<String>) = db.query_row(
            &format!("SELECT f.areas,
                CASE WHEN unixepoch(c.received_at)>=unixepoch()-{ONLINE_SECONDS} THEN c.latest END,
                m.at,m.layers FROM sroster_character c
                JOIN training_frames f ON f.character=c.id AND f.installation=c.installation_id AND f.account IS c.account_id
                    AND f.profile=json_extract(c.latest,'$.profile') AND f.profile=?3 AND f.areas IS NOT NULL
                LEFT JOIN map_frames m ON m.character=c.id AND m.at=c.reported_at
                    AND unixepoch(c.received_at)>=unixepoch()-{ONLINE_SECONDS}
                WHERE {VISIBLE} AND c.id=?2"),
            params![viewer.id, id, profile], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )?;
        let areas: Vec<SavedArea> = serde_json::from_str(&areas).map_err(|_| {
            ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Saved training areas unavailable.")
        })?;
        let saved = areas.into_iter().find(|saved| saved.name == area)
            .ok_or(ApiError(StatusCode::NOT_FOUND, "Training area unavailable."))?;
        let center = saved.region.filter(|region| *region != 0).zip(saved.x).zip(saved.y)
            .map(|((region, x), y)| Position { region, x, y });
        let live: Option<Position> = latest.and_then(|raw| serde_json::from_str::<Position>(&raw).ok())
            .filter(|point| point.region != 0);
        let radius = saved.radius.filter(|radius| *radius > 0.0 && saved.radius_based == Some(true));
        let monsters = if let Some(((center, at), raw)) = center.zip(map_at).zip(map)
            && live.is_some_and(|live| live.region == center.region)
        {
            let layers: Layers = serde_json::from_str(&raw).map_err(|_| {
                ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Map observations unavailable.")
            })?;
            layers.monsters.map(|markers| summarize(at, markers, center, radius))
        } else {
            None
        };
        Ok(Json(AreaMap { profile, area, center, live, radius, pick_radius: saved.pick_radius, monsters }))
    }).await
}
