use std::collections::{HashMap, HashSet, hash_map::Entry};

use axum::{Json, extract::{Path, Query, State}, http::{HeaderMap, StatusCode}};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{auth, db::{ApiError, App, Result}, roster::VISIBLE};

use super::{MonsterMarker, spawn_catalog::Catalog};

const RETENTION: i64 = 30 * 86_400;
const CELL_SIZE: f64 = 64.0;
const MAX_CELLS: i64 = 2_048;
const PAGE_SIZE: u32 = 128;

pub(super) fn observe(db: &Connection, character: i64, installation: i64, account: Option<i64>, at: i64,
    markers: &[MonsterMarker]) -> Result<()> {
    let (region, zone): (Option<i64>, Option<String>) = db.query_row(
        "SELECT json_extract(latest,'$.region'),json_extract(latest,'$.zone') FROM sroster_character WHERE id=?1",
        [character], |r| Ok((r.get(0)?,r.get(1)?)),
    )?;
    let mut save = db.prepare_cached("INSERT INTO monster_area_sightings
        (character,installation,account,model,name,level,region,cell_x,cell_y,x,y,z,zone,seen_at)
        VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)
        ON CONFLICT DO UPDATE SET
            installation=excluded.installation,account=excluded.account,name=excluded.name,level=excluded.level,
            x=excluded.x,y=excluded.y,z=excluded.z,zone=excluded.zone,seen_at=excluded.seen_at
        WHERE excluded.seen_at>monster_area_sightings.seen_at")?;
    let mut updated = 0;
    for marker in markers {
        let Some((model,level)) = marker.model.zip(marker.level) else { continue; };
        let point = &marker.position;
        if point.region == 0 { continue; }
        let cell_x = (point.x / CELL_SIZE).floor() as i64;
        let cell_y = (point.y / CELL_SIZE).floor() as i64;
        let zone = zone.as_deref().filter(|_| region == Some(i64::from(point.region)));
        updated += save.execute(params![character,installation,account,model,point.name,level,point.region,
            cell_x,cell_y,point.x,point.y,marker.z,zone,at])?;
    }
    if updated != 0 {
        db.execute("DELETE FROM monster_area_sightings WHERE rowid IN (SELECT rowid FROM monster_area_sightings
            WHERE character=?1 ORDER BY seen_at DESC,rowid DESC LIMIT -1 OFFSET ?2)", params![character, MAX_CELLS])?;
    }
    Ok(())
}

pub(crate) fn prune(db: &Connection, now: i64) -> Result<()> {
    db.execute("DELETE FROM monster_area_sightings WHERE seen_at<?1", [now - RETENTION])?;
    Ok(())
}

#[derive(Clone, Copy, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Source {
    #[default]
    Sightings,
    Spawns,
    Preferred,
}

#[derive(Deserialize)]
pub struct Filter {
    level: u8,
    model: Option<u32>,
    offset: Option<u32>,
    #[serde(default)]
    source: Source,
}

#[derive(Deserialize)]
pub(crate) struct TerrainSelection {
    pub(super) source: Source,
    pub(super) level: u8,
    pub(super) model: u32,
    pub(super) location: String,
    pub(super) seen_at: Option<i64>,
}

pub(super) type Location = (u16, f64, f64, Option<f64>);

fn character_scope(db: &Connection, viewer: i64, id: i64) -> Result<(i64, String, Option<u8>, bool)> {
    Ok(db.query_row(&format!(
        "SELECT c.owner_id,c.server,json_extract(c.latest,'$.game_locale'),
         EXISTS(SELECT 1 FROM sroster_installation i WHERE i.id=c.installation_id AND i.revoked_at IS NULL)
         FROM sroster_character c WHERE c.id=?2 AND {VISIBLE}"),
        params![viewer,id], |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?)))?)
}

fn sighting_key(row_id: i64, (region, x, y, z): Location) -> String {
    let z = z.map_or_else(String::new, |z| format!("{:016x}", z.to_bits()));
    format!("{row_id}:{region}:{:016x}:{:016x}:{z}", x.to_bits(), y.to_bits())
}

fn scoped_sightings() -> String {
    format!("WITH scoped AS (
        SELECT c.id,c.installation_id,c.account_id,c.reported_at FROM sroster_character c
        JOIN sroster_installation i ON i.id=c.installation_id AND i.revoked_at IS NULL
        WHERE c.owner_id=?2 AND c.server=?3 AND {VISIBLE}
    ), sightings AS (
        SELECT s.rowid AS sighting_id,s.* FROM monster_area_sightings s JOIN scoped c ON c.id=s.character
            AND c.installation_id=s.installation AND c.account_id IS s.account WHERE s.seen_at>=?4
    )")
}

pub(super) fn terrain_position(db: &Connection, catalog: Option<&Catalog>, viewer: i64, id: i64,
    selection: TerrainSelection) -> Result<(String, Location)> {
    use rusqlite::OptionalExtension;

    let invalid = || ApiError(StatusCode::BAD_REQUEST, "Choose a valid monster location.");
    let unavailable = || ApiError(StatusCode::NOT_FOUND, "Monster location unavailable.");
    let TerrainSelection { source, level, model, location, seen_at } = selection;
    if level == 0 || model == 0 || location.is_empty() || location.len() > 90 {
        return Err(invalid());
    }
    let (owner, server, locale, active_installation) = character_scope(db, viewer, id)?;
    if !active_installation {
        return Err(unavailable());
    }
    let point = match (source, seen_at) {
        (Source::Sightings, Some(seen_at)) => {
            let row_id = location.split_once(':').and_then(|(prefix, _)| prefix.parse::<i64>().ok())
                .filter(|id| *id > 0).ok_or_else(invalid)?;
            db.query_row(
                &format!("{} SELECT region,x,y,z FROM sightings WHERE level=?5 AND model=?6 AND sighting_id=?7 AND seen_at=?8",
                    scoped_sightings()),
                params![viewer,owner,server,chrono::Utc::now().timestamp()-RETENTION,level,model,row_id,seen_at],
                |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?)),
            ).optional()?.filter(|point| sighting_key(row_id, *point) == location)
        }
        (Source::Spawns, None) => {
            let key = location.parse::<u32>().ok().filter(|id| *id > 0).ok_or_else(invalid)?;
            catalog.filter(|catalog| catalog.matches(&server, locale))
                .and_then(|catalog| catalog.terrain_position(&server, level, model, key))
        }
        _ => return Err(invalid()),
    }.ok_or_else(unavailable)?;
    Ok((server, point))
}

#[derive(Serialize)]
struct Species {
    model: u32,
    name: String,
    area_count: usize,
}

#[derive(Hash, PartialEq, Eq)]
enum HeightKey {
    Unspecified,
    Measured(u64),
    Floor(u64),
}

impl HeightKey {
    fn new(region: u16, height: Option<f64>, floor: Option<[f64; 2]>) -> Self {
        let bits = |height: f64| if height == 0.0 { 0 } else { height.to_bits() };
        if region < 0x8000 {
            return Self::Unspecified;
        }
        match (floor, height) {
            (Some([min, _]), _) => Self::Floor(bits(min)),
            (None, Some(height)) => Self::Measured(bits(height)),
            (None, None) => Self::Unspecified,
        }
    }
}

fn response(filter: Filter, source: Source, spawn_catalog: bool, available: bool,
    monsters: impl Serialize, mut areas: Vec<Value>,
) -> Json<Value> {
    let offset = filter.offset.unwrap_or_default();
    let previous_offset = (offset > 0).then_some(offset.saturating_sub(PAGE_SIZE));
    let next_offset = (areas.len() > PAGE_SIZE as usize).then_some(offset + PAGE_SIZE);
    areas.truncate(PAGE_SIZE as usize);
    Json(json!({"status":if available { "ready" } else { "unavailable" },
        "level":filter.level,"model":filter.model,"source":source,"spawn_catalog":spawn_catalog,
        "monsters":monsters,"areas":areas,"previous_offset":previous_offset,"next_offset":next_offset}))
}

pub async fn get(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap, Query(filter): Query<Filter>) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    let offset = filter.offset.unwrap_or_default();
    if filter.level == 0 || filter.model == Some(0) || (offset != 0 && filter.model.is_none())
        || offset > 100_000
    {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid monster level or model."));
    }
    let terrain = app.terrain.clone();
    let spawn_data = app.monster_spawns.clone();
    app.db(move |db| {
        let tx = db.transaction()?;
        let (owner, server, locale, _) = character_scope(&tx, viewer, id)?;
        let catalog = spawn_data.as_deref().filter(|catalog| catalog.matches(&server, locale));
        if filter.source == Source::Spawns || filter.source == Source::Preferred && catalog.is_some() {
            let (monsters, areas) = catalog.map(|catalog| catalog.browse(
                &server, filter.level, filter.model, offset, PAGE_SIZE, terrain.as_deref(),
            )).unwrap_or_default();
            return Ok(response(filter, Source::Spawns, catalog.is_some(), catalog.is_some(), monsters, areas));
        }
        let scoped = scoped_sightings();
        let cutoff = chrono::Utc::now().timestamp() - RETENTION;
        let available: bool = tx.query_row(&format!("{scoped} SELECT
            EXISTS(SELECT 1 FROM sightings) OR EXISTS(SELECT 1 FROM scoped c
                JOIN map_frames f ON f.character=c.id AND f.at=c.reported_at AND f.at>=?4
                WHERE json_extract(f.layers,'$.monster_models')=1 AND json_type(f.layers,'$.monsters')='array')"),
            params![viewer,owner,server,cutoff], |r| r.get(0),
        )?;
        let mut query = tx.prepare(&format!("{scoped} SELECT model,name,region,cell_x,cell_y,x,y,z,zone,seen_at,sighting_id
            FROM sightings WHERE level=?5 ORDER BY seen_at DESC,region,cell_x,cell_y,character,z"))?;
        let mut rows = query.query(params![viewer,owner,server,cutoff,filter.level])?;
        let mut seen = HashSet::<(u32, u16, i64, i64, HeightKey)>::new();
        let mut species = HashMap::<u32, Species>::new();
        let mut areas = Vec::new();
        while let Some(row) = rows.next()? {
            let model = row.get::<_,u32>(0)?;
            let region = row.get::<_,u16>(2)?;
            let z = row.get::<_,Option<f64>>(7)?;
            let floor = terrain.as_ref().and_then(|terrain| terrain.cave_floor(&server, region, z).bounds());
            if !seen.insert((model, region, row.get(3)?, row.get(4)?, HeightKey::new(region, z, floor))) {
                continue;
            }
            let summary = match species.entry(model) {
                Entry::Occupied(entry) => entry.into_mut(),
                Entry::Vacant(entry) => entry.insert(Species {
                    model, name: row.get(1)?, area_count: 0,
                }),
            };
            summary.area_count += 1;
            if filter.model == Some(model) && summary.area_count > offset as usize && areas.len() <= PAGE_SIZE as usize {
                let (x, y) = (row.get::<_,f64>(5)?, row.get::<_,f64>(6)?);
                let sighting_id = sighting_key(row.get(10)?, (region,x,y,z));
                areas.push(json!({"region":region,"x":x,"y":y,"z":z,"floor":floor,
                    "zone":row.get::<_,Option<String>>(8)?,"seen_at":row.get::<_,i64>(9)?,
                    "sighting_id":sighting_id}));
            }
        }
        let mut monsters: Vec<_> = species.into_values().collect();
        monsters.sort_by_cached_key(|row| (row.name.to_ascii_lowercase(), row.model));
        monsters.truncate(256);
        Ok(response(filter, Source::Sightings, catalog.is_some(), available, monsters, areas))
    }).await
}
