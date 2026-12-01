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
use serde::Deserialize;
use tokio::{io::AsyncReadExt, process::Command, sync::Semaphore};

use super::{Destination, Itinerary, Outcome, Scope, outdoor_region, routes, scope};
use crate::{db::{App, Result}, roster::ONLINE_SECONDS, telemetry::label};

#[cfg(test)]
mod tests;

pub(super) const MODE: &str = "job_ferries";
const ANY: &str = "allow_teleports";
const CONFIG_BYTES: u64 = 1024 * 1024;
const OUTPUT_BYTES: u64 = 512 * 1024;
const WORKER_TIME: Duration = Duration::from_secs(35);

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
    ferries: PathBuf,
    teleports: Option<PathBuf>,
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
}

#[derive(Deserialize)]
struct Link {
    source: u32,
    destination: u32,
    gold: u32,
    level: Option<LevelRange>,
    without_job_transport: Option<bool>,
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
}

struct TeleportCatalog {
    path: PathBuf,
    quotes: BTreeMap<String, BTreeMap<String, TeleportQuote>>,
}

struct Dataset {
    assets: PathBuf,
    ferries: TeleportCatalog,
    teleports: Option<TeleportCatalog>,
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

impl Dataset {
    fn has_section(&self, region: u16) -> bool {
        self.assets.join(format!("navmesh/nv_{region:04x}.nvm")).is_file()
    }

    fn load(settings: DatasetSettings) -> anyhow::Result<Self> {
        ensure!(label(&settings.server, 120), "Invalid Job route server name");
        ensure!(settings.client_assets.is_absolute(), "Use absolute paths for outdoor route assets");
        let assets = settings.client_assets.canonicalize()?;
        ensure!(assets.join("navmesh/object.ifo").is_file(), "Job route object index is missing");
        let ferries = TeleportCatalog::load(&settings.ferries, &settings.server, false)?;
        let teleports = settings.teleports.as_deref().map(|path| TeleportCatalog::load(path, &settings.server, true)).transpose()?;
        Ok(Self { assets, ferries, teleports })
    }
}

impl TeleportCatalog {
    fn load(path: &Path, server: &str, outdoor: bool) -> anyhow::Result<Self> {
        ensure!(path.is_absolute(), "Use an absolute path for the teleport manifest");
        let path = path.canonicalize()?;
        let manifest: TeleportManifest = read_json(&path)?;
        ensure!(manifest.version == 1 && manifest.locale == "vSRO" && manifest.server == server
            && manifest.kind.as_deref() == outdoor.then_some("outdoor_teleports"),
            "The teleport manifest must match its configured server and route policy");
        ensure!(manifest.stations.len() <= 256 && !manifest.links.is_empty() && manifest.links.len() <= 256,
            "Invalid native teleport network size");
        let valid_code: fn(&str) -> bool = if outdoor { gate_code } else { ferry_code };
        let mut ids = BTreeMap::new();
        let mut codes = BTreeSet::new();
        for station in &manifest.stations {
            ensure!(station.id != 0 && valid_code(&station.code) && label(&station.name, 120)
                && ids.insert(station.id, station).is_none() && codes.insert(&station.code),
                "Invalid or duplicate native teleport station");
        }
        let mut seen = BTreeSet::new();
        let mut quotes = BTreeMap::new();
        for link in manifest.links {
            ensure!(link.source != link.destination && ids.contains_key(&link.source) && ids.contains_key(&link.destination)
                && seen.insert((link.source, link.destination))
                && (if outdoor {
                    link.without_job_transport.is_some() && link.level.as_ref().is_none_or(|range| range.minimum <= range.maximum)
                } else {
                    link.level.is_none() && link.without_job_transport.is_none()
                }), "Invalid or duplicate native teleport link");
            let source = ids[&link.source];
            let target = ids[&link.destination];
            quotes.entry(source.code.clone()).or_insert_with(BTreeMap::new).insert(
                target.code.clone(), TeleportQuote {
                    fare: routes::TeleportFare::catalog(link.gold, &source.name, &target.name, None),
                    restriction: link,
                },
            );
        }
        Ok(Self { path, quotes })
    }

    fn link(&self, source: &str, target: &str, player: &TravelState) -> Option<&TeleportQuote> {
        let quote = self.quotes.get(source)?.get(target)?;
        quote.restriction.allowed(player).then_some(quote)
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

    pub(super) fn available(&self, scope: &Scope) -> bool {
        outdoor_start(scope).and_then(|[x, y, _]| outdoor_region(x, y))
            .is_some_and(|region| self.datasets.get(&scope.server).is_some_and(|data| data.has_section(region)))
    }

    pub(super) fn available_teleports(&self, scope: &Scope) -> bool {
        self.available(scope) && self.datasets[&scope.server].teleports.is_some()
    }

    pub(super) fn supports(&self, scope: &Scope, mode: &str, destination: &Destination, itinerary: Option<&Itinerary>) -> bool {
        self.available(scope) && (mode != ANY || self.datasets[&scope.server].teleports.is_some())
            && std::iter::once(destination).chain(itinerary.into_iter().flat_map(Itinerary::points))
            .all(|point| outdoor_region(point.x, point.y) == Some(point.region)
                && self.datasets[&scope.server].has_section(point.region))
    }

    async fn solve(&self, job: &Pending) -> Option<WorkerReply> {
        let dataset = self.datasets.get(&job.server)?;
        let mut command = Command::new(&self.python);
        command.env_clear().stdin(Stdio::null()).stderr(Stdio::null()).stdout(Stdio::piped())
            .kill_on_drop(true)
            .args(["-E", "-s", "-B", "-X", "utf8"]).arg(&self.script)
            .arg("--client-assets").arg(&dataset.assets)
            .arg(format!("--server={}", job.server));
        match job.mode.as_str() {
            MODE => { command.arg("--ferries").arg(&dataset.ferries.path); }
            ANY => {
                command.arg("--teleports").arg(&dataset.teleports.as_ref()?.path);
                if let Some(level) = job.travel.level {
                    command.arg("--level").arg(level.to_string());
                }
                if job.travel.transport == Some(false) {
                    command.arg("--without-job-transport");
                }
            }
            _ => { command.arg("--walking-only"); }
        }
        route_point(&mut command, "--start", &job.start);
        for stop in &job.stops {
            route_point(&mut command, "--stop", stop);
        }
        route_point(&mut command, "--end", &job.destination);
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
        let unavailable = Stored { state: "unavailable", script: None, fares: None };
        let Some(reply) = reply else { return unavailable };
        match (reply.status, reply.script) {
            (Outcome::Ready, Some(script)) => {
                let Some(dataset) = self.datasets.get(&job.server) else { return unavailable };
                let Some(fares) = job_fares(dataset, job, &script) else { return unavailable };
                Stored { state: "ready", script: Some(script), fares }
            }
            (Outcome::NoPath, None) => Stored { state: "no_path", script: None, fares: None },
            _ => unavailable,
        }
    }
}

fn route_point(command: &mut Command, flag: &str, point: &Destination) {
    command.arg(flag).args(point.xy().map(|value| value.to_string()));
    if let Some(z) = point.z {
        command.arg(z.to_string());
    }
}

fn job_fares(dataset: &Dataset, job: &Pending, script: &str) -> Option<Option<String>> {
    let mut preview = routes::parse(script).ok()?;
    if !preview.is_native_route(matches!(job.mode.as_str(), MODE | ANY))
        || !preview.matches_outdoor_itinerary(job.start.position(), job.stops.iter().map(Destination::position),
            job.destination.position())
    {
        return None;
    }
    let catalog = if job.mode == ANY { dataset.teleports.as_ref()? } else { &dataset.ferries };
    let fares = preview.teleport_pairs().map(|(source, target)| {
        catalog.fare(source, target, &job.travel).map(Some)
    }).collect::<Option<Vec<_>>>()?;
    if !preview.apply_teleport_fares(&fares) {
        return None;
    }
    Some((!fares.is_empty()).then(|| serde_json::to_string(&fares).expect("serialize fare quotes")))
}

fn travel_state(db: &Connection, actor: &Scope, character: i64) -> Result<TravelState> {
    let level = actor.report["level"].as_u64().and_then(|n| u16::try_from(n).ok()).filter(|&n| n > 0);
    let transport = if actor.report["job_goods"]["transport_units"].as_u64().is_some_and(|n| n > 0) {
        Some(true)
    } else {
        crate::activity::job_transport_present(db, character)?
    };
    Ok(TravelState { level, transport })
}

fn outdoor_start(scope: &Scope) -> Option<[f64; 3]> {
    let x = scope.report["x"].as_f64()?;
    let y = scope.report["y"].as_f64()?;
    let z = scope.report["z"].as_f64()?;
    let region = u16::try_from(scope.report["region"].as_u64()?).ok()?;
    (scope.age <= ONLINE_SECONDS && z.is_finite() && z.abs() <= 1_000_000.
        && outdoor_region(x, y) == Some(region)).then_some([x, y, z])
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
}

struct Stored {
    state: &'static str,
    script: Option<String>,
    fares: Option<String>,
}

async fn claim(app: &App, planner: Arc<Planner>) -> Result<Option<Pending>> {
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let now = Utc::now().timestamp();
        let queued: Option<(String, i64, i64, i64, Option<i64>, String, i64, String, Option<String>)> = tx.query_row(
            "SELECT id,actor,character,installation,account,destination,expires,mode,itinerary FROM native_route_requests
             WHERE (mode='job_ferries' OR itinerary IS NOT NULL) AND status='queued' AND expires>?1
             ORDER BY created,id LIMIT 1",
            [now],
            |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?,r.get(7)?,r.get(8)?)),
        ).optional()?;
        let Some((id, actor, character, installation, account, raw, expires, mode, raw_itinerary)) = queued else { return Ok(None) };
        let visible = scope(&tx, actor, character)?;
        let travel = match visible.as_ref().filter(|_| mode == ANY) {
            Some(current) => travel_state(&tx, current, character)?,
            None => TravelState::default(),
        };
        let destination = serde_json::from_str::<Destination>(&raw).ok();
        let job = visible.zip(destination).and_then(|(current, destination)| {
            let itinerary = raw_itinerary.as_deref().map(serde_json::from_str::<Itinerary>).transpose().ok()?;
            if current.installation != installation || current.account != account
                || !matches!(mode.as_str(), MODE | ANY | "walking")
                || !planner.supports(&current, &mode, &destination, itinerary.as_ref()) {
                return None;
            }
            let [x, y, z] = outdoor_start(&current)?;
            let plan = itinerary.unwrap_or_default();
            let start = plan.start.unwrap_or(Destination { region: outdoor_region(x, y)?, x, y, z: Some(z) });
            Some(Pending {
                id: id.clone(), actor, character, installation, account, server: current.server, mode, start, travel,
                stops: plan.stops, destination, session: current.report["game_session"].as_str().map(str::to_owned),
                dispatched: now, expires,
            })
        });
        if job.is_some() {
            tx.execute("UPDATE native_route_requests SET status='running',dispatched=?2 WHERE id=?1", params![id, now])?;
        } else {
            tx.execute("UPDATE native_route_requests SET status='cancelled' WHERE id=?1", [id])?;
        }
        tx.commit()?;
        Ok(job)
    }).await
}

async fn complete(app: &App, job: Pending, output: Stored) -> Result<()> {
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let valid = if let Some(current) = scope(&tx, job.actor, job.character)? {
            current.installation == job.installation && current.account == job.account && current.server == job.server
                && current.report["game_session"].as_str() == job.session.as_deref()
                && outdoor_start(&current).is_some()
                && (job.mode != ANY || travel_state(&tx, &current, job.character)? == job.travel)
        } else { false };
        let output = if valid { output } else { Stored { state: "cancelled", script: None, fares: None } };
        tx.execute("UPDATE native_route_requests SET status=?3,script=?4,teleport_fares=?5
            WHERE id=?1 AND (mode='job_ferries' OR itinerary IS NOT NULL) AND status='running'
                AND dispatched=?2 AND expires>unixepoch()",
            params![job.id, job.dispatched, output.state, output.script, output.fares])?;
        tx.commit()?;
        Ok(())
    }).await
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
            let output = planner.outcome(&job, planner.solve(&job).await);
            let _ = complete(&app, job, output).await;
        });
    }
}
