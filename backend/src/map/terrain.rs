use std::{
    collections::{BTreeMap, HashMap},
    io::Read,
    path::{Path as FilePath, PathBuf},
    sync::Arc,
};

use anyhow::{Context, ensure};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::AsyncReadExt;
use uuid::Uuid;

use super::{coordinates::outdoor_region, native};
use crate::{auth, db::{ApiError, App, Result}, profile_settings::area_map, roster::VISIBLE, telemetry::label};

const MAX_TILES: usize = 64;
const MAX_IMAGE_BYTES: u64 = 512 * 1024;
const MAX_MANIFEST_BYTES: u64 = 16 * 1024 * 1024;
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

pub(crate) struct Terrain {
    root: PathBuf,
    servers: HashMap<String, BTreeMap<String, Tile>>,
    altitude_bands: HashMap<String, HashMap<u16, Vec<Altitude>>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: u8,
    tiles: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    server: String,
    id: String,
    region: Option<u16>,
    bounds: Bounds,
    altitude: Option<Altitude>,
}

struct Tile {
    region: Option<u16>,
    bounds: Bounds,
    altitude: Option<Altitude>,
}

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Altitude {
    min: f64,
    max: f64,
}

impl Altitude {
    fn contains(self, height: f64) -> bool {
        self.min <= height && height < self.max
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum FloorRelation {
    Same,
    Other,
    Unknown,
}

#[derive(Default)]
pub(crate) struct CaveFloor<'a> {
    bands: &'a [Altitude],
    selected: Option<Altitude>,
}

impl CaveFloor<'_> {
    pub(crate) fn bounds(&self) -> Option<[f64; 2]> {
        self.selected.map(|altitude| [altitude.min, altitude.max])
    }

    fn band_at(bands: &[Altitude], height: Option<f64>) -> Option<Altitude> {
        let height = height?;
        let mut matches = bands.iter().copied().filter(|band| band.contains(height));
        let first = matches.next()?;
        matches.next().is_none().then_some(first)
    }

    pub(crate) fn compare(&self, height: Option<f64>) -> FloorRelation {
        if self.bands.is_empty() {
            return FloorRelation::Same;
        }
        match self.selected.zip(Self::band_at(self.bands, height)) {
            Some((selected, other)) if selected == other => FloorRelation::Same,
            Some(_) => FloorRelation::Other,
            None => FloorRelation::Unknown,
        }
    }
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Bounds {
    left: f64,
    bottom: f64,
    right: f64,
    top: f64,
}

#[derive(Deserialize)]
pub(crate) struct TrainingBounds {
    #[serde(flatten)]
    selection: area_map::Selection,
    left: f64,
    bottom: f64,
    right: f64,
    top: f64,
}

impl Bounds {
    fn valid(self) -> bool {
        [self.left, self.bottom, self.right, self.top].iter().all(|n| n.abs() <= 1_000_000.0)
            && self.left < self.right && self.bottom < self.top
    }

    fn intersects(self, other: Self) -> bool {
        self.left < other.right && self.right > other.left
            && self.bottom < other.top && self.top > other.bottom
    }

    fn distance_to_center(self, viewport: Self) -> f64 {
        let dx = self.left + self.right - viewport.left - viewport.right;
        let dy = self.bottom + self.top - viewport.bottom - viewport.top;
        dx * dx + dy * dy
    }
}

fn valid_id(id: &str) -> bool {
    (1..=96).contains(&id.len())
        && id.bytes().all(|ch| ch.is_ascii_alphanumeric() || ch == b'-' || ch == b'_')
}

impl Terrain {
    pub(crate) fn configured() -> anyhow::Result<Option<Arc<Self>>> {
        std::env::var_os("SROSTER_MAP_ASSETS")
            .map(|path| Self::load(FilePath::new(&path)).map(Arc::new))
            .transpose()
    }

    pub(super) fn load(root: &FilePath) -> anyhow::Result<Self> {
        let root = root.canonicalize().context("Open Sroster terrain directory")?;
        let manifest = root.join("manifest.json");
        ensure!(manifest.metadata()?.is_file(), "Terrain manifest must be a regular file");
        let file = std::fs::File::open(manifest).context("Open Sroster terrain manifest")?;
        let mut bytes = Vec::new();
        file.take(MAX_MANIFEST_BYTES + 1).read_to_end(&mut bytes)?;
        ensure!(bytes.len() as u64 <= MAX_MANIFEST_BYTES, "Terrain manifest exceeds 16 MiB");
        let manifest: Manifest = serde_json::from_slice(&bytes).context("Parse Sroster terrain manifest")?;
        ensure!(manifest.version == 1, "Unsupported terrain manifest version");
        let mut servers: HashMap<String, BTreeMap<String, Tile>> = HashMap::new();
        let mut altitude_bands: HashMap<String, HashMap<u16, Vec<Altitude>>> = HashMap::new();
        for entry in manifest.tiles {
            ensure!(label(&entry.server, 120) && valid_id(&entry.id) && entry.bounds.valid()
                && entry.region != Some(0), "Invalid terrain tile");
            if let Some(altitude) = entry.altitude {
                ensure!(entry.region.is_some() && altitude.min >= -1_000_000.0 && altitude.max <= 1_000_000.0
                    && altitude.min < altitude.max, "Invalid terrain altitude range");
                if let Some(region) = entry.region.filter(|region| *region >= 0x8000) {
                    let bands = altitude_bands.entry(entry.server.clone()).or_default().entry(region).or_default();
                    if !bands.contains(&altitude) {
                        bands.push(altitude);
                    }
                }
            }
            let tile = Tile { region: entry.region, bounds: entry.bounds, altitude: entry.altitude };
            ensure!(servers.entry(entry.server).or_default().insert(entry.id, tile).is_none(),
                "Duplicate terrain tile ID for a server");
        }
        Ok(Self { root, servers, altitude_bands })
    }

    pub(crate) fn cave_floor(&self, server: &str, region: u16, height: Option<f64>) -> CaveFloor<'_> {
        let bands = self.altitude_bands.get(server).and_then(|regions| regions.get(&region))
            .map(Vec::as_slice).unwrap_or_default();
        CaveFloor { bands, selected: CaveFloor::band_at(bands, height) }
    }

    async fn png(&self, id: &str) -> Result<Vec<u8>> {
        let path = tokio::fs::canonicalize(self.root.join(format!("{id}.png")))
            .await.map_err(|_| unavailable())?;
        if !path.starts_with(&self.root) || !tokio::fs::metadata(&path).await.is_ok_and(|meta| meta.is_file()) {
            return Err(unavailable());
        }
        let file = tokio::fs::File::open(path).await.map_err(|_| unavailable())?;
        let mut png = Vec::new();
        file.take(MAX_IMAGE_BYTES + 1).read_to_end(&mut png).await.map_err(|_| unavailable())?;
        if png.len() as u64 > MAX_IMAGE_BYTES || !valid_png_header(&png) {
            return Err(unavailable());
        }
        Ok(png)
    }
}

fn valid_png_header(png: &[u8]) -> bool {
    let Some(header) = png.get(..24) else { return false; };
    header.starts_with(PNG_SIGNATURE) && &header[8..16] == b"\x00\x00\x00\rIHDR"
        && header[16..24].chunks_exact(4).all(|bytes| {
            let [a, b, c, d] = bytes else { return false; };
            (1..=1024).contains(&u32::from_be_bytes([*a, *b, *c, *d]))
        })
}

struct Scope {
    server: String,
    region: Option<u16>,
    outdoor: bool,
    z: Option<f64>,
}

impl Scope {
    fn cave_floor<'a>(&self, terrain: Option<&'a Terrain>) -> CaveFloor<'a> {
        self.region.zip(terrain).map(|(region, terrain)| terrain.cave_floor(&self.server, region, self.z))
            .unwrap_or_default()
    }

    fn contains(&self, tile: &Tile, floor: &CaveFloor<'_>) -> bool {
        match self.region {
            Some(_) if self.outdoor => tile.region.is_none(),
            Some(region) => tile.region == Some(region)
                && tile.altitude.is_none_or(|altitude| {
                    if floor.bands.is_empty() {
                        self.z.is_some_and(|z| altitude.contains(z))
                    } else {
                        floor.selected == Some(altitude)
                    }
                }),
            None => false,
        }
    }
}

fn unavailable() -> ApiError {
    ApiError(StatusCode::NOT_FOUND, "Terrain tile unavailable.")
}

async fn scope(app: &App, headers: &HeaderMap, id: i64) -> Result<Scope> {
    let viewer = auth::user(app, headers).await?.id;
    app.db(move |db| {
        let (server, region, x, y, z): (String, Option<u16>, Option<f64>, Option<f64>, Option<f64>) = db.query_row(&format!(
            "SELECT c.server,c.latest->>'region',c.latest->>'x',c.latest->>'y',c.latest->>'z'
             FROM sroster_character c JOIN sroster_installation i ON i.id=c.installation_id
             WHERE c.id=?2 AND i.revoked_at IS NULL AND {VISIBLE}"),
            params![viewer, id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)))?;
        let outdoor = x.zip(y).and_then(|(x, y)| outdoor_region(x, y)).is_some_and(|r| region == Some(r));
        Ok(Scope { server, region, outdoor, z: if outdoor { None } else { z } })
    }).await
}

pub async fn list(
    State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap, Query(viewport): Query<Bounds>,
) -> Result<Json<Value>> {
    let scope = scope(&app, &headers, id).await?;
    list_tiles(app.terrain.as_deref(), &scope, viewport)
}

fn list_tiles(terrain: Option<&Terrain>, scope: &Scope, viewport: Bounds) -> Result<Json<Value>> {
    if !viewport.valid() {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Use a valid terrain viewport."));
    }
    let floor = scope.cave_floor(terrain);
    let mut tiles: Vec<_> = terrain
        .and_then(|terrain| terrain.servers.get(&scope.server))
        .into_iter().flatten()
        .filter(|(_, tile)| scope.contains(tile, &floor) && tile.bounds.intersects(viewport))
        .collect();
    tiles.sort_by(|(left_id, left), (right_id, right)| left.bounds.distance_to_center(viewport)
        .total_cmp(&right.bounds.distance_to_center(viewport)).then_with(|| left_id.cmp(right_id)));
    let truncated = tiles.len() > MAX_TILES;
    let tiles: Vec<_> = tiles.into_iter().take(MAX_TILES)
        .map(|(id, tile)| json!({"id":id, "bounds":tile.bounds})).collect();
    Ok(Json(json!({"server":scope.server,"region":scope.region,"outdoor":scope.outdoor,"z":scope.z,
        "tiles":tiles,"truncated":truncated})))
}

pub async fn image(
    State(app): State<App>, Path((id, tile_id)): Path<(i64, String)>, headers: HeaderMap,
) -> Result<Response> {
    let scope = scope(&app, &headers, id).await?;
    tile_image(app.terrain.as_deref(), &scope, &tile_id).await
}

async fn tile_image(terrain: Option<&Terrain>, scope: &Scope, tile_id: &str) -> Result<Response> {
    let terrain = terrain.ok_or_else(unavailable)?;
    let floor = scope.cave_floor(Some(terrain));
    terrain.servers.get(&scope.server)
        .and_then(|tiles| tiles.get(tile_id)).filter(|tile| scope.contains(tile, &floor)).ok_or_else(unavailable)?;
    let png = terrain.png(tile_id).await?;
    Ok(([(header::CONTENT_TYPE, "image/png"), (header::HeaderName::from_static("cross-origin-resource-policy"), "same-origin")], png)
        .into_response())
}

async fn training_scope(app: &App, headers: &HeaderMap, id: i64, selection: area_map::Selection) -> Result<Scope> {
    let viewer = auth::user(app, headers).await?.id;
    app.db(move |db| {
        let (server, center) = area_map::terrain_position(db, viewer, id, &selection)?;
        let outdoor = outdoor_region(center.x, center.y) == Some(center.region);
        if !outdoor && center.region < 0x8000 {
            return Err(unavailable());
        }
        Ok(Scope { server, region: Some(center.region), outdoor, z: if outdoor { None } else { center.z } })
    }).await
}

pub(crate) async fn training_list(
    State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap, Query(query): Query<TrainingBounds>,
) -> Result<Json<Value>> {
    let TrainingBounds { selection, left, bottom, right, top } = query;
    let scope = training_scope(&app, &headers, id, selection).await?;
    list_tiles(app.terrain.as_deref(), &scope, Bounds { left, bottom, right, top })
}

pub(crate) async fn training_image(
    State(app): State<App>, Path((id, tile)): Path<(i64, String)>, headers: HeaderMap, Query(selection): Query<area_map::Selection>,
) -> Result<Response> {
    let scope = training_scope(&app, &headers, id, selection).await?;
    tile_image(app.terrain.as_deref(), &scope, &tile).await
}

async fn route_scope(app: &App, headers: &HeaderMap, character: i64, request: Uuid,
    leg: usize, waypoint: usize) -> Result<Scope> {
    let actor = auth::user(app, headers).await?.id;
    app.db(move |db| {
        let tx = db.transaction()?;
        let (server, region, z) = native::terrain_anchor(&tx, actor, character, request, leg, waypoint)?;
        Ok(Scope { server, region: Some(region), outdoor: region < 0x8000, z })
    }).await
}

pub async fn route_list(
    State(app): State<App>, Path((character, request, leg, waypoint)): Path<(i64, Uuid, usize, usize)>,
    headers: HeaderMap, Query(viewport): Query<Bounds>,
) -> Result<Json<Value>> {
    let scope = route_scope(&app, &headers, character, request, leg, waypoint).await?;
    list_tiles(app.terrain.as_deref(), &scope, viewport)
}

pub async fn route_image(
    State(app): State<App>, Path((character, request, leg, waypoint, tile)): Path<(i64, Uuid, usize, usize, String)>,
    headers: HeaderMap,
) -> Result<Response> {
    let scope = route_scope(&app, &headers, character, request, leg, waypoint).await?;
    tile_image(app.terrain.as_deref(), &scope, &tile).await
}

#[cfg(test)]
mod tests;
