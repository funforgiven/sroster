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

use super::{
    Marker, MonsterMarker,
    coordinates::{MapArea, SECTION_WIDTH, outdoor_region},
    terrain::{CaveFloor, FloorRelation, Terrain},
};

const MAX_BYTES: u64 = 32 * 1024 * 1024;
const MAX_SPAWNS: usize = 100_000;
const VSRO_LOCALE: u8 = 22;
const MAX_AREA_MARKERS: usize = 128;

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

struct ServerSpawns {
    species: BTreeMap<u32, Species>,
    regions: HashMap<u16, Vec<(u32, usize)>>,
}

pub(crate) struct NearbySpawns {
    pub points: Vec<(u32, MonsterMarker)>,
    pub total: usize,
    pub unknown_floor: usize,
}

pub(crate) struct Catalog {
    servers: HashMap<String, ServerSpawns>,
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
            let mut regions = HashMap::<_, Vec<_>>::new();
            for (&model, group) in &species {
                for (index, point) in group.locations.iter().enumerate() {
                    regions.entry(point.region).or_default().push((model, index));
                }
            }
            ensure!(servers.insert(manifest.server, ServerSpawns { species, regions }).is_none(),
                "Duplicate monster spawn server");
        }
        Ok(Self { servers })
    }

    pub(crate) fn matches(&self, server: &str, locale: Option<u8>) -> bool {
        locale == Some(VSRO_LOCALE) && self.servers.contains_key(server)
    }

    pub(super) fn terrain_position(&self, server: &str, level: u8, model: u32, nest: u32) -> Option<super::monsters::Location> {
        let group = self.servers.get(server)?.species.get(&model).filter(|group| group.level == level)?;
        let index = group.locations.binary_search_by_key(&nest, |point| point.id).ok()?;
        let point = &group.locations[index];
        Some((point.region, point.x, point.y, Some(point.z)))
    }

    pub(super) fn browse(&self, server: &str, level: u8, model: Option<u32>, offset: u32,
        page_size: u32, terrain: Option<&Terrain>,
    ) -> (Vec<Value>, Vec<Value>) {
        let Some(server_spawns) = self.servers.get(server) else { return (vec![], vec![]) };
        let species = &server_spawns.species;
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

    pub(crate) fn nearby(
        &self, server: &str, region: u16, [x, y]: [f64; 2], radius: f64, floor: &CaveFloor<'_>,
    ) -> Option<NearbySpawns> {
        if region < 0x8000 && outdoor_region(x, y) != Some(region) {
            return None;
        }
        let data = self.servers.get(server)?;
        let space = MapArea::new(region, Some(x), Some(y));
        let radius = radius.max(SECTION_WIDTH);
        let mut unknown_floor = 0;
        let mut candidates = Vec::new();
        for nearby in space.regions() {
            for &(model, index) in data.regions.get(&nearby).into_iter().flatten() {
                let group = &data.species[&model];
                let point = &group.locations[index];
                let distance = (point.x - x).hypot(point.y - y);
                if distance > radius {
                    continue;
                }
                match floor.compare(Some(point.z)) {
                    FloorRelation::Same => candidates.push((distance, point.id, model, group, point)),
                    FloorRelation::Other => {}
                    FloorRelation::Unknown => unknown_floor += 1,
                }
            }
        }
        candidates.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let total = candidates.len();
        let points = candidates.into_iter().take(MAX_AREA_MARKERS).map(|(_, id, model, group, point)| {
            (id, MonsterMarker {
                position: Marker {
                    name: group.name.clone(), region: point.region, x: point.x, y: point.y, estimated: None,
                },
                level: Some(group.level), model: Some(model), z: Some(point.z),
            })
        }).collect();
        Some(NearbySpawns { points, total, unknown_floor })
    }
}

#[cfg(test)]
mod tests;
