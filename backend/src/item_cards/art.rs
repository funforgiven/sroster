use std::{collections::HashMap, io::Read, path::{Path as FilePath, PathBuf}, sync::Arc};

use anyhow::{Context, ensure};
use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use rusqlite::params;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::io::AsyncReadExt;

use crate::{auth, db::{ApiError, App, Result}, native_assets, roster::VISIBLE, telemetry::label};

const MAX_MANIFEST_BYTES: u64 = 32 * 1024 * 1024;
const MAX_ICON_BYTES: u64 = 64 * 1024;

fn valid_digest(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: u8,
    sets: Vec<Set>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Set {
    server: String,
    #[serde(default)]
    public: bool,
    items: Vec<Asset>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Asset {
    model: u32,
    code: String,
    name: String,
    file: String,
}

struct Catalog {
    public: bool,
    models: HashMap<u32, Asset>,
}

pub(crate) struct Art {
    root: PathBuf,
    servers: HashMap<String, Catalog>,
}

impl Art {
    pub(crate) fn configured() -> anyhow::Result<Option<Arc<Self>>> {
        std::env::var_os("SROSTER_ITEM_ART")
            .map(|path| Self::load(FilePath::new(&path)).map(Arc::new)).transpose()
    }

    pub(crate) fn load(root: &FilePath) -> anyhow::Result<Self> {
        let root = root.canonicalize().context("Open Sroster item art directory")?;
        let manifest = root.join("manifest.json");
        ensure!(manifest.metadata()?.is_file(), "Item art manifest must be a regular file");
        let file = std::fs::File::open(manifest).context("Open Sroster item art manifest")?;
        let mut bytes = Vec::new();
        file.take(MAX_MANIFEST_BYTES + 1).read_to_end(&mut bytes)?;
        ensure!(bytes.len() as u64 <= MAX_MANIFEST_BYTES, "Item art manifest exceeds 32 MiB");
        let manifest: Manifest = serde_json::from_slice(&bytes).context("Parse Sroster item art manifest")?;
        ensure!(manifest.version == 1, "Unsupported item art manifest version");
        let mut servers = HashMap::new();
        for set in manifest.sets {
            ensure!(label(&set.server, 120), "Invalid item art server");
            let mut models = HashMap::new();
            for asset in set.items {
                ensure!(asset.model > 0 && label(&asset.name, 120) && label(&asset.code, 120)
                    && valid_digest(&asset.file),
                    "Invalid item art entry");
                ensure!(models.insert(asset.model, asset).is_none(), "Duplicate model in item art manifest");
            }
            ensure!(servers.insert(set.server, Catalog { public: set.public, models }).is_none(),
                "Duplicate server in item art manifest");
        }
        Ok(Self { root, servers })
    }

    pub(crate) fn key(
        &self, server: &str, model: u32, code: Option<&str>, name: Option<&str>, public: bool,
    ) -> Option<&str> {
        let catalog = self.servers.get(server)?;
        if public && !catalog.public {
            return None;
        }
        let asset = catalog.models.get(&model)?;
        let matches = match code {
            Some(code) => asset.code == code,
            None => name.is_some_and(|name| asset.name == name.trim()),
        };
        matches.then_some(asset.file.as_str())
    }

    pub(super) async fn lookup(
        &self, server: &str, model: u32, code: Option<&str>, name: Option<&str>, public: bool,
    ) -> Option<Vec<u8>> {
        self.read(self.key(server, model, code, name, public)?).await
    }

    pub(crate) async fn read(&self, key: &str) -> Option<Vec<u8>> {
        if !valid_digest(key) {
            return None;
        }
        let path = tokio::fs::canonicalize(self.root.join(format!("{key}.png"))).await.ok()?;
        if !path.starts_with(&self.root) || !tokio::fs::metadata(&path).await.ok()?.is_file() {
            return None;
        }
        let file = tokio::fs::File::open(path).await.ok()?;
        let mut bytes = Vec::new();
        file.take(MAX_ICON_BYTES + 1).read_to_end(&mut bytes).await.ok()?;
        let header = bytes.get(..24)?;
        if bytes.len() as u64 > MAX_ICON_BYTES || !header.starts_with(b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR")
            || format!("{:x}", Sha256::digest(&bytes)) != key
            || !header[16..24].chunks_exact(4).all(|n| {
                let [a,b,c,d] = n else { return false; };
                (1..=128).contains(&u32::from_be_bytes([*a,*b,*c,*d]))
            })
        {
            return None;
        }
        Some(bytes)
    }
}

pub(crate) fn response(png: Vec<u8>) -> Response {
    ([(header::CONTENT_TYPE, "image/png"),
        (header::HeaderName::from_static("cross-origin-resource-policy"), "same-origin")], png).into_response()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Identity {
    code: Option<String>,
    name: Option<String>,
}

pub async fn image(
    State(app): State<App>, Path((character, model)): Path<(i64, u32)>, headers: HeaderMap,
    Query(identity): Query<Identity>,
) -> Result<Response> {
    let user = auth::user(&app, &headers).await?;
    let server: String = app.db(move |db| {
        Ok(db.query_row(&format!("SELECT c.server FROM sroster_character c WHERE c.id=?2 AND {VISIBLE}"),
            params![user.id,character], |r| r.get(0))?)
    }).await?;
    let missing = || ApiError(StatusCode::NOT_FOUND, "Item icon unavailable.");
    if let Some(art) = &app.item_art {
        if let Some(icon) = art.lookup(&server, model, identity.code.as_deref(), identity.name.as_deref(), false).await {
            return Ok(response(icon));
        }
    }
    let (icon, pending) = discovered(&app, user.id, character, model, identity.code, identity.name).await?;
    if let Some(icon) = icon {
        return Ok(response(icon));
    }
    if pending {
        return Ok((StatusCode::ACCEPTED, [(header::RETRY_AFTER, "3")]).into_response());
    }
    Err(missing())
}

pub(super) async fn discovered(app: &App, viewer: i64, character: i64, model: u32,
    code: Option<String>, name: Option<String>) -> Result<(Option<Vec<u8>>, bool)> {
    let Some(assets) = &app.native_assets else { return Ok((None, false)); };
    let Some(scope) = app.db(move |db| native_assets::Scope::visible(db, viewer, character)).await? else {
        return Ok((None, false));
    };
    let name = if code.is_some() { None } else { name.map(|value| value.trim().to_owned()) };
    let request = native_assets::Request::Icon { model, code, name };
    match assets.read(&scope, vec![request.clone()]).await?.pop() {
        Some((_, Some(images))) => Ok((images.first().and_then(native_assets::Image::bytes), false)),
        _ => Ok((None, assets.demand(&scope, viewer, character, [request]))),
    }
}
