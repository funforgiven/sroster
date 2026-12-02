//! Authorized 3D scene telemetry, viewer preferences, consent and native 3D asset streaming.

pub mod assets;
pub mod consent;
pub mod preferences;
pub mod scene;
#[cfg(test)]
mod tests;

use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use rusqlite::Connection;
use tokio::sync::Notify;

pub(crate) struct World3d {
    pub(crate) static_root: Option<PathBuf>,
    pub(crate) cache_path: Option<PathBuf>,
    pub(crate) pending: Mutex<VecDeque<assets::PendingAsset>>,
    pub(crate) asset_demand: Notify,
}

impl World3d {
    pub(crate) fn empty() -> Self {
        Self {
            static_root: None,
            cache_path: None,
            pending: Mutex::new(VecDeque::new()),
            asset_demand: Notify::new(),
        }
    }

    pub(crate) fn configured() -> anyhow::Result<Arc<Self>> {
        let static_root = std::env::var_os("SROSTER_3D_ASSETS")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from);
        if let Some(root) = &static_root {
            anyhow::ensure!(root.is_dir(), "SROSTER_3D_ASSETS must point to a directory.");
        }
        let cache_path = std::env::var_os("SROSTER_3D_DISCOVERED_ASSETS")
            .filter(|v| !v.is_empty())
            .or_else(|| std::env::var_os("SROSTER_DISCOVERED_ASSETS").filter(|v| !v.is_empty()))
            .map(PathBuf::from);
        if let Some(path) = &cache_path {
            let db = Connection::open(path)?;
            assets::init_cache_table(&db)?;
        }
        Ok(Arc::new(Self {
            static_root,
            cache_path,
            pending: Mutex::new(VecDeque::new()),
            asset_demand: Notify::new(),
        }))
    }

    #[cfg(test)]
    pub(crate) fn for_test(static_root: Option<PathBuf>, cache_path: Option<PathBuf>) -> Arc<Self> {
        if let Some(path) = &cache_path {
            let db = Connection::open(path).expect("open 3D test cache");
            assets::init_cache_table(&db).expect("init 3D test cache");
        }
        Arc::new(Self {
            static_root,
            cache_path,
            pending: Mutex::new(VecDeque::new()),
            asset_demand: Notify::new(),
        })
    }
}
