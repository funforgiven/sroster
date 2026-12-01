use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs::File,
    io::Read,
    path::Path,
    sync::Arc,
};

use anyhow::{Context, ensure};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::telemetry::label;

use super::{coordinates::outdoor_region, terrain::Terrain};

const MAX_BYTES: u64 = 32 * 1024 * 1024;
const MAX_SPAWNS: usize = 100_000;
const VSRO_LOCALE: u8 = 22;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: u8,
    server: String,
    locale: String,
    spawns: Vec<Spawn>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Spawn {
    id: u32,
    model: u32,
    name: String,
    level: u8,
    region: u16,
    x: f64,
    y: f64,
    z: f64,
}

struct Location {
    id: u32,
    region: u16,
    x: f64,
    y: f64,
    z: f64,
}

struct Species {
    name: String,
    level: u8,
    locations: Vec<Location>,
}

pub(crate) struct Catalog {
    servers: HashMap<String, BTreeMap<u32, Species>>,
}

impl Catalog {
    pub(crate) fn configured() -> anyhow::Result<Option<Arc<Self>>> {
        std::env::var_os("SROSTER_MONSTER_SPAWNS")
            .map(|path| Self::load(Path::new(&path)).map(Arc::new))
            .transpose()
    }

    fn load(root: &Path) -> anyhow::Result<Self> {
        let mut servers = HashMap::new();
        for entry in root.read_dir().context("Open Sroster monster spawn directory")? {
            let entry = entry?;
            if entry.path().extension().is_none_or(|extension| extension != "json") || !entry.file_type()?.is_file() {
                continue;
            }
            let mut bytes = Vec::new();
            File::open(entry.path())?.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
            ensure!(bytes.len() as u64 <= MAX_BYTES, "Monster spawn manifest exceeds 32 MiB");
            let manifest: Manifest = serde_json::from_slice(&bytes).context("Parse monster spawn manifest")?;
            ensure!(manifest.version == 1 && manifest.locale == "vSRO" && label(&manifest.server, 120)
                && manifest.server.trim() == manifest.server && manifest.spawns.len() <= MAX_SPAWNS,
                "Invalid monster spawn manifest");
            let mut species = BTreeMap::<u32, Species>::new();
            let mut ids = HashSet::new();
            for spawn in manifest.spawns {
                ensure!(spawn.id > 0 && ids.insert(spawn.id) && spawn.model > 0 && spawn.level > 0
                    && label(&spawn.name, 120)
                    && [spawn.x, spawn.y, spawn.z].iter().all(|n| n.abs() <= 1_000_000.)
                    && (spawn.region >= 0x8000 || outdoor_region(spawn.x, spawn.y) == Some(spawn.region)),
                    "Invalid monster spawn row");
                let group = species.entry(spawn.model).or_insert_with(|| Species {
                    name: spawn.name.clone(), level: spawn.level, locations: Vec::new(),
                });
                ensure!(group.name == spawn.name && group.level == spawn.level, "Inconsistent model metadata in spawn catalog");
                group.locations.push(Location { id: spawn.id, region: spawn.region, x: spawn.x, y: spawn.y, z: spawn.z });
            }
            for group in species.values_mut() {
                group.locations.sort_unstable_by_key(|location| location.id);
            }
            ensure!(servers.insert(manifest.server, species).is_none(), "Duplicate monster spawn server");
        }
        Ok(Self { servers })
    }

    pub(super) fn matches(&self, server: &str, locale: Option<u8>) -> bool {
        locale == Some(VSRO_LOCALE) && self.servers.contains_key(server)
    }

    pub(super) fn browse(&self, server: &str, level: u8, model: Option<u32>, offset: u32,
        page_size: u32, terrain: Option<&Terrain>,
    ) -> (Vec<Value>, Vec<Value>) {
        let Some(species) = self.servers.get(server) else { return (vec![], vec![]) };
        let mut groups: Vec<_> = species.iter().filter(|(_, group)| group.level == level).collect();
        groups.sort_by_cached_key(|(model, group)| (group.name.to_ascii_lowercase(), **model));
        let monsters = groups.into_iter().take(256).map(|(model, group)| json!({
            "model":model,"name":group.name,"area_count":group.locations.len()
        })).collect();
        let areas = model.and_then(|model| species.get(&model)).filter(|group| group.level == level)
            .into_iter().flat_map(|group| &group.locations).skip(offset as usize).take(page_size as usize + 1)
            .map(|point| {
                let floor = terrain.and_then(|terrain| terrain.cave_floor(server, point.region, Some(point.z)).bounds());
                json!({"spawn_id":point.id,"region":point.region,"x":point.x,"y":point.y,"z":point.z,"floor":floor,
                    "zone":null,"seen_at":null})
            }).collect();
        (monsters, areas)
    }
}

#[cfg(test)]
mod tests;
