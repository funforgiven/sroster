//! Demand and private cache for 2D assets supplied by an authenticated publisher.

use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    auth,
    db::{ApiError, App, Result},
    roster::{ONLINE_SECONDS, VISIBLE},
    telemetry::{ReportTarget, hex_revision, installation_hash, label},
};

const MAX_QUEUE: usize = 512;
const MAX_BATCH: usize = 16;
const DEMAND_SECONDS: i64 = 120;
const LEASE_SECONDS: i64 = 85;
const MAX_OWNER_QUEUE: usize = 96;
const EMPTY_CACHE_SECONDS: i64 = 300;
const CACHE_LIMIT: i64 = 768 * 1024 * 1024;

#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Request {
    Icon {
        model: u32,
        code: Option<String>,
        name: Option<String>,
    },
    Terrain {
        cave: Option<u16>,
        column: u8,
        row: u8,
    },
}

impl Request {
    fn limits(&self) -> (usize, usize, u32) {
        match self {
            Self::Icon { .. } => (1, 64 * 1024, 128),
            Self::Terrain { cave: None, .. } => (1, 512 * 1024, 1024),
            Self::Terrain { cave: Some(_), .. } => (4, 512 * 1024, 1024),
        }
    }

    fn valid(&self) -> bool {
        match self {
            Self::Icon { model, code, name } => {
                *model > 0
                    && match (code, name) {
                        (Some(code), None) => label(code, 120),
                        (None, Some(name)) => label(name, 120),
                        _ => false,
                    }
            }
            Self::Terrain {
                cave: None,
                column,
                row,
            } => *row < 128 && (*column != 0 || *row != 0),
            Self::Terrain {
                cave: Some(region), ..
            } => *region >= 0x8000,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Scope {
    owner: i64,
    server: String,
    build: String,
}

impl Scope {
    pub(crate) fn build(&self) -> &str {
        &self.build
    }

    fn key(&self, request: &Request) -> String {
        auth::digest(
            &serde_json::to_string(&(self, request)).expect("Serialize native asset identity"),
        )
    }

    pub(crate) fn visible(db: &Connection, viewer: i64, character: i64) -> Result<Option<Self>> {
        let row: Option<(i64, String, Option<String>)> = db
            .query_row(
                &format!(
                    "SELECT c.owner_id,c.server,c.latest->>'native_asset_build'
                FROM sroster_character c JOIN sroster_installation i ON i.id=c.installation_id
                WHERE c.id=?2 AND i.revoked_at IS NULL AND {VISIBLE}"
                ),
                params![viewer, character],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        Ok(row.and_then(|(owner, server, build)| {
            Some(Self {
                owner,
                server,
                build: build.filter(|value| hex_revision(value))?,
            })
        }))
    }

    fn publisher(
        db: &Connection,
        target: &ReportTarget,
        hash: &str,
    ) -> Result<Option<(Self, i64)>> {
        let (character, installation, _) = target.resolve(db, hash)?;
        let row: Option<(i64, Option<String>)> = db
            .query_row(
                &format!(
                    "SELECT owner_id,latest->>'native_asset_build' FROM sroster_character
                WHERE id=?1 AND unixepoch(received_at)>=unixepoch()-{ONLINE_SECONDS}"
                ),
                [character],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        Ok(row.and_then(|(owner, build)| {
            Some((
                Self {
                    owner,
                    server: target.server.clone(),
                    build: build.filter(|value| hex_revision(value))?,
                },
                installation,
            ))
        }))
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Image {
    pub(crate) band: Option<[f64; 2]>,
    png: String,
}

impl Image {
    pub(crate) fn bytes(&self) -> Option<Vec<u8>> {
        STANDARD.decode(&self.png).ok()
    }
}

fn valid_images(request: &Request, images: &[Image]) -> bool {
    let (count, bytes, edge) = request.limits();
    let cave = matches!(request, Request::Terrain { cave: Some(_), .. });
    images.len() <= count
        && images.iter().enumerate().all(|(index, image)| {
            let band_ok = match image.band {
                None => images.len() == 1,
                Some([low, high]) => {
                    cave && (-1_000_000.0..=1_000_000.0).contains(&low)
                        && (-1_000_000.0..=1_000_000.0).contains(&high)
                        && low < high
                        && images[..index]
                            .iter()
                            .all(|entry| entry.band.is_some_and(|[a, b]| high <= a || b <= low))
                }
            };
            band_ok
                && image.png.len() <= bytes.div_ceil(3) * 4
                && image.bytes().is_some_and(|img| {
                    img.len() <= bytes
                        && img.get(..24).is_some_and(|h| {
                            h.starts_with(b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR")
                                && h[16..24].chunks_exact(4).all(|n| {
                                    let width = u32::from_be_bytes(
                                        n.try_into().expect("Four dimension bytes"),
                                    );
                                    (1..=edge).contains(&width)
                                })
                        })
                        && resvg::tiny_skia::Pixmap::decode_png(&img).is_ok()
                })
        })
}

struct Pending {
    scope: Scope,
    request: Request,
    viewer: i64,
    character: i64,
    expires: i64,
    lease: Option<Lease>,
}

struct Lease {
    id: Uuid,
    installation: i64,
    until: i64,
}

#[derive(Serialize)]
struct Work {
    id: Uuid,
    build: String,
    request: Request,
}

pub(crate) struct Assets {
    path: PathBuf,
    pending: Mutex<VecDeque<Pending>>,
}

fn storage_error() -> ApiError {
    ApiError(
        StatusCode::SERVICE_UNAVAILABLE,
        "Native asset cache unavailable.",
    )
}

impl Assets {
    pub(crate) fn configured() -> anyhow::Result<Option<Arc<Self>>> {
        std::env::var_os("SROSTER_DISCOVERED_ASSETS")
            .map(|path| Self::open(path.into()).map(Arc::new))
            .transpose()
    }

    pub(crate) fn open(path: PathBuf) -> anyhow::Result<Self> {
        let db = Connection::open(&path)?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL;
            CREATE TABLE IF NOT EXISTS asset(body TEXT NOT NULL, key TEXT PRIMARY KEY,
                 expires INTEGER NOT NULL, at INTEGER NOT NULL) WITHOUT ROWID;
            CREATE INDEX IF NOT EXISTS asset_age ON asset(at);",
        )?;
        Ok(Self {
            path,
            pending: Mutex::new(VecDeque::new()),
        })
    }

    fn db(path: PathBuf) -> Result<Connection> {
        let db = Connection::open(path).map_err(|_| storage_error())?;
        db.busy_timeout(Duration::from_secs(3))
            .map_err(|_| storage_error())?;
        Ok(db)
    }

    pub(crate) async fn read(
        &self,
        scope: &Scope,
        requests: Vec<Request>,
    ) -> Result<Vec<(Request, Option<Vec<Image>>)>> {
        let path = self.path.clone();
        let scope = scope.clone();
        tokio::task::spawn_blocking(move || {
            let db = Self::db(path)?;
            let mut select = db
                .prepare("SELECT body FROM asset WHERE key=?1 AND expires>unixepoch()")
                .map_err(|_| storage_error())?;
            requests
                .into_iter()
                .map(|request| {
                    let raw: Option<String> = select
                        .query_row([scope.key(&request)], |row| row.get(0))
                        .optional()
                        .map_err(|_| storage_error())?;
                    let images = raw
                        .map(|raw| serde_json::from_str(&raw).map_err(|_| storage_error()))
                        .transpose()?;
                    Ok((request, images))
                })
                .collect()
        })
        .await
        .map_err(|_| storage_error())?
    }

    pub(crate) fn demand(
        &self,
        scope: &Scope,
        viewer: i64,
        character: i64,
        requests: impl IntoIterator<Item = Request>,
    ) -> bool {
        let now = Utc::now().timestamp();
        let mut queue = self.pending.lock().expect("Native asset queue");
        queue.retain(|job| job.expires > now);
        let mut pending = false;
        let mut owner_jobs = queue
            .iter()
            .filter(|job| job.scope.owner == scope.owner)
            .count();
        for request in requests.into_iter().filter(Request::valid) {
            if queue
                .iter()
                .any(|job| job.scope == *scope && job.request == request)
            {
                pending = true;
            } else if queue.len() < MAX_QUEUE && owner_jobs < MAX_OWNER_QUEUE {
                queue.push_back(Pending {
                    scope: scope.clone(),
                    request,
                    viewer,
                    character,
                    expires: now + DEMAND_SECONDS,
                    lease: None,
                });
                owner_jobs += 1;
                pending = true;
            }
        }
        pending
    }

    fn claim(&self, db: &Connection, scope: &Scope, installation: i64) -> Result<Vec<Work>> {
        let now = Utc::now().timestamp();
        let mut queue = self.pending.lock().expect("Native asset queue");
        queue.retain(|job| job.expires > now);
        if queue.iter().any(|job| {
            job.scope == *scope && job.lease.as_ref().is_some_and(|lease| lease.until > now)
        }) {
            return Ok(Vec::new());
        }
        let mut work = Vec::new();
        for job in queue.iter_mut().filter(|job| {
            job.scope == *scope && job.lease.as_ref().is_none_or(|lease| lease.until <= now)
        }) {
            if Scope::visible(db, job.viewer, job.character)?.as_ref() != Some(scope) {
                job.expires = now;
                continue;
            }
            let id = Uuid::new_v4();
            job.lease = Some(Lease {
                id,
                installation,
                until: now + LEASE_SECONDS,
            });
            work.push(Work {
                id,
                build: scope.build.clone(),
                request: job.request.clone(),
            });
            if work.len() == MAX_BATCH {
                break;
            }
        }
        Ok(work)
    }

    fn commit(
        &self,
        app_db: &Connection,
        scope: &Scope,
        installation: i64,
        id: Uuid,
        images: Vec<Image>,
    ) -> Result<()> {
        let now = Utc::now().timestamp();
        let job = {
            let queue = self.pending.lock().expect("Native asset queue");
            queue
                .iter()
                .find(|job| {
                    job.scope == *scope
                        && job.expires > now
                        && job.lease.as_ref().is_some_and(|lease| {
                            lease.id == id
                                && lease.installation == installation
                                && lease.until > now
                        })
                })
                .map(|job| (job.request.clone(), job.viewer, job.character))
                .ok_or(ApiError(
                    StatusCode::CONFLICT,
                    "Native asset request expired.",
                ))?
        };
        let (request, viewer, character) = job;
        if Scope::visible(app_db, viewer, character)?.as_ref() != Some(scope) {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "Native asset request expired.",
            ));
        }
        if !valid_images(&request, &images) {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "Invalid native asset image.",
            ));
        }
        let mut queue = self.pending.lock().expect("Native asset queue");
        let now = Utc::now().timestamp();
        let index = queue
            .iter()
            .position(|job| {
                job.expires > now
                    && job
                        .lease
                        .as_ref()
                        .is_some_and(|lease| lease.id == id && lease.until > now)
            })
            .ok_or(ApiError(
                StatusCode::CONFLICT,
                "Native asset request expired.",
            ))?;
        let mut db = Self::db(self.path.clone())?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| storage_error())?;
        let body = serde_json::to_string(&images).map_err(|_| storage_error())?;
        let expires = if images.is_empty() {
            now + EMPTY_CACHE_SECONDS
        } else {
            i64::MAX
        };
        tx.execute("INSERT INTO asset(body,key,expires,at) VALUES(?1,?2,?3,?4)
            ON CONFLICT(key) DO UPDATE SET body=excluded.body,expires=excluded.expires,at=excluded.at",
            params![body, scope.key(&request), expires, now]).map_err(|_| storage_error())?;
        // The cache is expendable. Evict oldest insertions when the disk budget is met.
        tx.execute("DELETE FROM asset WHERE expires<=?1 OR key IN (
            SELECT key FROM (SELECT key, sum(length(body)+128) OVER (ORDER BY at DESC,key) AS bytes FROM asset)
            WHERE bytes>?2)", params![now, CACHE_LIMIT]).map_err(|_| storage_error())?;
        tx.commit().map_err(|_| storage_error())?;
        queue.remove(index);
        Ok(())
    }
}

pub(crate) async fn next(
    State(app): State<App>,
    headers: HeaderMap,
    Json(target): Json<ReportTarget>,
) -> Result<impl axum::response::IntoResponse> {
    let hash = installation_hash(&headers)?;
    let assets = app.native_assets.clone();
    let work = app
        .db(move |db| {
            let Some((scope, installation)) = Scope::publisher(db, &target, &hash)? else {
                return Ok(Vec::new());
            };
            assets.map_or(Ok(Vec::new()), |assets| {
                assets.claim(db, &scope, installation)
            })
        })
        .await?;
    Ok(Json(work))
}

#[derive(Deserialize)]
pub(crate) struct Completed {
    #[serde(flatten)]
    target: ReportTarget,
    id: Uuid,
    images: Vec<Image>,
}

pub(crate) async fn finish(
    State(app): State<App>,
    headers: HeaderMap,
    Json(result): Json<Completed>,
) -> Result<StatusCode> {
    let hash = installation_hash(&headers)?;
    let assets = app.native_assets.clone().ok_or_else(storage_error)?;
    app.db(move |db| {
        let (scope, installation) = Scope::publisher(db, &result.target, &hash)?.ok_or(
            ApiError(StatusCode::CONFLICT, "Native asset source changed."),
        )?;
        assets.commit(db, &scope, installation, result.id, result.images)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests;
