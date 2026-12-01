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
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{path::PathBuf, time::Duration};
use uuid::Uuid;

const MAX_QUEUE: usize = 512;
const MAX_OWNER_QUEUE: usize = 128;
const MAX_BATCH: usize = 16;
const DEMAND_SECONDS: i64 = 180;
const LEASE_SECONDS: i64 = 60;
const STALL_SECONDS: i64 = 25;
const EMPTY_CACHE_SECONDS: i64 = 300;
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
        && key.len() <= 180
        && !key.starts_with('/')
        && !key.ends_with('/')
        && !key.contains("..")
        && !key.contains("//")
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'/'))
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
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Scope {
    owner: i64,
    server: String,
    build: String,
}

impl Scope {
    fn cache_key(&self, spec: &AssetSpec) -> String {
        auth::digest(&format!(
            "world3d:{}:{}:{}:{}:{}",
            self.owner,
            self.server,
            self.build,
            spec.kind.as_str(),
            spec.key
        ))
    }

    fn visible(db: &Connection, viewer: i64, character: i64) -> Result<Option<(Self, String)>> {
        let row: Option<(i64, String, Option<String>)> = db
            .query_row(
                &format!(
                    "SELECT c.owner_id,c.server,c.latest->>'native_asset_build'
                     FROM sroster_character c
                     JOIN sroster_installation i ON i.id=c.installation_id
                     WHERE c.id=?2 AND i.revoked_at IS NULL AND {VISIBLE}"
                ),
                params![viewer, character],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let Some((owner, server, build)) = row else {
            return Ok(None);
        };
        let valid_build = build.filter(|b| hex_revision(b));
        Ok(valid_build.map(|b| {
            (
                Self {
                    owner,
                    server: server.clone(),
                    build: b,
                },
                server,
            )
        }))
    }

    fn publisher(db: &Connection, target: &ReportTarget, hash: &str) -> Result<Option<(Self, i64)>> {
        let (character, installation, _) = target.resolve(db, hash)?;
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
                installation,
            ))
        }))
    }
}

pub(crate) struct PendingAsset {
    scope: Scope,
    spec: AssetSpec,
    viewer: i64,
    character: i64,
    created: i64,
    expires: i64,
    lease: Option<Lease>,
}

struct Lease {
    id: Uuid,
    installation: i64,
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

fn read_static_asset(world3d: &World3d, server: &str, spec: &AssetSpec) -> Option<Vec<u8>> {
    let root = world3d.static_root.as_deref()?;
    let server_dir = safe_server_dir(root, server)?;
    if !spec.valid() {
        return None;
    }
    let ext = match spec.kind {
        AssetKind::Texture => "png",
        _ => "json",
    };
    let mut candidate = server_dir.join(spec.kind.as_str()).join(&spec.key);
    if candidate.extension().is_none() {
        candidate.set_extension(ext);
    }
    let canonical_root = server_dir.canonicalize().ok()?;
    let canonical = candidate.canonicalize().ok()?;
    if !canonical.starts_with(&canonical_root) || !canonical.is_file() {
        return None;
    }
    let meta = std::fs::metadata(&canonical).ok()?;
    if meta.len() as usize > spec.kind.max_bytes() {
        return None;
    }
    std::fs::read(&canonical).ok()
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

fn validate_blob(kind: AssetKind, bytes: &[u8]) -> bool {
    if bytes.is_empty() || bytes.len() > kind.max_bytes() {
        return false;
    }
    match kind {
        AssetKind::Texture => {
            bytes.get(..24).is_some_and(|h| {
                h.starts_with(b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR")
                    && h[16..24].chunks_exact(4).all(|n| {
                        let edge = u32::from_be_bytes(n.try_into().expect("four dimension bytes"));
                        (1..=2048).contains(&edge)
                    })
            }) && resvg::tiny_skia::Pixmap::decode_png(bytes).is_ok()
        }
        _ => serde_json::from_slice::<Value>(bytes)
            .ok()
            .is_some_and(|v| v.is_object()),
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
        let source_meta = describe_source(&world3d, &server, build.as_deref());
        let region_spec = region.map(|r| AssetSpec {
            kind: AssetKind::Region,
            key: format!("region-0x{r:04x}"),
        });
        let region_ready = match (&region_spec, &scope) {
            (Some(spec), _) if read_static_asset(&world3d, &server, spec).is_some() => true,
            (Some(spec), Some(sc)) => matches!(read_cached_asset(&world3d, sc, spec)?, Some(Some(_))),
            _ => false,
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
        if let Some(ref sc) = scope {
            let mut queue = world3d.pending.lock().expect("3D asset queue");
            queue.retain(|j| j.expires > now);
            for job in queue.iter().filter(|j| j.scope == *sc && j.character == id) {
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
        } else if region_spec.is_some() && source_meta["source"] != "procedural" && pending_count == 0 {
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
        } else if source_meta["source"] == "procedural" {
            "procedural"
        } else if stalled {
            "stalled"
        } else if pending_count > 0 || (!region_ready && region_spec.is_some()) {
            "loading"
        } else {
            "ready"
        };

        Ok(Json(json!({
            "server": server,
            "region": region,
            "source": source_meta["source"],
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
    if input.assets.len() > 64 || !input.assets.iter().all(AssetSpec::valid) {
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
        let region = input.region.or(current_region);
        let scope = Scope::visible(db, viewer, id)?.map(|(s, _)| s);
        let mut results = Vec::with_capacity(input.assets.len());
        let mut to_queue = Vec::new();
        for spec in input.assets {
            if read_static_asset(&world3d, &server, &spec).is_some() {
                results.push(json!({ "kind": spec.kind, "key": spec.key, "status": "ready" }));
                continue;
            }
            if let Some(ref sc) = scope {
                match read_cached_asset(&world3d, sc, &spec)? {
                    Some(Some(_)) => {
                        results.push(json!({ "kind": spec.kind, "key": spec.key, "status": "ready" }));
                        continue;
                    }
                    Some(None) if !input.retry => {
                        results.push(json!({ "kind": spec.kind, "key": spec.key, "status": "missing" }));
                        continue;
                    }
                    _ => {}
                }
                if world3d.cache_path.is_some() {
                    let consented = match region {
                        Some(r) => consent::has_consent(db, viewer, &server, r)?,
                        None => false,
                    };
                    if !consented {
                        return Err(ApiError(
                            StatusCode::PRECONDITION_REQUIRED,
                            "Confirm 3D scene asset transfer before requesting client files.",
                        ));
                    }
                    to_queue.push(spec.clone());
                    results.push(json!({ "kind": spec.kind, "key": spec.key, "status": "pending" }));
                    continue;
                }
            }
            results.push(json!({ "kind": spec.kind, "key": spec.key, "status": "unavailable" }));
        }
        if let Some(sc) = scope
            && !to_queue.is_empty()
        {
            let now = Utc::now().timestamp();
            let mut queue = world3d.pending.lock().expect("3D asset queue");
            queue.retain(|job| job.expires > now);
            let mut owner_jobs = queue.iter().filter(|j| j.scope.owner == sc.owner).count();
            for spec in to_queue {
                if let Some(existing) = queue
                    .iter_mut()
                    .find(|j| j.scope == sc && j.spec == spec)
                {
                    if input.retry {
                        existing.created = now;
                        existing.expires = now + DEMAND_SECONDS;
                        existing.lease = None;
                    }
                } else if queue.len() < MAX_QUEUE && owner_jobs < MAX_OWNER_QUEUE {
                    queue.push_back(PendingAsset {
                        scope: sc.clone(),
                        spec,
                        viewer,
                        character: id,
                        created: now,
                        expires: now + DEMAND_SECONDS,
                        lease: None,
                    });
                    owner_jobs += 1;
                }
            }
        }
        Ok(Json(json!({ "assets": results })))
    })
    .await
}

async fn serve_asset(app: App, id: i64, spec: AssetSpec, headers: HeaderMap) -> Result<Response> {
    if !spec.valid() {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid 3D asset key."));
    }
    let viewer = auth::user(&app, &headers).await?.id;
    let world3d = app.world3d.clone();
    let kind = spec.kind;
    let bytes = app
        .db(move |db| {
            let server: Option<String> = db
                .query_row(
                    &format!(
                        "SELECT c.server FROM sroster_character c
                         JOIN sroster_installation i ON i.id=c.installation_id
                         WHERE c.id=?2 AND i.revoked_at IS NULL AND {VISIBLE}"
                    ),
                    params![viewer, id],
                    |r| r.get(0),
                )
                .optional()?;
            let Some(server) = server else {
                return Err(ApiError(StatusCode::NOT_FOUND, "Resource unavailable."));
            };
            if let Some(data) = read_static_asset(&world3d, &server, &spec) {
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
        AssetSpec {
            kind: AssetKind::Region,
            key: format!("region-0x{region:04x}"),
        },
        headers,
    )
    .await
}

pub async fn blob(
    State(app): State<App>,
    Path((id, kind, key)): Path<(i64, String, String)>,
    headers: HeaderMap,
) -> Result<Response> {
    let kind = AssetKind::from_path(&kind)
        .ok_or(ApiError(StatusCode::BAD_REQUEST, "Unknown 3D asset kind."))?;
    serve_asset(app, id, AssetSpec { kind, key }, headers).await
}

pub async fn publisher_next(
    State(app): State<App>,
    headers: HeaderMap,
    Json(target): Json<ReportTarget>,
) -> Result<Json<Value>> {
    let hash = installation_hash(&headers)?;
    let world3d = app.world3d.clone();
    let work = app
        .db(move |db| {
            let Some((scope, installation)) = Scope::publisher(db, &target, &hash)? else {
                return Ok(Vec::new());
            };
            let now = Utc::now().timestamp();
            let mut queue = world3d.pending.lock().expect("3D asset queue");
            queue.retain(|job| job.expires > now);
            let mut batch = Vec::new();
            for job in queue.iter_mut().filter(|j| {
                j.scope == scope && j.lease.as_ref().is_none_or(|l| l.until <= now)
            }) {
                if Scope::visible(db, job.viewer, job.character)?
                    .map(|(s, _)| s)
                    .as_ref()
                    != Some(&scope)
                {
                    job.expires = now;
                    continue;
                }
                let id = Uuid::new_v4();
                job.lease = Some(Lease {
                    id,
                    installation,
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
            Ok(batch)
        })
        .await?;
    Ok(Json(json!(work)))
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
        let (scope, installation) = Scope::publisher(db, &upload.target, &hash)?.ok_or(ApiError(
            StatusCode::CONFLICT,
            "3D asset source changed.",
        ))?;
        let now = Utc::now().timestamp();
        let (spec, viewer, character) = {
            let queue = world3d.pending.lock().expect("3D asset queue");
            queue
                .iter()
                .find(|job| {
                    job.scope == scope
                        && job.expires > now
                        && job.lease.as_ref().is_some_and(|l| {
                            l.id == upload.id && l.installation == installation && l.until > now
                        })
                })
                .map(|j| (j.spec.clone(), j.viewer, j.character))
                .ok_or(ApiError(
                    StatusCode::CONFLICT,
                    "3D asset request expired.",
                ))?
        };
        if Scope::visible(db, viewer, character)?
            .map(|(s, _)| s)
            .as_ref()
            != Some(&scope)
        {
            let mut queue = world3d.pending.lock().expect("3D asset queue");
            queue.retain(|j| {
                !j.lease
                    .as_ref()
                    .is_some_and(|l| l.id == upload.id)
            });
            return Err(ApiError(
                StatusCode::CONFLICT,
                "3D asset request expired.",
            ));
        }
        let decoded = match upload.data_base64 {
            Some(b64) => {
                if b64.len() > spec.kind.max_bytes().div_ceil(3) * 4 {
                    return Err(ApiError(StatusCode::BAD_REQUEST, "3D asset exceeds limit."));
                }
                let bytes = STANDARD
                    .decode(&b64)
                    .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "Invalid 3D asset encoding."))?;
                if !validate_blob(spec.kind, &bytes) {
                    return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid 3D asset payload."));
                }
                Some(bytes)
            }
            None => None,
        };
        let path = world3d.cache_path.as_ref().ok_or(ApiError(
            StatusCode::SERVICE_UNAVAILABLE,
            "3D asset cache unavailable.",
        ))?;
        let mut cache = open_cache(path)?;
        let tx = cache
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| ApiError(StatusCode::SERVICE_UNAVAILABLE, "3D asset cache unavailable."))?;
        let expires = if decoded.is_some() {
            i64::MAX
        } else {
            now + EMPTY_CACHE_SECONDS
        };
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
