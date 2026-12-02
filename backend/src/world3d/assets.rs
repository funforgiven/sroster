//! 3D world asset provenance, demand queuing, caching and authorized serving (`3D-ASSET-PROVENANCE`, `3D-ASSET-LOADING`).

use super::{World3d, consent};
use crate::{
    auth,
    db::{ApiError, App, Result},
    roster::{ONLINE_SECONDS, VISIBLE},
    telemetry::{ReportTarget, hex_revision, installation_hash},
};
use axum::{
    Json,
    body::Bytes,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use chrono::Utc;
use flate2::read::GzDecoder;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{io::Read, path::PathBuf, sync::Arc, time::Duration};
use uuid::Uuid;

const MAX_QUEUE: usize = 2048;
const MAX_OWNER_QUEUE: usize = 512;
const MAX_BATCH: usize = 64;
const MAX_BULK_RESULTS: usize = 64;
const MAX_BULK_EXTRAS: usize = 256;
const MAX_BULK_DECOMPRESSED_BYTES: usize = 40 * 1024 * 1024;
const DEMAND_SECONDS: i64 = 180;
const LEASE_SECONDS: i64 = 60;
const STALL_SECONDS: i64 = 25;
const EMPTY_CACHE_SECONDS: i64 = 300;
const LEGACY_REGION_CACHE_SECONDS: i64 = 600;
const CACHE_LIMIT: i64 = 1024 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetKind {
    Region,
    Mesh,
    Texture,
    Skeleton,
    Animation,
    Effect,
    Catalog,
}

impl AssetKind {
    fn from_path(s: &str) -> Option<Self> {
        match s {
            "region" => Some(Self::Region),
            "mesh" => Some(Self::Mesh),
            "texture" => Some(Self::Texture),
            "skeleton" => Some(Self::Skeleton),
            "animation" => Some(Self::Animation),
            "effect" => Some(Self::Effect),
            "catalog" => Some(Self::Catalog),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Region => "region",
            Self::Mesh => "mesh",
            Self::Texture => "texture",
            Self::Skeleton => "skeleton",
            Self::Animation => "animation",
            Self::Effect => "effect",
            Self::Catalog => "catalog",
        }
    }

    fn category(self) -> &'static str {
        match self {
            Self::Region | Self::Catalog => "terrain",
            Self::Mesh | Self::Skeleton => "meshes",
            Self::Texture => "textures",
            Self::Animation => "animations",
            Self::Effect => "effects",
        }
    }

    fn max_bytes(self) -> usize {
        match self {
            Self::Region => 4 * 1024 * 1024,
            Self::Mesh | Self::Catalog => 2 * 1024 * 1024,
            Self::Texture => 1024 * 1024,
            Self::Skeleton | Self::Animation | Self::Effect => 512 * 1024,
        }
    }

    fn content_type(self) -> &'static str {
        match self {
            Self::Texture => "image/png",
            _ => "application/json; charset=utf-8",
        }
    }
}

pub(crate) fn valid_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 200
        && !key.starts_with('/')
        && !key.ends_with('/')
        && !key.starts_with(' ')
        && !key.ends_with(' ')
        && !key.contains("..")
        && !key.contains("//")
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'/' | b' '))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssetSpec {
    pub kind: AssetKind,
    pub key: String,
}

impl AssetSpec {
    fn valid(&self) -> bool {
        valid_key(&self.key)
    }

    fn region(region: u16) -> Self {
        Self { kind: AssetKind::Region, key: format!("region-0x{region:04x}") }
    }

    fn belongs_to_region(&self, region: u16) -> bool {
        self.kind != AssetKind::Region || *self == Self::region(region)
    }

    fn region_id(&self) -> Option<u16> {
        if self.kind != AssetKind::Region {
            return None;
        }
        let hex = self.key.strip_prefix("region-0x")?;
        u16::from_str_radix(hex, 16).ok()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Reporter {
    character: i64,
    installation: i64,
    account: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Scope {
    owner: i64,
    server: String,
    build: String,
}

impl Scope {
    fn cache_key(&self, spec: &AssetSpec) -> String {
        let namespace = match spec.kind {
            AssetKind::Region => match spec.region_id() {
                Some(0..0x8000) => "world3d-outdoor-v4",
                _ => "world3d-cave-v3",
            },
            AssetKind::Mesh => "world3d-mesh-v2",
            AssetKind::Texture => "world3d-tex-v2",
            AssetKind::Skeleton => "world3d-skel-v2",
            AssetKind::Animation => "world3d-anim-v2",
            AssetKind::Effect => "world3d-effect-v3",
            AssetKind::Catalog => "world3d-catalog-v2",
        };
        auth::digest(&format!(
            "{namespace}:{}:{}:{}:{}:{}",
            self.owner,
            self.server,
            self.build,
            spec.kind.as_str(),
            spec.key
        ))
    }

    fn visible(db: &Connection, viewer: i64, character: i64) -> Result<Option<(Self, Reporter)>> {
        let row: Option<(i64, String, Option<String>, Reporter)> = db
            .query_row(
                &format!(
                    "SELECT c.owner_id,c.server,c.latest->>'native_asset_build',c.installation_id,c.account_id
                     FROM sroster_character c
                     JOIN sroster_installation i ON i.id=c.installation_id
                     WHERE c.id=?2 AND i.revoked_at IS NULL AND {VISIBLE}"
                ),
                params![viewer, character],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, Reporter { character, installation: r.get(3)?, account: r.get(4)? })),
            )
            .optional()?;
        let Some((owner, server, build, reporter)) = row else {
            return Ok(None);
        };
        let valid_build = build.filter(|b| hex_revision(b));
        Ok(valid_build.map(|b| {
            (
                Self { owner, server, build: b },
                reporter,
            )
        }))
    }

    fn publisher(db: &Connection, target: &ReportTarget, hash: &str) -> Result<Option<(Self, Reporter)>> {
        let (character, installation, account) = target.resolve(db, hash)?;
        let row: Option<(i64, Option<String>)> = db
            .query_row(
                &format!(
                    "SELECT owner_id,latest->>'native_asset_build' FROM sroster_character
                     WHERE id=?1 AND unixepoch(received_at)>=unixepoch()-{ONLINE_SECONDS}"
                ),
                [character],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        Ok(row.and_then(|(owner, build)| {
            Some((
                Self {
                    owner,
                    server: target.server.clone(),
                    build: build.filter(|v| hex_revision(v))?,
                },
                Reporter { character, installation, account },
            ))
        }))
    }
}

pub(crate) struct PendingAsset {
    scope: Scope,
    spec: AssetSpec,
    viewer: i64,
    reporter: Reporter,
    region: u16,
    created: i64,
    expires: i64,
    lease: Option<Lease>,
}

impl PendingAsset {
    fn authorized(&self, db: &Connection) -> Result<bool> {
        Ok(Scope::visible(db, self.viewer, self.reporter.character)?.is_some_and(|(scope, reporter)| {
            scope == self.scope && reporter == self.reporter
        }) && consent::has_consent(db, self.viewer, &self.scope.server, self.region)?)
    }
}

struct Lease {
    id: Uuid,
    claimed_at: i64,
    until: i64,
}

#[derive(Serialize)]
struct Work {
    id: Uuid,
    build: String,
    kind: AssetKind,
    key: String,
}

pub(crate) fn init_cache_table(db: &Connection) -> rusqlite::Result<()> {
    db.execute_batch(
        "PRAGMA journal_mode=WAL;
         CREATE TABLE IF NOT EXISTS world3d_asset(
             key TEXT PRIMARY KEY,
             kind TEXT NOT NULL,
             body BLOB,
             expires INTEGER NOT NULL,
             at INTEGER NOT NULL
         ) WITHOUT ROWID;
         CREATE INDEX IF NOT EXISTS world3d_asset_age ON world3d_asset(at);",
    )
}

fn open_cache(path: &PathBuf) -> Result<Connection> {
    let db = Connection::open(path).map_err(|_| {
        ApiError(
            StatusCode::SERVICE_UNAVAILABLE,
            "3D asset cache unavailable.",
        )
    })?;
    db.busy_timeout(Duration::from_secs(3)).map_err(|_| {
        ApiError(
            StatusCode::SERVICE_UNAVAILABLE,
            "3D asset cache unavailable.",
        )
    })?;
    init_cache_table(&db).map_err(|_| {
        ApiError(
            StatusCode::SERVICE_UNAVAILABLE,
            "3D asset cache unavailable.",
        )
    })?;
    Ok(db)
}

fn safe_server_dir(root: &std::path::Path, server: &str) -> Option<PathBuf> {
    if server.is_empty()
        || server.len() > 120
        || server.contains("..")
        || server.contains('/')
        || server.contains('\\')
    {
        return None;
    }
    let dir = root.join(server);
    dir.is_dir().then_some(dir)
}

pub(crate) fn describe_source(world3d: &World3d, server: &str, build: Option<&str>) -> Value {
    let configured = world3d
        .static_root
        .as_deref()
        .and_then(|root| safe_server_dir(root, server))
        .is_some();
    let publisher = world3d.cache_path.is_some() && build.is_some_and(hex_revision);
    let source = if configured {
        "configured"
    } else if publisher {
        "publisher"
    } else {
        "procedural"
    };
    json!({
        "source": source,
        "configured": configured,
        "publisher_supply": publisher,
        "build": build,
    })
}

fn static_asset_path(world3d: &World3d, server: &str, spec: &AssetSpec) -> Option<PathBuf> {
    let root = world3d.static_root.as_deref()?;
    let server_dir = safe_server_dir(root, server)?;
    if !spec.valid() {
        return None;
    }
    let ext = match spec.kind {
        AssetKind::Texture => "png",
        _ => "json",
    };
    let kind_dir = server_dir.join(spec.kind.as_str());
    let with_ext = kind_dir.join(format!("{}.{ext}", spec.key));
    let exact = kind_dir.join(&spec.key);
    let candidate = if with_ext.is_file() {
        with_ext
    } else if exact.is_file() {
        exact
    } else {
        return None;
    };
    let canonical_root = server_dir.canonicalize().ok()?;
    let canonical = candidate.canonicalize().ok()?;
    if !canonical.starts_with(&canonical_root) || !canonical.is_file() {
        return None;
    }
    let meta = std::fs::metadata(&canonical).ok()?;
    if meta.len() as usize > spec.kind.max_bytes() {
        return None;
    }
    Some(canonical)
}

fn cached_asset_ready(db: &Connection, scope: &Scope, spec: &AssetSpec) -> Result<Option<bool>> {
    db.query_row(
        "SELECT body IS NOT NULL FROM world3d_asset WHERE key=?1 AND expires>unixepoch()",
        [scope.cache_key(spec)],
        |r| r.get(0),
    )
    .optional()
    .map_err(|_| ApiError(StatusCode::SERVICE_UNAVAILABLE, "3D asset cache unavailable."))
}

fn read_cached_asset(
    world3d: &World3d,
    scope: &Scope,
    spec: &AssetSpec,
) -> Result<Option<Option<Vec<u8>>>> {
    let Some(path) = &world3d.cache_path else {
        return Ok(None);
    };
    let db = open_cache(path)?;
    let row: Option<Option<Vec<u8>>> = db
        .query_row(
            "SELECT body FROM world3d_asset WHERE key=?1 AND expires>unixepoch()",
            [scope.cache_key(spec)],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| ApiError(StatusCode::SERVICE_UNAVAILABLE, "3D asset cache unavailable."))?;
    Ok(row)
}

fn blob_ttl(kind: AssetKind, region: u16, bytes: &[u8]) -> Option<i64> {
    if bytes.is_empty() || bytes.len() > kind.max_bytes() {
        return None;
    }
    match kind {
        AssetKind::Texture => {
            (bytes.get(..24).is_some_and(|h| {
                h.starts_with(b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR")
                    && h[16..24].chunks_exact(4).all(|n| {
                        let edge = u32::from_be_bytes(n.try_into().expect("four dimension bytes"));
                        (1..=2048).contains(&edge)
                    })
            }) && resvg::tiny_skia::Pixmap::decode_png(bytes).is_ok()).then_some(i64::MAX)
        }
        _ => {
            let data = serde_json::from_slice::<Value>(bytes).ok()?;
            let valid = data.is_object() && (kind != AssetKind::Region || (
                data["format"] == "sroster-world3d-region" && data["version"] == 1
                    && data["region"].as_u64() == Some(u64::from(region))
                    && data["area"] == if region >= 0x8000 { "cave" } else { "outdoor" }
            ));
            let geometry_key = if region >= 0x8000 { "walk_meshes" } else { "terrain" };
            let legacy = kind == AssetKind::Region && !data[geometry_key].is_object();
            valid.then_some(if legacy { LEGACY_REGION_CACHE_SECONDS } else { i64::MAX })
        }
    }
}

#[cfg(test)]
mod cache_tests {
    use super::*;

    #[test]
    fn native_terrain_and_cave_walk_surfaces_replace_older_region_cache_entries() {
        let scope = Scope { owner: 1, server: "Legion".into(), build: "client-build".into() };
        let outdoor = AssetSpec::region(0x61a8);
        let cave = AssetSpec::region(0x8001);
        assert_ne!(scope.cache_key(&outdoor), auth::digest("world3d-outdoor-v3:1:Legion:client-build:region:region-0x61a8"));
        assert_ne!(scope.cache_key(&cave), auth::digest("world3d-cave-v2:1:Legion:client-build:region:region-0x8001"));
        let mesh = AssetSpec { kind: AssetKind::Mesh, key: "res/mob/karakoram/ishade.bsr".into() };
        assert_ne!(scope.cache_key(&mesh), auth::digest("world3d:1:Legion:client-build:mesh:res/mob/karakoram/ishade.bsr"));
        assert!(valid_key("prim/mtrl/dun/wchina/donhwang_cv/floor_4/stone_room404_wall_corner .ddj"));
        assert!(!valid_key(" leading/space.ddj"));
        assert!(!valid_key("../escape.ddj"));

        let mut bundle = json!({"format": "sroster-world3d-region", "version": 1, "region": 25000, "area": "outdoor"});
        let ttl = |bundle: &Value| blob_ttl(AssetKind::Region, 25000, &serde_json::to_vec(bundle).unwrap());
        assert_eq!(ttl(&bundle), Some(LEGACY_REGION_CACHE_SECONDS));
        bundle["scenery"] = json!({"models": {}, "textures": {}});
        assert_eq!(ttl(&bundle), Some(LEGACY_REGION_CACHE_SECONDS));
        bundle["terrain"] = json!({"texture_scales": []});
        assert_eq!(ttl(&bundle), Some(i64::MAX));
        bundle["region"] = json!(25001);
        assert_eq!(ttl(&bundle), None);

        let mut cave_bundle = json!({"format": "sroster-world3d-region", "version": 1, "region": 32769, "area": "cave"});
        let cave_ttl = |bundle: &Value| blob_ttl(AssetKind::Region, 32769, &serde_json::to_vec(bundle).unwrap());
        assert_eq!(cave_ttl(&cave_bundle), Some(LEGACY_REGION_CACHE_SECONDS));
        cave_bundle["walk_meshes"] = json!({});
        assert_eq!(cave_ttl(&cave_bundle), Some(i64::MAX));
    }
}

#[derive(Deserialize)]
pub struct StatusQuery {
    region: Option<u16>,
}

pub async fn status(
    State(app): State<App>,
    Path(id): Path<i64>,
    Query(query): Query<StatusQuery>,
    headers: HeaderMap,
) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    let world3d = app.world3d.clone();
    app.db(move |db| {
        let row: Option<(String, Option<u16>, Option<String>)> = db
            .query_row(
                &format!(
                    "SELECT c.server,c.latest->>'region',c.latest->>'native_asset_build'
                     FROM sroster_character c
                     JOIN sroster_installation i ON i.id=c.installation_id
                     WHERE c.id=?2 AND i.revoked_at IS NULL AND {VISIBLE}"
                ),
                params![viewer, id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let Some((server, current_region, build)) = row else {
            return Err(ApiError(StatusCode::NOT_FOUND, "Resource unavailable."));
        };
        let region = query.region.or(current_region);
        let consented = match region {
            Some(r) => consent::has_consent(db, viewer, &server, r)?,
            None => false,
        };
        let scope = Scope::visible(db, viewer, id)?.map(|(s, _)| s);
        let region_spec = region.map(AssetSpec::region);
        let static_ready = region_spec.as_ref().is_some_and(|spec| static_asset_path(&world3d, &server, spec).is_some());
        let cached = match (&region_spec, &scope, &world3d.cache_path) {
            (Some(spec), Some(sc), Some(path)) if consented && !static_ready => {
                cached_asset_ready(&open_cache(path)?, sc, spec)?
            }
            _ => None,
        };
        let region_ready = consented && (static_ready || cached == Some(true));
        let source = if static_ready {
            "configured"
        } else if scope.is_some() && world3d.cache_path.is_some() {
            "publisher"
        } else {
            "procedural"
        };

        let now = Utc::now().timestamp();
        let mut categories: [(&'static str, usize, usize); 5] = [
            ("terrain", 0, 0),
            ("meshes", 0, 0),
            ("textures", 0, 0),
            ("animations", 0, 0),
            ("effects", 0, 0),
        ];
        let mut pending_count = 0usize;
        let mut stalled = false;
        if let Some(ref sc) = scope && consented {
            let mut queue = world3d.pending.lock().expect("3D asset queue");
            queue.retain(|j| j.expires > now);
            for job in queue.iter().filter(|j| j.scope == *sc && j.reporter.character == id
                && j.viewer == viewer && region == Some(j.region)) {
                if !job.authorized(db)? { continue; }
                pending_count += 1;
                let cat = job.spec.kind.category();
                if let Some(entry) = categories.iter_mut().find(|(name, _, _)| *name == cat) {
                    entry.2 += 1;
                }
                let age = now - job.created;
                let lease_stalled = job
                    .lease
                    .as_ref()
                    .is_some_and(|l| now - l.claimed_at >= STALL_SECONDS);
                if age >= STALL_SECONDS || lease_stalled {
                    stalled = true;
                }
            }
        }
        if region_ready {
            categories[0].1 += 1;
            categories[0].2 += 1;
        } else if consented && region_spec.is_some() && source != "procedural" && pending_count == 0 {
            categories[0].2 += 1;
        }
        let ready: usize = categories.iter().map(|(_, r, _)| *r).sum();
        let total: usize = categories.iter().map(|(_, _, t)| *t).sum();
        let percent = if total == 0 {
            100
        } else {
            ((ready * 100) / total).min(100)
        };
        let state = if !consented {
            "consent_required"
        } else if source == "procedural" {
            "procedural"
        } else if stalled {
            "stalled"
        } else if pending_count == 0 && cached == Some(false) {
            "missing"
        } else if pending_count > 0 || (!region_ready && region_spec.is_some()) {
            "loading"
        } else {
            "ready"
        };

        Ok(Json(json!({
            "server": server,
            "region": region,
            "source": source,
            "build": build,
            "consented": consented,
            "region_ready": region_ready,
            "state": state,
            "stalled": stalled,
            "ready": ready,
            "total": total,
            "percent": percent,
            "pending": pending_count,
            "categories": categories.iter().map(|(name, r, t)| json!({
                "name": name,
                "ready": r,
                "total": t,
            })).collect::<Vec<_>>(),
        })))
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WantRequest {
    region: Option<u16>,
    assets: Vec<AssetSpec>,
    #[serde(default)]
    retry: bool,
}

pub async fn want(
    State(app): State<App>,
    Path(id): Path<i64>,
    headers: HeaderMap,
    Json(input): Json<WantRequest>,
) -> Result<Json<Value>> {
    let viewer = auth::csrf_user(&app, &headers).await?.id;
    if input.assets.len() > 256 || !input.assets.iter().all(AssetSpec::valid) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Invalid 3D asset request.",
        ));
    }
    let world3d = app.world3d.clone();
    app.db(move |db| {
        let row: Option<(String, Option<u16>)> = db
            .query_row(
                &format!(
                    "SELECT c.server,c.latest->>'region' FROM sroster_character c
                     JOIN sroster_installation i ON i.id=c.installation_id
                     WHERE c.id=?2 AND i.revoked_at IS NULL AND {VISIBLE}"
                ),
                params![viewer, id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((server, current_region)) = row else {
            return Err(ApiError(StatusCode::NOT_FOUND, "Resource unavailable."));
        };
        let region = input.region.or(current_region).filter(|r| *r != 0).ok_or(ApiError(
            StatusCode::CONFLICT, "Character position is unavailable for 3D assets.",
        ))?;
        if !input.assets.iter().all(|spec| spec.belongs_to_region(region)) {
            return Err(ApiError(StatusCode::BAD_REQUEST, "3D asset region does not match the scene."));
        }
        if !consent::has_consent(db, viewer, &server, region)? {
            return Err(ApiError(StatusCode::PRECONDITION_REQUIRED, "Confirm 3D scene asset transfer before requesting client files."));
        }
        let source = Scope::visible(db, viewer, id)?;
        let cache = match (&source, &world3d.cache_path) {
            (Some(_), Some(path)) => Some(open_cache(path)?),
            _ => None,
        };
        let mut results = Vec::with_capacity(input.assets.len());
        let mut to_queue = Vec::new();
        for spec in input.assets {
            if static_asset_path(&world3d, &server, &spec).is_some() {
                results.push(json!({ "kind": spec.kind, "key": spec.key, "status": "ready" }));
                continue;
            }
            if let (Some((sc, _)), Some(cache_db)) = (&source, &cache) {
                match cached_asset_ready(cache_db, sc, &spec)? {
                    Some(true) => {
                        results.push(json!({ "kind": spec.kind, "key": spec.key, "status": "ready" }));
                        continue;
                    }
                    Some(false) if !input.retry => {
                        results.push(json!({ "kind": spec.kind, "key": spec.key, "status": "missing" }));
                        continue;
                    }
                    _ => {}
                }
                to_queue.push((results.len(), spec.clone()));
                results.push(json!({ "kind": spec.kind, "key": spec.key, "status": "pending" }));
                continue;
            }
            results.push(json!({ "kind": spec.kind, "key": spec.key, "status": "unavailable" }));
        }
        if let Some((sc, reporter)) = source
            && !to_queue.is_empty()
        {
            let now = Utc::now().timestamp();
            let mut wake = false;
            {
                let mut queue = world3d.pending.lock().expect("3D asset queue");
                queue.retain(|job| job.expires > now);
                let mut owner_jobs = queue.iter().filter(|j| j.scope.owner == sc.owner).count();
                for (result, spec) in to_queue {
                    if let Some(existing) = queue
                        .iter_mut()
                        .find(|j| j.scope == sc && j.spec == spec && j.reporter == reporter && j.viewer == viewer && j.region == region)
                    {
                        if input.retry {
                            existing.created = now;
                            existing.expires = now + DEMAND_SECONDS;
                            existing.lease = None;
                            wake = true;
                        }
                    } else if queue.len() < MAX_QUEUE && owner_jobs < MAX_OWNER_QUEUE {
                        queue.push_back(PendingAsset {
                            scope: sc.clone(),
                            spec,
                            viewer,
                            reporter,
                            region,
                            created: now,
                            expires: now + DEMAND_SECONDS,
                            lease: None,
                        });
                        owner_jobs += 1;
                        wake = true;
                    } else {
                        results[result]["status"] = json!("busy");
                    }
                }
            }
            if wake {
                world3d.asset_demand.notify_waiters();
            }
        }
        Ok(Json(json!({ "assets": results })))
    })
    .await
}

async fn serve_asset(app: App, id: i64, spec: AssetSpec, requested_region: Option<u16>, headers: HeaderMap) -> Result<Response> {
    if !spec.valid() {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid 3D asset key."));
    }
    let viewer = auth::user(&app, &headers).await?.id;
    let world3d = app.world3d.clone();
    let kind = spec.kind;
    let bytes = app
        .db(move |db| {
            let scene: Option<(String, Option<u16>)> = db
                .query_row(
                    &format!(
                        "SELECT c.server,c.latest->>'region' FROM sroster_character c
                         JOIN sroster_installation i ON i.id=c.installation_id
                         WHERE c.id=?2 AND i.revoked_at IS NULL AND {VISIBLE}"
                    ),
                    params![viewer, id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let Some((server, current_region)) = scene else {
                return Err(ApiError(StatusCode::NOT_FOUND, "Resource unavailable."));
            };
            let region = requested_region.or(current_region).filter(|r| *r != 0).ok_or(ApiError(
                StatusCode::CONFLICT, "Character position is unavailable for 3D assets.",
            ))?;
            if !spec.belongs_to_region(region) {
                return Err(ApiError(StatusCode::BAD_REQUEST, "3D asset region does not match the scene."));
            }
            if !consent::has_consent(db, viewer, &server, region)? {
                return Err(ApiError(StatusCode::PRECONDITION_REQUIRED, "Confirm 3D scene asset transfer before opening client files."));
            }
            if let Some(path) = static_asset_path(&world3d, &server, &spec)
                && let Ok(data) = std::fs::read(path)
            {
                return Ok(Some(data));
            }
            if let Some((scope, _)) = Scope::visible(db, viewer, id)?
                && let Some(Some(data)) = read_cached_asset(&world3d, &scope, &spec)?
            {
                return Ok(Some(data));
            }
            Ok(None)
        })
        .await?;
    let Some(bytes) = bytes else {
        return Err(ApiError(StatusCode::NOT_FOUND, "3D asset unavailable."));
    };
    Ok(([(header::CONTENT_TYPE, kind.content_type())], bytes).into_response())
}

pub async fn region(
    State(app): State<App>,
    Path((id, region)): Path<(i64, u16)>,
    headers: HeaderMap,
) -> Result<Response> {
    serve_asset(
        app,
        id,
        AssetSpec::region(region),
        Some(region),
        headers,
    )
    .await
}

pub async fn blob(
    State(app): State<App>,
    Path((id, kind, key)): Path<(i64, String, String)>,
    Query(query): Query<StatusQuery>,
    headers: HeaderMap,
) -> Result<Response> {
    let kind = AssetKind::from_path(&kind)
        .ok_or(ApiError(StatusCode::BAD_REQUEST, "Unknown 3D asset kind."))?;
    serve_asset(app, id, AssetSpec { kind, key }, query.region, headers).await
}

#[derive(Deserialize)]
pub struct PublisherWait {
    #[serde(default)]
    wait: u64,
}

pub async fn publisher_next(
    State(app): State<App>,
    Query(query): Query<PublisherWait>,
    headers: HeaderMap,
    Json(target): Json<ReportTarget>,
) -> Result<Json<Value>> {
    let hash = installation_hash(&headers)?;
    let world3d = app.world3d.clone();
    let target = Arc::new(target);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(query.wait.min(4));

    loop {
        let notified = world3d.asset_demand.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();

        let (work, can_wait) = claim_assets(&app, target.clone(), hash.clone()).await?;
        if !work.is_empty() || !can_wait || tokio::time::Instant::now() >= deadline {
            return Ok(Json(json!(work)));
        }
        if tokio::time::timeout_at(deadline, notified).await.is_err() {
            return Ok(Json(json!([])));
        }
    }
}

async fn claim_assets(
    app: &App,
    target: Arc<ReportTarget>,
    hash: String,
) -> Result<(Vec<Work>, bool)> {
    let world3d = app.world3d.clone();
    app.db(move |db| {
        let Some((scope, reporter)) = Scope::publisher(db, &target, &hash)? else {
            return Ok((Vec::new(), false));
        };
        let now = Utc::now().timestamp();
        let mut queue = world3d.pending.lock().expect("3D asset queue");
        queue.retain(|job| job.expires > now);
        let mut batch = Vec::new();
        for job in queue.iter_mut().filter(|j| {
            j.scope == scope && j.reporter == reporter && j.lease.as_ref().is_none_or(|l| l.until <= now)
        }) {
            if !job.authorized(db)? {
                job.expires = now;
                continue;
            }
            let id = Uuid::new_v4();
            job.lease = Some(Lease {
                id,
                claimed_at: now,
                until: now + LEASE_SECONDS,
            });
            batch.push(Work {
                id,
                build: scope.build.clone(),
                kind: job.spec.kind,
                key: job.spec.key.clone(),
            });
            if batch.len() == MAX_BATCH {
                break;
            }
        }
        Ok((batch, true))
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssetUpload {
    #[serde(flatten)]
    target: ReportTarget,
    id: Uuid,
    #[serde(default)]
    data_base64: Option<String>,
}

pub async fn publisher_result(
    State(app): State<App>,
    headers: HeaderMap,
    Json(upload): Json<AssetUpload>,
) -> Result<StatusCode> {
    let hash = installation_hash(&headers)?;
    let world3d = app.world3d.clone();
    app.db(move |db| {
        let authority = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (scope, reporter) = Scope::publisher(&authority, &upload.target, &hash)?.ok_or(ApiError(
            StatusCode::CONFLICT,
            "3D asset source changed.",
        ))?;
        let now = Utc::now().timestamp();
        let (spec, region) = {
            let mut queue = world3d.pending.lock().expect("3D asset queue");
            let index = queue
                .iter()
                .position(|job| {
                    job.scope == scope
                        && job.reporter == reporter
                        && job.expires > now
                        && job.lease.as_ref().is_some_and(|l| {
                            l.id == upload.id && l.until > now
                        })
                })
                .ok_or(ApiError(
                    StatusCode::CONFLICT,
                    "3D asset request expired.",
                ))?;
            let job = &queue[index];
            if !job.authorized(&authority)? {
                queue.remove(index);
                return Err(ApiError(StatusCode::CONFLICT, "3D asset request expired."));
            }
            (job.spec.clone(), job.region)
        };
        let (decoded, ttl) = match upload.data_base64 {
            Some(b64) => {
                if b64.len() > spec.kind.max_bytes().div_ceil(3) * 4 {
                    return Err(ApiError(StatusCode::BAD_REQUEST, "3D asset exceeds limit."));
                }
                let bytes = STANDARD
                    .decode(&b64)
                    .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "Invalid 3D asset encoding."))?;
                let ttl = blob_ttl(spec.kind, region, &bytes)
                    .ok_or(ApiError(StatusCode::BAD_REQUEST, "Invalid 3D asset payload."))?;
                (Some(bytes), ttl)
            }
            None => (None, EMPTY_CACHE_SECONDS),
        };
        let path = world3d.cache_path.as_ref().ok_or(ApiError(
            StatusCode::SERVICE_UNAVAILABLE,
            "3D asset cache unavailable.",
        ))?;
        let mut cache = open_cache(path)?;
        let tx = cache
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| ApiError(StatusCode::SERVICE_UNAVAILABLE, "3D asset cache unavailable."))?;
        let expires = now.saturating_add(ttl);
        tx.execute(
            "INSERT INTO world3d_asset(key,kind,body,expires,at) VALUES(?1,?2,?3,?4,?5)
             ON CONFLICT(key) DO UPDATE SET kind=excluded.kind,body=excluded.body,
               expires=excluded.expires,at=excluded.at",
            params![
                scope.cache_key(&spec),
                spec.kind.as_str(),
                decoded,
                expires,
                now
            ],
        )
        .map_err(|_| ApiError(StatusCode::SERVICE_UNAVAILABLE, "3D asset cache unavailable."))?;
        tx.execute(
            "DELETE FROM world3d_asset WHERE expires<=?1 OR key IN (
               SELECT key FROM (
                 SELECT key, sum(coalesce(length(body),0)+128) OVER (ORDER BY at DESC,key) AS bytes
                 FROM world3d_asset
               ) WHERE bytes>?2)",
            params![now, CACHE_LIMIT],
        )
        .map_err(|_| ApiError(StatusCode::SERVICE_UNAVAILABLE, "3D asset cache unavailable."))?;
        tx.commit()
            .map_err(|_| ApiError(StatusCode::SERVICE_UNAVAILABLE, "3D asset cache unavailable."))?;
        authority.commit()?;
        let mut queue = world3d.pending.lock().expect("3D asset queue");
        queue.retain(|j| {
            !j.lease
                .as_ref()
                .is_some_and(|l| l.id == upload.id)
        });
        Ok(())
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BulkResultItem {
    id: Uuid,
    #[serde(default)]
    data_base64: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BulkExtraItem {
    kind: AssetKind,
    key: String,
    data_base64: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BulkAssetUpload {
    #[serde(flatten)]
    target: ReportTarget,
    #[serde(default)]
    results: Vec<BulkResultItem>,
    #[serde(default)]
    extras: Vec<BulkExtraItem>,
}

fn decode_bulk_upload(headers: &HeaderMap, body: Bytes) -> Result<BulkAssetUpload> {
    let is_gzip = headers
        .get(header::CONTENT_ENCODING)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|enc| enc.eq_ignore_ascii_case("gzip"));
    let json_bytes: Vec<u8> = if is_gzip {
        let mut decoder = GzDecoder::new(&body[..]).take(MAX_BULK_DECOMPRESSED_BYTES as u64 + 1);
        let mut out = Vec::new();
        decoder
            .read_to_end(&mut out)
            .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "Invalid 3D asset payload."))?;
        if out.len() > MAX_BULK_DECOMPRESSED_BYTES {
            return Err(ApiError(StatusCode::PAYLOAD_TOO_LARGE, "3D asset exceeds limit."));
        }
        out
    } else {
        body.to_vec()
    };
    let upload: BulkAssetUpload = serde_json::from_slice(&json_bytes)
        .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "Invalid 3D asset payload."))?;
    if upload.results.len() > MAX_BULK_RESULTS || upload.extras.len() > MAX_BULK_EXTRAS {
        return Err(ApiError(StatusCode::BAD_REQUEST, "3D asset exceeds limit."));
    }
    Ok(upload)
}

pub async fn publisher_results(
    State(app): State<App>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<Value>> {
    let hash = installation_hash(&headers)?;
    let upload = decode_bulk_upload(&headers, body)?;
    let world3d = app.world3d.clone();
    let (stored_results, stored_extras) = app
        .db(move |db| {
            let authority = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let (scope, reporter) = Scope::publisher(&authority, &upload.target, &hash)?.ok_or(
                ApiError(StatusCode::CONFLICT, "3D asset source changed."),
            )?;
            let now = Utc::now().timestamp();

            let mut to_store: Vec<(AssetSpec, Option<Vec<u8>>, i64)> = Vec::new();
            let mut completed_leases: Vec<Uuid> = Vec::new();
            let mut fulfilled_specs: Vec<AssetSpec> = Vec::new();

            {
                let mut queue = world3d.pending.lock().expect("3D asset queue");
                for item in &upload.results {
                    let Some(index) = queue.iter().position(|job| {
                        job.scope == scope
                            && job.reporter == reporter
                            && job.expires > now
                            && job.lease.as_ref().is_some_and(|l| l.id == item.id && l.until > now)
                    }) else {
                        continue;
                    };
                    if !queue[index].authorized(&authority)? {
                        queue.remove(index);
                        continue;
                    }
                    let spec = queue[index].spec.clone();
                    let region = queue[index].region;
                    let (decoded, ttl) = match &item.data_base64 {
                        Some(b64) => {
                            if b64.len() > spec.kind.max_bytes().div_ceil(3) * 4 {
                                continue;
                            }
                            let Ok(bytes) = STANDARD.decode(b64) else {
                                continue;
                            };
                            let Some(ttl) = blob_ttl(spec.kind, region, &bytes) else {
                                continue;
                            };
                            (Some(bytes), ttl)
                        }
                        None => (None, EMPTY_CACHE_SECONDS),
                    };
                    completed_leases.push(item.id);
                    fulfilled_specs.push(spec.clone());
                    to_store.push((spec, decoded, ttl));
                }
            }

            if completed_leases.is_empty() {
                return Err(ApiError(StatusCode::CONFLICT, "3D asset request expired."));
            }

            let stored_results = to_store.len();
            let mut stored_extras = 0usize;
            for extra in upload.extras {
                if extra.kind == AssetKind::Region || !valid_key(&extra.key) {
                    continue;
                }
                if extra.data_base64.len() > extra.kind.max_bytes().div_ceil(3) * 4 {
                    continue;
                }
                let Ok(bytes) = STANDARD.decode(&extra.data_base64) else {
                    continue;
                };
                let Some(ttl) = blob_ttl(extra.kind, 0, &bytes) else {
                    continue;
                };
                let spec = AssetSpec { kind: extra.kind, key: extra.key };
                fulfilled_specs.push(spec.clone());
                to_store.push((spec, Some(bytes), ttl));
                stored_extras += 1;
            }

            let path = world3d.cache_path.as_ref().ok_or(ApiError(
                StatusCode::SERVICE_UNAVAILABLE,
                "3D asset cache unavailable.",
            ))?;
            let mut cache = open_cache(path)?;
            let tx = cache
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|_| ApiError(StatusCode::SERVICE_UNAVAILABLE, "3D asset cache unavailable."))?;
            {
                let mut stmt = tx
                    .prepare(
                        "INSERT INTO world3d_asset(key,kind,body,expires,at) VALUES(?1,?2,?3,?4,?5)
                         ON CONFLICT(key) DO UPDATE SET kind=excluded.kind,body=excluded.body,
                           expires=excluded.expires,at=excluded.at",
                    )
                    .map_err(|_| ApiError(StatusCode::SERVICE_UNAVAILABLE, "3D asset cache unavailable."))?;
                for (spec, decoded, ttl) in &to_store {
                    let expires = now.saturating_add(*ttl);
                    stmt.execute(params![
                        scope.cache_key(spec),
                        spec.kind.as_str(),
                        decoded,
                        expires,
                        now
                    ])
                    .map_err(|_| ApiError(StatusCode::SERVICE_UNAVAILABLE, "3D asset cache unavailable."))?;
                }
            }
            tx.execute(
                "DELETE FROM world3d_asset WHERE expires<=?1 OR key IN (
                   SELECT key FROM (
                     SELECT key, sum(coalesce(length(body),0)+128) OVER (ORDER BY at DESC,key) AS bytes
                     FROM world3d_asset
                   ) WHERE bytes>?2)",
                params![now, CACHE_LIMIT],
            )
            .map_err(|_| ApiError(StatusCode::SERVICE_UNAVAILABLE, "3D asset cache unavailable."))?;
            tx.commit()
                .map_err(|_| ApiError(StatusCode::SERVICE_UNAVAILABLE, "3D asset cache unavailable."))?;
            authority.commit()?;

            let mut queue = world3d.pending.lock().expect("3D asset queue");
            queue.retain(|j| {
                if j.lease.as_ref().is_some_and(|l| completed_leases.contains(&l.id)) {
                    return false;
                }
                if j.scope == scope && fulfilled_specs.contains(&j.spec) {
                    return false;
                }
                true
            });
            Ok((stored_results, stored_extras))
        })
        .await?;
    Ok(Json(json!({ "stored": stored_results, "extras": stored_extras })))
}
