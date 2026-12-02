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

use super::{coordinates::{SECTION_WIDTH, outdoor_region}, monsters, native};
use crate::{auth, db::{ApiError, App, Result}, native_assets, profile_settings::{area_map, flowers},
    roster::VISIBLE, telemetry::label};

const MAX_TILES: usize = 64;
const MAX_IMAGE_BYTES: u64 = 512 * 1024;
const MAX_MANIFEST_BYTES: u64 = 16 * 1024 * 1024;
const MAP_LIMIT: f64 = 1_000_000.;
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
// Live phBot positions in Donwhang can read -10 at the calibrated -7.17
// lower edge while remaining on the same walkable floor.
const LOWEST_FLOOR_STANDING_MARGIN: f64 = 3.;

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

#[derive(Serialize)]
pub(crate) struct StandingFloor {
    pub(crate) bounds: Option<[f64; 2]>,
    pub(crate) overlaps: Vec<[f64; 2]>,
    pub(crate) reusable_heights: Option<[f64; 2]>,
}

impl StandingFloor {
    pub(crate) fn contains(&self, height: f64) -> bool {
        self.bounds.is_some_and(|[low, high]| (low..high).contains(&height))
            && !self.overlaps.iter().any(|[low, high]| (*low..*high).contains(&height))
    }
}

impl CaveFloor<'_> {
    pub(crate) fn bounds(&self) -> Option<[f64; 2]> {
        self.selected.map(|altitude| [altitude.min, altitude.max])
    }

    fn standing_bounds(&self) -> Option<[f64; 2]> {
        let [mut low, high] = self.bounds()?;
        if self.lowest_unique_band() == self.selected {
            low -= LOWEST_FLOOR_STANDING_MARGIN;
        }
        Some([low, high])
    }

    fn band_at(bands: &[Altitude], height: Option<f64>) -> Option<Altitude> {
        let height = height?;
        let mut matches = bands.iter().copied().filter(|band| band.contains(height));
        let first = matches.next()?;
        matches.next().is_none().then_some(first)
    }

    fn with_live_standing_height(mut self, height: Option<f64>) -> Self {
        if self.selected.is_none()
            && let Some(height) = height
            && let Some(lowest) = self.lowest_unique_band()
            && (lowest.min - LOWEST_FLOOR_STANDING_MARGIN..lowest.min).contains(&height)
        {
            self.selected = Some(lowest);
        }
        self
    }

    fn lowest_unique_band(&self) -> Option<Altitude> {
        let lowest = self.bands.iter().map(|band| band.min).min_by(f64::total_cmp)?;
        Self::band_at(self.bands, Some(lowest))
    }

    fn discovery_height(&self, height: Option<f64>) -> Option<f64> {
        if self.selected.is_none() && !self.bands.is_empty() {
            return None;
        }
        height.map(|height| self.selected.map_or(height, |band| height.max(band.min)))
    }

    fn reusable_heights(&self, height: Option<f64>, live: bool) -> Option<[f64; 2]> {
        let selected = self.selected?;
        let current = self.discovery_height(height)?;
        let [mut low, mut high] = if live { self.standing_bounds()? } else { self.bounds()? };
        for other in self.bands.iter().filter(|band| **band != selected) {
            if other.max <= current {
                low = low.max(other.max);
            } else if other.min > current {
                high = high.min(other.min);
            }
        }
        Some([low, high])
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

#[derive(Clone, Copy, Deserialize, PartialEq, Serialize)]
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
    geometry_revision: Option<String>,
    left: f64,
    bottom: f64,
    right: f64,
    top: f64,
}

#[derive(Deserialize)]
pub(crate) struct MonsterBounds {
    source: monsters::Source,
    level: u8,
    model: u32,
    location: String,
    seen_at: Option<i64>,
    left: f64,
    bottom: f64,
    right: f64,
    top: f64,
}

#[derive(Deserialize)]
pub(crate) struct FlowerSelection {
    profile: String,
}

#[derive(Deserialize)]
pub(crate) struct FlowerBounds {
    #[serde(flatten)]
    selection: FlowerSelection,
    left: f64,
    bottom: f64,
    right: f64,
    top: f64,
}

impl Bounds {
    fn valid(self) -> bool {
        [self.left, self.bottom, self.right, self.top].iter().all(|n| n.abs() <= MAP_LIMIT)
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

    pub(crate) fn standing_floor(&self, server: &str, region: u16, height: Option<f64>) -> Option<StandingFloor> {
        let floor = self.cave_floor(server, region, height).with_live_standing_height(height);
        if floor.bands.is_empty() {
            return None;
        }
        let bounds = floor.standing_bounds();
        let overlaps = bounds.map(|[low, high]| floor.bands.iter()
            .filter(|band| Some(**band) != floor.selected && band.min < high && band.max > low)
            .map(|band| [band.min, band.max]).collect()).unwrap_or_default();
        Some(StandingFloor { bounds, overlaps, reusable_heights: floor.reusable_heights(height, true) })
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
    viewer: i64,
    character: i64,
    server: String,
    region: Option<u16>,
    outdoor: bool,
    z: Option<f64>,
    live: bool,
}

impl Scope {
    fn grid(&self) -> Option<Grid> {
        let region = self.region?;
        if self.outdoor {
            return Some(Grid { cave: None, x: -135. * SECTION_WIDTH, y: -92. * SECTION_WIDTH, rows: 128 });
        }
        (region >= 0x8000).then(|| Grid {
            cave: Some(region),
            x: (f64::from(region & 255) - 256.) * SECTION_WIDTH,
            y: (f64::from(region >> 8) - 256.) * SECTION_WIDTH,
            rows: 256,
        })
    }

    fn cave_floor<'a>(&self, terrain: Option<&'a Terrain>) -> CaveFloor<'a> {
        let floor = self.region.zip(terrain).map(|(region, terrain)| terrain.cave_floor(&self.server, region, self.z))
            .unwrap_or_default();
        if self.live { floor.with_live_standing_height(self.z) } else { floor }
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

// The local PK2 importers use this same north-up 192-unit grid. The dungeon
// origin includes the native region offset and a second 128-cell local origin.
struct Grid {
    cave: Option<u16>,
    x: f64,
    y: f64,
    rows: u16,
}

impl Grid {
    fn tile(&self, column: u8, row: u8) -> Bounds {
        let left = self.x + f64::from(column) * SECTION_WIDTH;
        let bottom = self.y + f64::from(row) * SECTION_WIDTH;
        Bounds { left, bottom, right: left + SECTION_WIDTH, top: bottom + SECTION_WIDTH }
    }

    fn candidates(&self, viewport: Bounds) -> Vec<(u8,u8,Bounds)> {
        let axis = |min: f64, max: f64, origin: f64, cells: u16| {
            let lo = (min - origin) / SECTION_WIDTH;
            let hi = (max - origin) / SECTION_WIDTH;
            let center = ((lo + hi) / 2.).clamp(0., f64::from(cells - 1));
            let first = lo.floor().max(0.).max(center.floor() - 8.) as u16;
            let end = hi.ceil().min(f64::from(cells)).min(center.ceil() + 9.).max(0.) as u16;
            first..end
        };
        let xs = axis(viewport.left, viewport.right, self.x, 256);
        let ys = axis(viewport.bottom, viewport.top, self.y, self.rows);
        let mut cells: Vec<_> = ys.flat_map(|y| xs.clone().filter_map(move |x| {
            (self.cave.is_some() || x != 0 || y != 0).then(|| (x as u8, y as u8, self.tile(x as u8, y as u8)))
        })).collect();
        cells.sort_by(|(_,_,a),(_,_,b)| a.distance_to_center(viewport).total_cmp(&b.distance_to_center(viewport)));
        cells.truncate(MAX_TILES);
        cells
    }

    fn id(&self, build: &str, column: u8, row: u8) -> String {
        format!("native-{:04x}-{column}x{row}-{build}", self.cave.unwrap_or(0))
    }
}

fn discovery_image(images: &[native_assets::Image], height: Option<f64>) -> Option<&native_assets::Image> {
    images.iter().find(|image| image.band.is_none_or(|[low, high]| height.is_some_and(|z| low <= z && z < high)))
}

fn discovery_id(id: String, band: Option<[f64; 2]>) -> String {
    match band {
        Some([low, high]) => format!("{id}-{:016x}{:016x}", low.to_bits(), high.to_bits()),
        None => id,
    }
}

fn constrain_discovery_heights(
    range: &mut [f64; 2], height: f64, floor_min: Option<f64>, bands: impl Iterator<Item = [f64; 2]>,
) {
    for edge in bands.flatten() {
        // The live standing-height allowance clamps raw values below this edge.
        if floor_min.is_some_and(|minimum| edge <= minimum) {
            continue;
        }
        if edge <= height {
            range[0] = range[0].max(edge);
        } else {
            range[1] = range[1].min(edge);
        }
    }
}

fn unavailable() -> ApiError {
    ApiError(StatusCode::NOT_FOUND, "Terrain tile unavailable.")
}

async fn scope(app: &App, headers: &HeaderMap, id: i64) -> Result<Scope> {
    let viewer = auth::user(app, headers).await?.id;
    let measurements = app.live_measurements.clone();
    app.db(move |db| {
        let tx = db.transaction()?;
        let (server, region, x, y, z): (String, Option<u16>, Option<f64>, Option<f64>, Option<f64>) = tx.query_row(&format!(
            "SELECT c.server,c.latest->>'region',c.latest->>'x',c.latest->>'y',c.latest->>'z'
             FROM sroster_character c JOIN sroster_installation i ON i.id=c.installation_id
             WHERE c.id=?2 AND i.revoked_at IS NULL AND {VISIBLE}"),
            params![viewer, id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)))?;
        if let Some(point) = measurements.current_position(&tx, id)? {
            let outdoor = outdoor_region(point.x, point.y) == Some(point.region);
            if outdoor || point.region >= 0x8000 {
                return Ok(Scope { viewer, character: id, server, region: Some(point.region),
                    outdoor, z: (!outdoor).then_some(point.z), live: true });
            }
        }
        let outdoor = x.zip(y).and_then(|(x, y)| outdoor_region(x, y)).is_some_and(|r| region == Some(r));
        Ok(Scope { viewer, character: id, server, region, outdoor, z: if outdoor { None } else { z }, live: true })
    }).await
}

pub async fn list(
    State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap, Query(viewport): Query<Bounds>,
) -> Result<Json<Value>> {
    let scope = scope(&app, &headers, id).await?;
    list_tiles(&app, &scope, viewport).await
}

async fn list_tiles(app: &App, scope: &Scope, viewport: Bounds) -> Result<Json<Value>> {
    if !viewport.valid() {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Use a valid terrain viewport."));
    }
    let terrain = app.terrain.as_deref();
    let floor = scope.cave_floor(terrain);
    let discovery_height = floor.discovery_height(scope.z);
    let mut reusable_heights = floor.reusable_heights(scope.z, scope.live).or_else(|| {
        (scope.live && scope.region.is_some_and(|region| region >= 0x8000)
            && scope.z.is_some() && floor.bands.is_empty())
            .then_some([-MAP_LIMIT, MAP_LIMIT])
    });
    let mut tiles: Vec<_> = terrain
        .and_then(|terrain| terrain.servers.get(&scope.server))
        .into_iter().flatten()
        .filter(|(_, tile)| scope.contains(tile, &floor) && tile.bounds.intersects(viewport))
        .collect();
    tiles.sort_by(|(left_id, left), (right_id, right)| left.bounds.distance_to_center(viewport)
        .total_cmp(&right.bounds.distance_to_center(viewport)).then_with(|| left_id.cmp(right_id)));
    let mut truncated = tiles.len() > MAX_TILES;
    let mut tiles: Vec<_> = tiles.into_iter().take(MAX_TILES).map(|(id, tile)| (id.clone(), tile.bounds)).collect();
    let mut pending = false;
    if let (Some(assets), Some(grid)) = (&app.native_assets, scope.grid()) {
        let (viewer, character) = (scope.viewer, scope.character);
        if let Some(source) = app.db(move |db| native_assets::Scope::visible(db, viewer, character)).await? {
            let requests = grid.candidates(viewport).into_iter()
                .filter(|(_,_,bounds)| !tiles.iter().any(|(_, configured)| configured == bounds))
                .map(|(column,row,_)| native_assets::Request::Terrain { cave: grid.cave, column, row }).collect();
            let mut missing = Vec::new();
            for (request, found) in assets.read(&source, requests).await? {
                let native_assets::Request::Terrain { column,row,.. } = request else { continue; };
                match found {
                    Some(images) => {
                        if let Some((range, height)) = reusable_heights.as_mut().zip(discovery_height) {
                            constrain_discovery_heights(range, height, floor.selected.map(|band| band.min),
                                images.iter().filter_map(|image| image.band));
                        }
                        if let Some(image) = discovery_image(&images, discovery_height) {
                            let id = discovery_id(grid.id(source.build(), column, row), image.band);
                            tiles.push((id, grid.tile(column, row)));
                        }
                    }
                    None => missing.push(request),
                }
            }
            pending = assets.demand(&source, viewer, character, missing);
        }
    }
    tiles.sort_by(|(a_id,a),(b_id,b)| a.distance_to_center(viewport).total_cmp(&b.distance_to_center(viewport)).then_with(|| a_id.cmp(b_id)));
    truncated |= tiles.len() > MAX_TILES;
    let reusable_heights = reusable_heights.filter(|[low, high]| low < high);
    let tiles: Vec<_> = tiles.into_iter().take(MAX_TILES).map(|(id,bounds)| json!({"id":id, "bounds":bounds})).collect();
    let mut response = json!({"server":scope.server,"region":scope.region,"outdoor":scope.outdoor,"z":scope.z,
        "tiles":tiles,"truncated":truncated});
    if let Some(heights) = reusable_heights {
        response["reusable_heights"] = json!(heights);
    }
    if app.native_assets.is_some() {
        response["pending"] = json!(pending);
    }
    Ok(Json(response))
}

pub async fn image(
    State(app): State<App>, Path((id, tile_id)): Path<(i64, String)>, headers: HeaderMap,
) -> Result<Response> {
    let scope = scope(&app, &headers, id).await?;
    tile_image(&app, &scope, &tile_id).await
}

async fn tile_image(app: &App, scope: &Scope, tile_id: &str) -> Result<Response> {
    let terrain = app.terrain.as_deref();
    let floor = scope.cave_floor(terrain);
    if tile_id.starts_with("native-") {
        let assets = app.native_assets.as_ref().ok_or_else(unavailable)?;
        let grid = scope.grid().ok_or_else(unavailable)?;
        let (_,rest) = tile_id.strip_prefix("native-").and_then(|id| id.split_once('-')).ok_or_else(unavailable)?;
        let (cell,_) = rest.split_once('-').ok_or_else(unavailable)?;
        let (column,row) = cell.split_once('x').and_then(|(x,y)| Some((x.parse::<u8>().ok()?,y.parse::<u8>().ok()?)))
            .ok_or_else(unavailable)?;
        let (viewer, character) = (scope.viewer, scope.character);
        let source = app.db(move |db| native_assets::Scope::visible(db, viewer, character)).await?.ok_or_else(unavailable)?;
        let id = grid.id(source.build(), column, row);
        if tile_id != id && !tile_id.strip_prefix(id.as_str()).is_some_and(|suffix| suffix.starts_with('-')) {
            return Err(unavailable());
        }
        let (_, images) = assets.read(&source, vec![native_assets::Request::Terrain { cave: grid.cave, column, row }])
            .await?.pop().ok_or_else(unavailable)?;
        let image = discovery_image(images.as_deref().ok_or_else(unavailable)?, floor.discovery_height(scope.z))
            .ok_or_else(unavailable)?;
        if tile_id != id && tile_id != discovery_id(id, image.band) {
            return Err(unavailable());
        }
        let png = image.bytes().ok_or_else(unavailable)?;
        return Ok(terrain_png(png));
    }
    let terrain = terrain.ok_or_else(unavailable)?;
    terrain.servers.get(&scope.server)
        .and_then(|tiles| tiles.get(tile_id)).filter(|tile| scope.contains(tile, &floor)).ok_or_else(unavailable)?;
    let png = terrain.png(tile_id).await?;
    Ok(terrain_png(png))
}

fn terrain_png(png: Vec<u8>) -> Response {
    ([(header::CONTENT_TYPE, "image/png"), (header::CACHE_CONTROL, "no-store"),
        (header::HeaderName::from_static("cross-origin-resource-policy"), "same-origin")], png).into_response()
}

async fn training_scope(app: &App, headers: &HeaderMap, id: i64, selection: area_map::TerrainSelection) -> Result<Scope> {
    let viewer = auth::user(app, headers).await?.id;
    app.db(move |db| {
        let (server, center) = area_map::terrain_position(db, viewer, id, &selection)?;
        let outdoor = outdoor_region(center.x, center.y) == Some(center.region);
        if !outdoor && center.region < 0x8000 {
            return Err(unavailable());
        }
        Ok(Scope { viewer, character: id, server, region: Some(center.region), outdoor, z: if outdoor { None } else { center.z }, live: false })
    }).await
}

pub(crate) async fn training_list(
    State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap, Query(query): Query<TrainingBounds>,
) -> Result<Json<Value>> {
    let TrainingBounds { selection, geometry_revision, left, bottom, right, top } = query;
    let scope = training_scope(&app, &headers, id, area_map::TerrainSelection { selection, geometry_revision }).await?;
    list_tiles(&app, &scope, Bounds { left, bottom, right, top }).await
}

pub(crate) async fn training_image(
    State(app): State<App>, Path((id, tile)): Path<(i64, String)>, headers: HeaderMap,
    Query(selection): Query<area_map::TerrainSelection>,
) -> Result<Response> {
    let scope = training_scope(&app, &headers, id, selection).await?;
    tile_image(&app, &scope, &tile).await
}

async fn monster_scope(app: &App, headers: &HeaderMap, id: i64, selection: monsters::TerrainSelection) -> Result<Scope> {
    let viewer = auth::user(app, headers).await?.id;
    let catalog = app.monster_spawns.clone();
    app.db(move |db| {
        let tx = db.transaction()?;
        let (server, (region, x, y, z)) = monsters::terrain_position(&tx, catalog.as_deref(), viewer, id, selection)?;
        let outdoor = outdoor_region(x, y) == Some(region);
        if !outdoor && region < 0x8000 {
            return Err(unavailable());
        }
        Ok(Scope { viewer, character: id, server, region: Some(region), outdoor, z: if outdoor { None } else { z }, live: false })
    }).await
}

pub(crate) async fn monster_list(
    State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap, Query(query): Query<MonsterBounds>,
) -> Result<Json<Value>> {
    let MonsterBounds { source, level, model, location, seen_at, left, bottom, right, top } = query;
    let selection = monsters::TerrainSelection { source, level, model, location, seen_at };
    let scope = monster_scope(&app, &headers, id, selection).await?;
    list_tiles(&app, &scope, Bounds { left, bottom, right, top }).await
}

pub(crate) async fn monster_image(
    State(app): State<App>, Path((id, tile)): Path<(i64, String)>, headers: HeaderMap,
    Query(selection): Query<monsters::TerrainSelection>,
) -> Result<Response> {
    let scope = monster_scope(&app, &headers, id, selection).await?;
    tile_image(&app, &scope, &tile).await
}

async fn flower_scope(app: &App, headers: &HeaderMap, id: i64, slot: usize, selection: FlowerSelection) -> Result<Scope> {
    let viewer = auth::user(app, headers).await?.id;
    app.db(move |db| {
        let (server, spot) = flowers::terrain_position(db, viewer, id, &selection.profile, slot)?;
        if outdoor_region(spot.x, spot.y) != Some(spot.region) {
            return Err(unavailable());
        }
        Ok(Scope { viewer, character: id, server, region: Some(spot.region), outdoor: true, z: None, live: false })
    }).await
}

pub(crate) async fn flower_list(
    State(app): State<App>, Path((id, slot)): Path<(i64, usize)>, headers: HeaderMap, Query(query): Query<FlowerBounds>,
) -> Result<Json<Value>> {
    let FlowerBounds { selection, left, bottom, right, top } = query;
    let scope = flower_scope(&app, &headers, id, slot, selection).await?;
    list_tiles(&app, &scope, Bounds { left, bottom, right, top }).await
}

pub(crate) async fn flower_image(
    State(app): State<App>, Path((id, slot, tile)): Path<(i64, usize, String)>, headers: HeaderMap,
    Query(selection): Query<FlowerSelection>,
) -> Result<Response> {
    let scope = flower_scope(&app, &headers, id, slot, selection).await?;
    tile_image(&app, &scope, &tile).await
}

async fn route_scope(app: &App, headers: &HeaderMap, character: i64, request: Uuid,
    leg: usize, waypoint: usize) -> Result<Scope> {
    let actor = auth::user(app, headers).await?.id;
    app.db(move |db| {
        let tx = db.transaction()?;
        let (server, region, z) = native::terrain_anchor(&tx, actor, character, request, leg, waypoint)?;
        Ok(Scope { viewer: actor, character, server, region: Some(region), outdoor: region < 0x8000, z, live: false })
    }).await
}

pub async fn route_list(
    State(app): State<App>, Path((character, request, leg, waypoint)): Path<(i64, Uuid, usize, usize)>,
    headers: HeaderMap, Query(viewport): Query<Bounds>,
) -> Result<Json<Value>> {
    let scope = route_scope(&app, &headers, character, request, leg, waypoint).await?;
    list_tiles(&app, &scope, viewport).await
}

pub async fn route_image(
    State(app): State<App>, Path((character, request, leg, waypoint, tile)): Path<(i64, Uuid, usize, usize, String)>,
    headers: HeaderMap,
) -> Result<Response> {
    let scope = route_scope(&app, &headers, character, request, leg, waypoint).await?;
    tile_image(&app, &scope, &tile).await
}

#[cfg(test)]
mod tests;
