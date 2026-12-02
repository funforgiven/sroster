use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::Duration,
};

use anyhow::{Context, ensure};
use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use tokio::{io::AsyncReadExt, process::Command, sync::Semaphore};

use super::super::terrain::Terrain;
use super::{Destination, Itinerary, Outcome, Scope, outdoor_region, publish_calculation, routes, scope};
use crate::{db::{App, Result}, live_measurements::Measurements, telemetry::label};

mod inspection;
mod replay;

#[cfg(test)]
mod tests;

pub(super) const MODE: &str = "job_ferries";
const ANY: &str = "allow_teleports";
const CONFIG_BYTES: u64 = 1024 * 1024;
const OUTPUT_BYTES: u64 = 512 * 1024;
const WORKER_TIME: Duration = Duration::from_secs(35);
const MAX_RIM_SPAN: f64 = 0.401;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    python: PathBuf,
    planner: PathBuf,
    datasets: Vec<DatasetSettings>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DatasetSettings {
    server: String,
    client_assets: PathBuf,
    ferries: Option<PathBuf>,
    teleports: Option<PathBuf>,
    caves: Option<PathBuf>,
    cave_teleports: Option<PathBuf>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CaveManifest {
    version: u8,
    server: String,
    locale: String,
    regions: Vec<u16>,
    #[serde(default)]
    labels: Vec<CaveLabel>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CaveLabel {
    region: u16,
    name: String,
}

#[derive(Default, Serialize)]
pub(super) struct Capabilities {
    job_ferries: bool,
    outdoor_walking: bool,
    outdoor_teleports: bool,
    cave_walking: bool,
    regional_teleports: bool,
    cave_regions: Vec<CaveChoice>,
}

#[derive(Serialize)]
struct CaveChoice {
    region: u16,
    name: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CatalogKind { Ferry, Outdoor, Regional }

impl CatalogKind {
    fn manifest_kind(self) -> Option<&'static str> {
        match self {
            Self::Ferry => None,
            Self::Outdoor => Some("outdoor_teleports"),
            Self::Regional => Some("cave_teleports"),
        }
    }
}

#[derive(Deserialize)]
struct TeleportManifest {
    version: u8,
    server: String,
    locale: String,
    kind: Option<String>,
    stations: Vec<Station>,
    links: Vec<Link>,
}

#[derive(Deserialize)]
struct Station {
    id: u32,
    code: String,
    name: String,
    boarding: Option<Destination>,
    arrival: Option<Destination>,
    #[serde(default)]
    crossings: Vec<PortalCrossing>,
}

#[derive(Clone, Deserialize)]
struct PortalCrossing {
    approach: Destination,
    trigger: Destination,
    rim: Option<[Destination; 2]>,
}

impl PortalCrossing {
    fn valid(&self) -> bool {
        let (approach, trigger) = (&self.approach, &self.trigger);
        gate_point(approach) && gate_point(trigger) && approach.cave_region() == trigger.cave_region()
            && approach.z.zip(trigger.z).is_some_and(|(z, next_z)| {
                let span = (approach.x - trigger.x).hypot(approach.y - trigger.y).hypot(z - next_z);
                0. < span && span <= MAX_RIM_SPAN
            })
    }

    fn same_points(&self, other: &Self) -> bool {
        replay::same_point(&self.approach, &other.approach) && replay::same_point(&self.trigger, &other.trigger)
    }
}

#[derive(Deserialize)]
struct Link {
    source: u32,
    destination: u32,
    gold: u32,
    level: Option<LevelRange>,
    without_job_transport: Option<bool>,
    #[serde(default)]
    replays: Vec<replay::Replay>,
}

#[derive(Deserialize)]
struct LevelRange { minimum: u16, maximum: u16 }

#[derive(Default, PartialEq)]
struct TravelState {
    level: Option<u16>,
    transport: Option<bool>,
}

impl Link {
    fn allowed(&self, player: &TravelState) -> bool {
        (self.without_job_transport != Some(true) || player.transport == Some(false))
            && self.level.as_ref().is_none_or(|range| player.level
                .is_some_and(|level| (range.minimum..=range.maximum).contains(&level)))
    }
}

struct TeleportQuote {
    fare: routes::TeleportFare,
    restriction: Link,
    boarding: Option<Destination>,
    arrival: Option<Destination>,
    crossings: Vec<PortalCrossing>,
}

struct TeleportCatalog {
    path: PathBuf,
    quotes: BTreeMap<String, BTreeMap<String, TeleportQuote>>,
}

struct Dataset {
    assets: PathBuf,
    outdoor: bool,
    ferries: Option<TeleportCatalog>,
    teleports: Option<TeleportCatalog>,
    caves: BTreeMap<u16, Option<String>>,
    cave_teleports: Option<TeleportCatalog>,
}

pub(crate) struct Planner {
    python: PathBuf,
    script: PathBuf,
    datasets: BTreeMap<String, Dataset>,
    slots: Arc<Semaphore>,
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> anyhow::Result<T> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)?.take(CONFIG_BYTES + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= CONFIG_BYTES, "Job route configuration is too large");
    Ok(serde_json::from_slice(&bytes)?)
}

fn ferry_code(raw: &str) -> bool {
    label(raw, 120)
        && raw.strip_prefix("GATE_NPC_").and_then(|rest| rest.rsplit_once("_FERRY"))
            .is_some_and(|(place, suffix)| {
                place.split('_').all(|part| !part.is_empty()
                    && part.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()))
                    && suffix.bytes().all(|b| b.is_ascii_digit())
            })
}

fn gate_code(raw: &str) -> bool {
    label(raw, 120) && raw.strip_prefix("GATE_").is_some_and(|value| value.split('_').all(|part| {
        !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
    }))
}

fn regional_code(raw: &str) -> bool {
    label(raw, 120) && raw.strip_prefix("GATE_").is_some_and(|value| {
        value.split(['_', '-']).all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_alphanumeric()))
    })
}

fn gate_point(point: &Destination) -> bool {
    point.z.is_some() && point.valid_coordinates()
        && (point.cave_region().is_some() || outdoor_region(point.x, point.y) == Some(point.region))
}

impl Dataset {
    fn has_section(&self, region: u16) -> bool {
        self.outdoor && self.assets.join(format!("navmesh/nv_{region:04x}.nvm")).is_file()
    }

    fn supports_region(&self, region: u16) -> bool {
        if region >= 0x8000 { self.caves.contains_key(&region) } else { self.has_section(region) }
    }

    fn regional_catalog(&self) -> Option<&TeleportCatalog> {
        self.cave_teleports.as_ref().filter(|catalog| self.regional_links(catalog).next().is_some())
    }

    fn regional_links<'a>(&'a self, catalog: &'a TeleportCatalog) -> impl Iterator<Item = [&'a Destination; 2]> {
        catalog.quotes.values().flat_map(BTreeMap::values).flat_map(move |quote| {
            let arrival = quote.arrival.as_ref().filter(|point| self.supports_region(point.region));
            let events = quote.crossings.iter().filter(move |event| self.supports_region(event.trigger.region))
                .map(|event| &event.approach);
            quote.boarding.iter().chain(events).filter_map(move |boarding| {
                self.supports_region(boarding.region).then_some([boarding, arrival?])
            })
        })
    }

    fn regional_fare(&self, source: &str, target: &str, before: &routes::Point, after: &routes::Point,
        player: &TravelState) -> Option<routes::TeleportFare> {
        let find = |from: &str, to: &str, departure: &routes::Point, arrival: &routes::Point| {
            [self.cave_teleports.as_ref(), self.teleports.as_ref()].into_iter().flatten()
                .find_map(|catalog| catalog.link_at(from, to, departure, arrival, player))
        };
        let mut fare = find(source, target, before, after)?.fare.clone();
        fare.reverse_gold = find(target, source, after, before).map(|quote| quote.restriction.gold);
        Some(fare)
    }

    fn walk_on_fare(&self, source: &str, target: &str, before: &routes::Point, after: &routes::Point,
        crossing: &PortalCrossing, player: &TravelState) -> Option<routes::TeleportFare> {
        let quote = self.cave_teleports.as_ref()?.link(source, target, player)?;
        let arrival = quote.arrival.as_ref()?;
        let board = &crossing.approach;
        (crossing.valid() && self.supports_region(crossing.trigger.region)
            && quote.crossings.iter().any(|event| event.same_points(crossing))
            && before.matches_region(board.region, board.position())
            && after.matches_region(arrival.region, arrival.position())).then(|| quote.fare.clone())
    }

    fn load(settings: DatasetSettings) -> anyhow::Result<Self> {
        ensure!(label(&settings.server, 120), "Invalid route dataset server name");
        ensure!(settings.client_assets.is_absolute(), "Use absolute paths for native route assets");
        let assets = settings.client_assets.canonicalize()?;
        ensure!(assets.is_dir(), "Native route asset directory is missing");
        let outdoor = assets.join("navmesh/object.ifo").is_file();
        ensure!(outdoor || settings.ferries.is_none() && settings.teleports.is_none(), "Outdoor route object index is missing");
        let ferries = settings.ferries.as_deref().map(|path| TeleportCatalog::load(path, &settings.server, CatalogKind::Ferry)).transpose()?;
        let teleports = settings.teleports.as_deref().map(|path| TeleportCatalog::load(path, &settings.server, CatalogKind::Outdoor)).transpose()?;
        let caves = settings.caves.as_deref().map(|path| CaveManifest::load(path, &settings.server)).transpose()?.unwrap_or_default();
        let cave_teleports = settings.cave_teleports.as_deref().map(|path| TeleportCatalog::load(path, &settings.server, CatalogKind::Regional)).transpose()?;
        ensure!(outdoor || !caves.is_empty(), "Configure outdoor or cave route geometry");
        ensure!(cave_teleports.is_none() || !caves.is_empty(), "Cave teleports require a matching cave geometry manifest");
        Ok(Self { assets, outdoor, ferries, teleports, caves, cave_teleports })
    }
}

impl CaveManifest {
    fn load(path: &Path, server: &str) -> anyhow::Result<BTreeMap<u16, Option<String>>> {
        ensure!(path.is_absolute(), "Use an absolute path for the cave manifest");
        let manifest: Self = read_json(path)?;
        ensure!(manifest.version == 1 && manifest.locale == "vSRO" && manifest.server == server,
            "The cave manifest must match its configured server");
        let count = manifest.regions.len();
        let mut regions = manifest.regions.into_iter().map(|region| (region, None)).collect::<BTreeMap<_, _>>();
        ensure!(count > 0 && regions.len() == count && regions.keys().all(|&region| region >= 0x8000),
            "Invalid or duplicate cave region");
        for entry in manifest.labels {
            let name = regions.get_mut(&entry.region).context("Cave label needs qualified geometry")?;
            ensure!(name.is_none() && entry.name.trim() == entry.name && label(&entry.name, 120),
                "Invalid or duplicate cave label");
            *name = Some(entry.name);
        }
        Ok(regions)
    }
}

impl TeleportCatalog {
    fn load(path: &Path, server: &str, kind: CatalogKind) -> anyhow::Result<Self> {
        ensure!(path.is_absolute(), "Use an absolute path for the teleport manifest");
        let path = path.canonicalize()?;
        let manifest: TeleportManifest = read_json(&path)?;
        ensure!(manifest.version == 1 && manifest.locale == "vSRO" && manifest.server == server
            && manifest.kind.as_deref() == kind.manifest_kind(),
            "The teleport manifest must match its configured server and route policy");
        ensure!(manifest.stations.len() <= 256 && !manifest.links.is_empty() && manifest.links.len() <= 256,
            "Invalid native teleport network size");
        let valid_code: fn(&str) -> bool = match kind {
            CatalogKind::Ferry => ferry_code,
            CatalogKind::Outdoor => gate_code,
            CatalogKind::Regional => regional_code,
        };
        let mut ids = BTreeMap::new();
        let mut codes = BTreeSet::new();
        for station in &manifest.stations {
            ensure!(station.id != 0 && valid_code(&station.code) && label(&station.name, 120)
                && ids.insert(station.id, station).is_none() && codes.insert(&station.code),
                "Invalid or duplicate native teleport station");
            if kind == CatalogKind::Regional {
                ensure!(station.boarding.as_ref().is_none_or(gate_point)
                    && station.arrival.as_ref().is_none_or(gate_point)
                    && (station.boarding.is_none() || station.crossings.is_empty())
                    && station.crossings.len() <= 4096
                    && station.crossings.iter().all(PortalCrossing::valid), "Invalid cave teleport geometry");
            }
        }
        let mut seen = BTreeSet::new();
        let mut quotes = BTreeMap::new();
        let mut event_sources = BTreeSet::new();
        for link in manifest.links {
            ensure!(link.source != link.destination && ids.contains_key(&link.source) && ids.contains_key(&link.destination)
                && seen.insert((link.source, link.destination))
                && (if kind != CatalogKind::Ferry {
                    link.without_job_transport.is_some() && link.level.as_ref().is_none_or(|range| range.minimum <= range.maximum)
                } else {
                    link.level.is_none() && link.without_job_transport.is_none()
                }), "Invalid or duplicate native teleport link");
            let source = ids[&link.source];
            let target = ids[&link.destination];
            if kind == CatalogKind::Regional {
                let arrival = target.arrival.as_ref().context("Cave teleport has no arrival point")?;
                ensure!(source.boarding.is_some() || !source.crossings.is_empty(), "Cave teleport has no departure point");
                ensure!(source.crossings.is_empty() || event_sources.insert(source.id),
                    "A walk-on teleport needs one directed destination");
                ensure!(arrival.cave_region().is_some()
                    || source.boarding.as_ref().and_then(Destination::cave_region).is_some()
                    || source.crossings.iter().any(|event| event.approach.cave_region().is_some()),
                    "Cave teleport has no cave endpoint");
            }
            ensure!(link.replays.len() <= 256 && link.replays.iter().all(|clip| {
                kind == CatalogKind::Regional && target.arrival.as_ref()
                    .is_some_and(|arrival| clip.verified_entry(&source.crossings, arrival).is_some())
            }), "Invalid recorded cave teleport");
            quotes.entry(source.code.clone()).or_insert_with(BTreeMap::new).insert(
                target.code.clone(), TeleportQuote {
                    fare: routes::TeleportFare::catalog(link.gold, &source.name, &target.name, None),
                    restriction: link,
                    boarding: source.boarding.clone(),
                    arrival: target.arrival.clone(),
                    crossings: source.crossings.clone(),
                },
            );
        }
        Ok(Self { path, quotes })
    }

    fn link(&self, source: &str, target: &str, player: &TravelState) -> Option<&TeleportQuote> {
        let quote = self.quotes.get(source)?.get(target)?;
        quote.restriction.allowed(player).then_some(quote)
    }

    fn link_at(&self, source: &str, target: &str, before: &routes::Point, after: &routes::Point,
        player: &TravelState) -> Option<&TeleportQuote> {
        let quote = self.link(source, target, player)?;
        let boarding = quote.boarding.as_ref()?;
        let arrival = quote.arrival.as_ref()?;
        (before.matches_region(boarding.region, boarding.position())
            && after.matches_region(arrival.region, arrival.position())).then_some(quote)
    }

    fn fare(&self, source: &str, target: &str, player: &TravelState) -> Option<routes::TeleportFare> {
        let mut fare = self.link(source, target, player)?.fare.clone();
        fare.reverse_gold = self.link(target, source, player).map(|quote| quote.restriction.gold);
        Some(fare)
    }
}

impl Planner {
    pub(crate) fn configured() -> anyhow::Result<Option<Arc<Self>>> {
        let Some(path) = std::env::var_os("SROSTER_JOB_ROUTE_CONFIG") else { return Ok(None) };
        let settings = read_json(Path::new(&path)).context("Read Job route configuration")?;
        Ok(Some(Arc::new(Self::from_settings(settings)?)))
    }

    fn from_settings(settings: Settings) -> anyhow::Result<Self> {
        ensure!(settings.python.is_absolute() && settings.planner.is_absolute(),
            "Use absolute paths for the Job route interpreter and worker");
        let python = settings.python.canonicalize()?;
        let script = settings.planner.canonicalize()?;
        ensure!(python.is_file() && script.is_file(), "Job route interpreter or worker is missing");
        let mut datasets = BTreeMap::new();
        ensure!(!settings.datasets.is_empty(), "Configure at least one Job route dataset");
        for config in settings.datasets {
            let server = config.server.clone();
            ensure!(datasets.insert(server, Dataset::load(config)?).is_none(), "Duplicate Job route server");
        }
        Ok(Self { python, script, datasets, slots: Arc::new(Semaphore::new(2)) })
    }

    pub(super) fn capabilities(&self, server: &str, start: &Destination) -> Capabilities {
        let Some(dataset) = self.datasets.get(server) else { return Capabilities::default() };
        let outdoor = start.cave_region().is_none() && dataset.has_section(start.region);
        let regional = dataset.regional_catalog().filter(|_| dataset.supports_region(start.region));
        let mut connected: BTreeSet<_> = regional.into_iter().flat_map(|catalog| dataset.regional_links(catalog))
            .flatten().filter_map(Destination::cave_region).collect();
        if let Some(region) = start.cave_region().filter(|_| regional.is_some()) {
            connected.insert(region);
        }
        let cave_regions = connected.into_iter().filter_map(|region| {
            Some(CaveChoice { region, name: dataset.caves.get(&region)?.clone() })
        }).collect();
        Capabilities {
            job_ferries: outdoor && dataset.ferries.is_some(),
            outdoor_walking: outdoor,
            outdoor_teleports: outdoor && dataset.teleports.is_some(),
            cave_walking: dataset.caves.contains_key(&start.region),
            regional_teleports: regional.is_some(),
            cave_regions,
        }
    }

    pub(super) fn supports(&self, server: &str, start: &Destination, mode: &str, destination: &Destination, itinerary: Option<&Itinerary>) -> bool {
        let Some(dataset) = self.datasets.get(server) else { return false };
        let mut points = std::iter::once(destination).chain(itinerary.into_iter().flat_map(Itinerary::points));
        if mode == ANY && itinerary.is_some() && dataset.regional_catalog().is_some() {
            return dataset.supports_region(start.region) && points.all(|point| {
                dataset.supports_region(point.region)
                    && (point.cave_region().is_some() || outdoor_region(point.x, point.y) == Some(point.region))
            });
        }
        if let Some(region) = start.cave_region() {
            return mode == "walking" && itinerary.is_some() && dataset.caves.contains_key(&region)
                && points.all(|point| point.region == region);
        }
        let allowed = match mode {
            MODE => dataset.ferries.is_some(),
            ANY => dataset.teleports.is_some(),
            "walking" => true,
            _ => false,
        };
        allowed && dataset.has_section(start.region)
            && points.all(|point| outdoor_region(point.x, point.y) == Some(point.region) && dataset.has_section(point.region))
    }

    async fn solve(&self, job: &Pending) -> Stored {
        let has_replays = job.regional && self.datasets.get(&job.server)
            .and_then(Dataset::regional_catalog).is_some_and(|catalog| {
                catalog.quotes.values().flat_map(BTreeMap::values)
                    .any(|gate| !gate.restriction.replays.is_empty() && gate.restriction.allowed(&job.travel))
            });
        if has_replays {
            let recorded = self.outcome(job, self.solve_with(job, "--replay-walk-on").await);
            if recorded.state == "ready" {
                return recorded;
            }
        }
        self.outcome(job, self.solve_with(job, "--preview-walk-on").await)
    }

    async fn solve_with(&self, job: &Pending, walk_on_mode: &str) -> Option<WorkerReply> {
        let dataset = self.datasets.get(&job.server)?;
        let mut command = Command::new(&self.python);
        command.env_clear().stdin(Stdio::null()).stderr(Stdio::null()).stdout(Stdio::piped())
            .kill_on_drop(true)
            .args(["-E", "-s", "-B", "-X", "utf8"]).arg(&self.script)
            .arg("--client-assets").arg(&dataset.assets)
            .arg(format!("--server={}", job.server));
        match job.mode.as_str() {
            MODE => { command.arg("--ferries").arg(&dataset.ferries.as_ref()?.path); }
            ANY => {
                if job.regional {
                    command.arg("--regional").arg(&dataset.regional_catalog()?.path).arg(walk_on_mode);
                    if let Some(outdoor) = &dataset.teleports {
                        command.arg("--outdoor-network").arg(&outdoor.path);
                    }
                } else {
                    command.arg("--teleports").arg(&dataset.teleports.as_ref()?.path);
                }
                if let Some(level) = job.travel.level {
                    command.arg("--level").arg(level.to_string());
                }
                if job.travel.transport == Some(false) {
                    command.arg("--without-job-transport");
                }
            }
            _ => {
                if let Some(region) = job.start.cave_region() {
                    command.arg("--cave").arg(region.to_string());
                } else {
                    command.arg("--walking-only");
                }
            }
        }
        route_point(&mut command, "--start", &job.start, job.regional);
        for stop in &job.stops {
            route_point(&mut command, "--stop", stop, job.regional);
        }
        route_point(&mut command, "--end", &job.destination, job.regional);
        let mut child = command.spawn().ok()?;
        let mut reader = child.stdout.take()?.take(OUTPUT_BYTES + 1);
        let remaining = Duration::from_secs(job.expires.saturating_sub(Utc::now().timestamp()).max(0) as u64);
        tokio::time::timeout(WORKER_TIME.min(remaining), async {
            let mut bytes = Vec::new();
            reader.read_to_end(&mut bytes).await.ok()?;
            if bytes.len() as u64 > OUTPUT_BYTES || !child.wait().await.ok()?.success() {
                return None;
            }
            serde_json::from_slice(&bytes).ok()
        }).await.ok().flatten()
    }

    fn outcome(&self, job: &Pending, reply: Option<WorkerReply>) -> Stored {
        let unavailable = Stored::with_status("unavailable");
        let Some(reply) = reply else { return unavailable };
        match (reply.status, reply.script, reply.inspection, reply.walk_on_steps) {
            (Outcome::Ready, Some(script), None, steps) => {
                let Some(dataset) = self.datasets.get(&job.server) else { return unavailable };
                let Some((fares, walk_on)) = checked_fares(dataset, job, &script, steps) else { return unavailable };
                Stored { state: "ready", script: Some(script), fares, preview: None, walk_on }
            }
            (Outcome::Ready, None, Some(route), steps) if job.regional && job.mode == ANY && steps.is_empty() => {
                let Some(preview) = self.datasets.get(&job.server)
                    .and_then(|dataset| route.checked_preview(dataset, job))
                    .and_then(|preview| serde_json::to_string(&preview).ok()) else { return unavailable };
                Stored { preview: Some(preview), ..Stored::with_status("ready") }
            }
            (Outcome::NoPath, None, None, steps) if steps.is_empty() => Stored::with_status("no_path"),
            _ => unavailable,
        }
    }
}

fn route_point(command: &mut Command, flag: &str, point: &Destination, regional: bool) {
    command.arg(flag);
    if regional {
        command.arg(point.region.to_string());
    }
    command.args(point.xy().map(|value| value.to_string()));
    if let Some(z) = point.z {
        command.arg(z.to_string());
    }
}

fn checked_fares(dataset: &Dataset, job: &Pending, script: &str, lines: Vec<routes::WalkOnLines>)
    -> Option<(Option<String>, Option<String>)> {
    let (steps, replay_fares): (Vec<_>, Vec<_>) = replay::verified_steps(dataset, job, script, lines)?.into_iter().unzip();
    let mut preview = routes::parse_with_walk_on(script, &steps).ok()?;
    if !preview.is_native_route(matches!(job.mode.as_str(), MODE | ANY)) {
        return None;
    }
    let fares = if job.regional {
        if !preview.matches_regional_itinerary(job.start.regional_position(), job.stops.iter().map(Destination::regional_position),
            job.destination.regional_position(), |region| dataset.supports_region(region)) {
            return None;
        }
        preview.regional_fares(|source, target, line, before, after| {
            if let Some(index) = steps.iter().position(|step| step.lines.entry_line == line) {
                Some(replay_fares[index].clone())
            } else {
                dataset.regional_fare(source, target, before, after, &job.travel)
            }
        })?
    } else {
        if !preview.matches_itinerary(job.start.cave_region(), job.start.position(), job.stops.iter().map(Destination::position),
            job.destination.position()) {
            return None;
        }
        let catalog = match job.mode.as_str() {
            ANY => dataset.teleports.as_ref(),
            MODE => dataset.ferries.as_ref(),
            _ => return Some((None, None)),
        }?;
        preview.teleport_pairs().map(|(source, target)| {
            catalog.fare(source, target, &job.travel).map(Some)
        }).collect::<Option<Vec<_>>>()?
    };
    if !preview.apply_teleport_fares(&fares) {
        return None;
    }
    let fares = (!fares.is_empty()).then(|| serde_json::to_string(&fares).expect("serialize fare quotes"));
    let walk_on = (!steps.is_empty()).then(|| serde_json::to_string(&steps).expect("serialize recorded crossings"));
    Some((fares, walk_on))
}

fn travel_state(db: &Connection, measurements: &Measurements, actor: &Scope, character: i64) -> Result<TravelState> {
    let live = measurements.current_values(db, character)?;
    let level = live.as_ref().and_then(|sample| sample.values.get("level")).and_then(serde_json::Value::as_u64)
        .or_else(|| actor.report["level"].as_u64()).and_then(|n| u16::try_from(n).ok()).filter(|&n| n > 0);
    let transport = if let Some((_, pets)) = measurements.current_pets(db, character)? {
        pets.job_transport_present()
    } else if actor.report["job_goods"]["transport_units"].as_u64().is_some_and(|n| n > 0) {
        Some(true)
    } else {
        crate::activity::job_transport_present(db, character)?
    };
    Ok(TravelState { level, transport })
}

pub(super) fn reporter_position(db: &Connection, measurements: &Measurements, scope: &Scope, character: i64)
    -> Result<Option<Destination>>
{
    if !scope.online() {
        return Ok(None);
    }
    let position = measurements.current_position(db, character)?.map(|point| Destination {
        region: point.region, x: point.x, y: point.y, z: Some(point.z),
    }).or_else(|| Some(Destination {
        x: scope.report["x"].as_f64()?, y: scope.report["y"].as_f64()?, z: Some(scope.report["z"].as_f64()?),
        region: u16::try_from(scope.report["region"].as_u64()?).ok()?,
    }));
    Ok(position.filter(|point| point.valid_coordinates()
        && (point.cave_region().is_some() || outdoor_region(point.x, point.y) == Some(point.region))))
}

#[derive(PartialEq)]
struct CaveStanding {
    region: u16,
    floor: Option<[f64; 2]>,
}

fn cave_standing(terrain: Option<&Terrain>, server: &str, position: &Destination) -> Option<CaveStanding> {
    let region = position.cave_region()?;
    let floor = terrain.and_then(|terrain| terrain.standing_floor(server, region, position.z))
        .and_then(|floor| floor.bounds);
    Some(CaveStanding { region, floor })
}

struct Pending {
    id: String,
    actor: i64,
    character: i64,
    installation: i64,
    account: Option<i64>,
    server: String,
    session: Option<String>,
    mode: String,
    regional: bool,
    cave: Option<CaveStanding>,
    travel: TravelState,
    start: Destination,
    stops: Vec<Destination>,
    destination: Destination,
    dispatched: i64,
    expires: i64,
}

#[derive(Deserialize)]
struct WorkerReply {
    status: Outcome,
    script: Option<String>,
    inspection: Option<inspection::Route>,
    #[serde(default)]
    walk_on_steps: Vec<routes::WalkOnLines>,
}

struct Stored {
    state: &'static str,
    script: Option<String>,
    fares: Option<String>,
    preview: Option<String>,
    walk_on: Option<String>,
}

impl Stored {
    fn with_status(state: &'static str) -> Self {
        Self { state, script: None, fares: None, preview: None, walk_on: None }
    }
}

async fn claim(app: &App, planner: Arc<Planner>) -> Result<Option<Pending>> {
    let measurements = app.live_measurements.clone();
    let terrain = app.terrain.clone();
    let (job, changed) = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let now = Utc::now().timestamp();
        let queued: Option<(String, i64, i64, i64, Option<i64>, String, i64, String, Option<String>)> = tx.query_row(
            "SELECT id,actor,character,installation,account,destination,expires,mode,itinerary FROM native_route_requests
             WHERE (mode='job_ferries' OR itinerary IS NOT NULL) AND status='queued' AND expires>?1
             ORDER BY created,id LIMIT 1",
            [now],
            |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?,r.get(7)?,r.get(8)?)),
        ).optional()?;
        let Some((id, actor, character, installation, account, raw, expires, mode, raw_itinerary)) = queued else {
            return Ok((None, None));
        };
        let visible = scope(&tx, actor, character)?;
        let position = match visible.as_ref() {
            Some(current) => reporter_position(&tx, &measurements, current, character)?,
            None => None,
        };
        let travel = match visible.as_ref().filter(|_| mode == ANY) {
            Some(current) => travel_state(&tx, &measurements, current, character)?,
            None => TravelState::default(),
        };
        let destination = serde_json::from_str::<Destination>(&raw).ok();
        let job = visible.zip(position).zip(destination).and_then(|((current, observed), destination)| {
            let itinerary = raw_itinerary.as_deref().map(serde_json::from_str::<Itinerary>).transpose().ok()?;
            if current.installation != installation || current.account != account
                || !matches!(mode.as_str(), MODE | ANY | "walking")
                || !planner.supports(&current.server, &observed, &mode, &destination, itinerary.as_ref()) {
                return None;
            }
            let cave = cave_standing(terrain.as_deref(), &current.server, &observed);
            let regional = mode == ANY && itinerary.is_some() && planner.datasets[&current.server].regional_catalog().is_some();
            let plan = itinerary.unwrap_or_default();
            let start = plan.start.unwrap_or(observed);
            Some(Pending {
                id: id.clone(), actor, character, installation, account, server: current.server, mode, regional, cave, start, travel,
                stops: plan.stops, destination, session: current.session,
                dispatched: now, expires,
            })
        });
        if job.is_some() {
            tx.execute("UPDATE native_route_requests SET status='running',dispatched=?2 WHERE id=?1", params![id, now])?;
        } else {
            tx.execute("UPDATE native_route_requests SET status='cancelled' WHERE id=?1", [id])?;
        }
        tx.commit()?;
        Ok((job, Some((actor, character))))
    }).await?;
    if let Some((actor, character)) = changed {
        publish_calculation(app, actor, character);
    }
    Ok(job)
}

async fn complete(app: &App, job: Pending, output: Stored) -> Result<()> {
    let (actor, character) = (job.actor, job.character);
    let measurements = app.live_measurements.clone();
    let terrain = app.terrain.clone();
    let changed = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let valid = if let Some(current) = scope(&tx, job.actor, job.character)? {
            current.installation == job.installation && current.account == job.account && current.server == job.server
                && current.session == job.session
                && reporter_position(&tx, &measurements, &current, job.character)?.is_some_and(|position| {
                    cave_standing(terrain.as_deref(), &current.server, &position) == job.cave
                })
                && (job.mode != ANY || travel_state(&tx, &measurements, &current, job.character)? == job.travel)
        } else { false };
        let output = if valid { output } else { Stored::with_status("cancelled") };
        let changed = tx.execute("UPDATE native_route_requests SET status=?3,script=?4,teleport_fares=?5,walk_on_preview=?6,walk_on_steps=?7
            WHERE id=?1 AND (mode='job_ferries' OR itinerary IS NOT NULL) AND status='running'
                AND dispatched=?2 AND expires>unixepoch()",
            params![job.id, job.dispatched, output.state, output.script, output.fares, output.preview, output.walk_on])?;
        tx.commit()?;
        Ok(changed)
    }).await?;
    if changed != 0 {
        publish_calculation(app, actor, character);
    }
    Ok(())
}

pub(crate) async fn run(app: App) {
    let Some(planner) = app.job_routes.clone() else { return };
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tick.tick().await;
        let Ok(permit) = planner.slots.clone().try_acquire_owned() else { continue };
        let Ok(Some(job)) = claim(&app, planner.clone()).await else { continue };
        let (app, planner) = (app.clone(), planner.clone());
        tokio::spawn(async move {
            let _permit = permit;
            let output = planner.solve(&job).await;
            let _ = complete(&app, job, output).await;
        });
    }
}
