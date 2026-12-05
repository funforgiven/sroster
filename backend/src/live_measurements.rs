use crate::{
    activity::{PetFrame, QuestFrame, TownShops, TownShopsFrame},
    alerts::{no_progress, presence},
    auth,
    db::{ApiError, App, Result},
    history::levels::{JobReading, LiveJob},
    map::{GroundDrop, Marker, MonsterMarker, coordinates::MapArea},
    reminders::LiveReading,
    roster::{ONLINE_SECONDS, VISIBLE},
    social::{AcademyFrame, GuildFrame, PartyMember, PlayersFrame, TaxiFrame, party_region_locale, valid_party_members, valid_session},
    telemetry::{REPORT_CLOCK_SKEW, ReportTarget, installation_hash, label},
};
use axum::{
    Json,
    extract::{
        Query, State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::broadcast;

pub(crate) const MAX_AGE: Duration = Duration::from_secs(6);
const PARTY_LIMIT: usize = 16;
const NEARBY_MARKER_LIMIT: usize = 128;
// An accepted report timestamp can be ahead of the receiver's clock on upload.
const SEQUENCE_AGE: Duration = Duration::from_secs((2 * REPORT_CLOCK_SKEW + 1) as u64);

pub(crate) struct Measurements {
    latest: Mutex<HashMap<i64, Sample>>,
    changes: broadcast::Sender<MeasurementChange>,
}

#[derive(Clone, Copy)]
struct MeasurementChange {
    character: i64,
    values_or_position: bool,
}

impl Default for Measurements {
    fn default() -> Self {
        Self { latest: Mutex::default(), changes: broadcast::channel(64).0 }
    }
}

#[derive(Deserialize)]
pub struct Upload {
    #[serde(flatten)]
    target: ReportTarget,
    game_session: String,
    sequence: u64,
    teleport: u64,
    observed_at: Option<i64>,
    position: Option<Point>,
    map_observer: Option<Point>,
    party: Option<Vec<Marker>>,
    party_members: Option<Vec<PartyMember>>,
    nearby: Option<NearbyActors>,
    nearby_objects: Option<NearbyObjects>,
    pets: Option<PetFrame>,
    pet_model_names: Option<Value>,
    taxi: Option<TaxiFrame>,
    guild: Option<GuildFrame>,
    academy: Option<AcademyFrame>,
    quests: Option<QuestFrame>,
    town_shops: Option<TownShopsFrame>,
    players: Option<PlayersFrame>,
    #[serde(default)]
    values: Map<String, Value>,
}

#[derive(Clone, Copy, Deserialize, PartialEq, Serialize)]
pub(crate) struct Point {
    pub(crate) region: u16,
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) z: f64,
}

impl Point {
    pub(crate) fn area(self) -> MapArea {
        MapArea::new(self.region, Some(self.x), Some(self.y))
    }

    pub(crate) fn valid(self) -> bool {
        self.region != 0 && [self.x, self.y, self.z].into_iter().all(|value| value.abs() <= 1_000_000.0)
    }

    fn cave_height(self) -> Option<f64> {
        (self.region >= 0x8000).then_some(self.z)
    }
}

pub(crate) struct MapObservation {
    pub(crate) position: Point,
    pub(crate) observer: Option<Point>,
    pub(crate) monsters: Option<(i64, Vec<MonsterMarker>)>,
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct NearbyActors {
    region: u16,
    x: f64,
    y: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    players: Option<Vec<Marker>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    monsters: Option<Vec<MonsterMarker>>,
}

impl NearbyActors {
    fn valid(&self, reporter: &str, point: Option<Point>) -> bool {
        let reporter = reporter.to_lowercase();
        let mut names = HashSet::new();
        self.region != 0 && self.x.abs() <= 1_000_000.0 && self.y.abs() <= 1_000_000.0
            && point.is_none_or(|point| point.region == self.region)
            && (self.players.is_some() || self.monsters.is_some())
            && self.players.as_ref().is_none_or(|players| players.len() <= NEARBY_MARKER_LIMIT
                && players.iter().all(|marker| {
                    let name = marker.name.to_lowercase();
                    marker.region != 0 && name != reporter && marker.valid_player() && names.insert(name)
                }))
            && self.monsters.as_ref().is_none_or(|monsters| monsters.len() <= NEARBY_MARKER_LIMIT
                && monsters.iter().all(|marker| marker.position.region != 0 && marker.valid_observation()))
    }
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct NearbyObjects {
    #[serde(skip_serializing_if = "Option::is_none")]
    npcs: Option<Vec<Marker>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    drops: Option<Vec<GroundDrop>>,
}

impl NearbyObjects {
    fn valid(&self) -> bool {
        (self.npcs.is_some() || self.drops.is_some())
            && self.npcs.as_ref().is_none_or(|npcs| npcs.len() <= NEARBY_MARKER_LIMIT
                && npcs.iter().all(|marker| marker.region != 0 && marker.valid_observation()))
            && self.drops.as_ref().is_none_or(|drops| drops.len() <= NEARBY_MARKER_LIMIT
                && drops.iter().all(|drop| drop.position.region != 0 && drop.position.valid_observation()))
    }
}

#[derive(PartialEq)]
struct Reporter {
    installation: i64,
    account: Option<i64>,
    session: String,
    credential: String,
}

struct Sample {
    reporter: Reporter,
    at: i64,
    observed_at: Option<i64>,
    botting_observation: Option<(i64, bool)>,
    bot_run: Option<BotRun>,
    bot_observations: Vec<(i64, bool)>,
    sequence: u64,
    teleport: u64,
    received: Instant,
    received_at: i64,
    point: Option<Point>,
    map_observer: Option<Point>,
    party: Option<Vec<Marker>>,
    party_members: Option<Vec<PartyMember>>,
    nearby: Option<NearbyActors>,
    nearby_objects: Option<NearbyObjects>,
    pets: Option<PetFrame>,
    taxi: Option<TaxiFrame>,
    guild: Option<Arc<LeasedObservation<GuildFrame>>>,
    academy: Option<Arc<LeasedObservation<AcademyFrame>>>,
    quests: Option<Arc<LeasedObservation<QuestFrame>>>,
    town_shops: Option<Arc<LeasedObservation<TownShopsFrame>>>,
    players: Option<Arc<LeasedObservation<PlayersFrame>>>,
    values: Map<String, Value>,
}

#[derive(Clone, Copy)]
pub(crate) struct BotRun {
    pub(crate) observed_at: i64,
    pub(crate) since: Option<i64>,
    received: Instant,
}

impl BotRun {
    fn update(previous: Option<Self>, observation: Option<(i64, bool)>, report_since: Option<i64>,
        received: Instant) -> Option<Self> {
        let Some((at, running)) = observation else { return previous };
        if previous.is_some_and(|run| run.observed_at > at) {
            return previous;
        }
        let since = running.then(|| previous.map_or(report_since, |run| run.since).unwrap_or(at));
        Some(Self { observed_at: at, since, received })
    }

    fn elapsed(self) -> Option<i64> {
        self.since.map(|since| self.observed_at - since)
    }
}

struct LeasedObservation<T> {
    observed_at: i64,
    received_at: i64,
    received: Instant,
    frame: T,
}

impl<T: Clone + PartialEq> LeasedObservation<T> {
    fn live(&self) -> bool {
        self.received.elapsed() < MAX_AGE
    }

    fn snapshot(&self) -> Option<(i64, i64, T)> {
        self.live().then(|| (self.observed_at, self.received_at, self.frame.clone()))
    }

    fn update(current: &mut Option<Arc<Self>>, previous: Option<&Arc<Self>>) -> bool {
        if let Some(current) = current {
            return previous.is_none_or(|previous| previous.frame != current.frame);
        }
        *current = previous.cloned();
        false
    }
}

impl Sample {
    fn botting_spans(&self, end: i64, mut running: bool) -> Option<crate::progress::BottingSpans> {
        let mut start = self.at;
        let mut spans = Vec::new();
        for &(at, next) in self.bot_observations.iter().take_while(|(at, _)| *at < end) {
            if next == running {
                continue;
            }
            if running {
                spans.push((start, at));
            }
            start = at;
            running = next;
        }
        if start == self.at {
            return None;
        }
        if running {
            spans.push((start, end));
        }
        Some(spans)
    }

    fn current(&self, reporter: &Reporter, report_at: i64) -> bool {
        &self.reporter == reporter && self.at == report_at && self.received.elapsed() < MAX_AGE
    }

    fn retain_sequence(&mut self) -> bool {
        self.guild = self.guild.take().filter(|guild| guild.live());
        self.academy = self.academy.take().filter(|academy| academy.live());
        self.quests = self.quests.take().filter(|quests| quests.live());
        self.town_shops = self.town_shops.take().filter(|shops| shops.live());
        self.players = self.players.take().filter(|players| players.live());
        let age = self.received.elapsed();
        if age >= MAX_AGE {
            self.observed_at = None;
            self.botting_observation = None;
            self.point = None;
            self.map_observer = None;
            self.party = None;
            self.party_members = None;
            self.nearby = None;
            self.nearby_objects = None;
            self.pets = None;
            self.taxi = None;
            self.values.clear();
        }
        age < SEQUENCE_AGE
    }
}

#[derive(PartialEq, Serialize)]
struct Position {
    motion: String,
    #[serde(flatten)]
    point: Point,
}

#[derive(PartialEq, Serialize)]
struct Frame {
    id: i64,
    reported_at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    position_snapshot_at: Option<i64>,
    position: Option<Position>,
    #[serde(skip_serializing_if = "Option::is_none")]
    map_observer: Option<Point>,
    #[serde(skip_serializing_if = "Option::is_none")]
    party: Option<Vec<Marker>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    party_members: Option<Vec<PartyMember>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    nearby: Option<NearbyActors>,
    #[serde(skip_serializing_if = "Option::is_none")]
    nearby_objects: Option<NearbyObjects>,
    values: Map<String, Value>,
}

#[derive(Default)]
struct Changes {
    measurements: bool,
    bot_run: bool,
    character_level: bool,
    map_area: bool,
    map_motion: bool,
    map_height: Option<f64>,
    location: bool,
    training_sightings: bool,
    pets: bool,
    party_roster: bool,
    taxi: bool,
    guild: bool,
    academy: bool,
    quests: bool,
    town_shops: bool,
    players: bool,
    overlay_panels: bool,
    reminders: bool,
    observed_stop: bool,
    job_history: bool,
}

#[derive(Default)]
struct DeliveryChanges {
    reminders: bool,
    observed_stop: bool,
    job_history: bool,
}

pub(crate) struct BottingSample {
    pub(crate) running: bool,
    pub(crate) sequence: u64,
    pub(crate) received_at: i64,
}

pub(crate) struct CurrentValues {
    pub(crate) values: Map<String, Value>,
    pub(crate) observed_at: Option<i64>,
    pub(crate) expires: Instant,
}

pub(crate) struct ProgressObservation {
    pub(crate) at: i64,
    pub(crate) values: Value,
    pub(crate) botting_spans: Option<crate::progress::BottingSpans>,
}

pub(crate) struct TrainingSighting {
    pub(crate) point: Option<Point>,
    pub(crate) zone: Option<String>,
    pub(crate) monsters: Option<Value>,
    pub(crate) can_use_report: bool,
    pub(crate) expires: Instant,
}

#[derive(Clone, Copy)]
struct ReportLocation {
    region: Option<u16>,
    epoch: Option<u32>,
}

#[derive(Serialize)]
pub(crate) struct MapContext {
    pub(crate) point: Option<Point>,
    pub(crate) teleport: u64,
    pub(crate) motion: String,
}

impl MapContext {
    fn observed(sample: &Sample) -> Self {
        Self {
            point: sample.point.filter(|_| sample.received.elapsed() < MAX_AGE),
            teleport: sample.teleport,
            motion: position_motion(&sample.reporter.session, sample.teleport),
        }
    }
}

#[derive(Clone, Copy)]
enum ScopeKind {
    LiveFrames,
    ExactLive,
    MapContext,
}

impl ReportLocation {
    fn allows(self, sample: &Sample) -> bool {
        sample.point.is_none_or(|point| self.region == Some(point.region))
            && self.epoch.is_none_or(|epoch| u64::from(epoch) == sample.teleport)
    }
}

pub(crate) fn position_motion(session: &str, teleport: u64) -> String {
    auth::digest(&format!("map-motion:{session}:{teleport}"))
}

impl TrainingSighting {
    fn observed(sample: &Sample, report: ReportLocation) -> Self {
        Self {
            point: sample.point,
            zone: sample.point.and_then(|_| sample.values.get("zone")).and_then(Value::as_str).map(str::to_owned),
            monsters: sample.values.get("mobs").cloned(),
            can_use_report: report.allows(sample),
            expires: sample.received + MAX_AGE,
        }
    }
}

pub(crate) enum TownShopsReading {
    Pending,
    Missing,
    Observed { at: i64, stock: Option<TownShops> },
}

#[derive(Clone, Deserialize)]
pub struct Scope {
    server: Option<String>,
    focus: Option<i64>,
    actors: Option<bool>,
    cache_scope: Option<String>,
}

impl Measurements {
    // The caller has already authorized the character in this database snapshot.
    fn bound_sample<T>(&self, db: &Connection, id: i64, select: impl FnOnce(&Sample) -> Option<T>) -> Result<Option<T>> {
        let reporter = db.query_row(&format!(
            "SELECT c.installation_id,c.account_id,f.session,i.credential_digest,c.reported_at
             FROM sroster_character c
             JOIN sroster_installation i ON i.id=c.installation_id AND i.revoked_at IS NULL
             JOIN social_frames f ON f.character=c.id AND f.installation=i.id AND f.account IS c.account_id
               AND f.game_disconnected_at IS NULL
             WHERE c.id=?1 AND unixepoch(c.received_at)>=unixepoch()-{ONLINE_SECONDS}"
        ), [id], |row| Ok((Reporter {
            installation: row.get(0)?, account: row.get(1)?, session: row.get(2)?, credential: row.get(3)?,
        }, row.get::<_, i64>(4)?))).optional()?;
        let Some((reporter, at)) = reporter else { return Ok(None) };
        let latest = self.latest.lock().unwrap();
        Ok(latest.get(&id).filter(|sample| sample.reporter == reporter && sample.at == at).and_then(select))
    }

    fn current<T>(&self, db: &Connection, id: i64, select: impl FnOnce(&Sample) -> Option<T>) -> Result<Option<T>> {
        self.bound_sample(db, id, |sample| {
            if sample.received.elapsed() < MAX_AGE { select(sample) } else { None }
        })
    }

    pub(crate) fn current_position(&self, db: &Connection, id: i64) -> Result<Option<Point>> {
        self.current(db, id, |sample| sample.point)
    }

    pub(crate) fn map_context(&self, db: &Connection, id: i64) -> Result<Option<MapContext>> {
        self.bound_sample(db, id, |sample| Some(MapContext::observed(sample)))
    }

    pub(crate) fn current_position_after(&self, db: &Connection, id: i64, sequence: u64) -> Result<Option<Point>> {
        self.current(db, id, |sample| (sample.sequence > sequence).then_some(sample.point).flatten())
    }

    pub(crate) fn current_map_observation(&self, db: &Connection, id: i64) -> Result<Option<MapObservation>> {
        self.current(db, id, |sample| {
            let position = sample.point?;
            let monsters = sample.nearby.as_ref().and_then(|nearby| nearby.monsters.as_ref())
                .map(|markers| (sample.observed_at.unwrap_or(sample.received_at), markers.clone()));
            Some(MapObservation { position, observer: sample.map_observer, monsters })
        })
    }

    pub(crate) fn current_training_sighting(&self, db: &Connection, id: i64, report: &Value) -> Result<Option<TrainingSighting>> {
        let location = ReportLocation {
            region: report["region"].as_u64().and_then(|region| u16::try_from(region).ok()),
            epoch: report["location_epoch"].as_u64().and_then(|epoch| u32::try_from(epoch).ok()),
        };
        self.current(db, id, |sample| Some(TrainingSighting::observed(sample, location)))
    }

    pub(crate) fn current_character_level(&self, db: &Connection, id: i64) -> Result<Option<(u64, Instant)>> {
        self.current(db, id, |sample| {
            Some((sample.values.get("level")?.as_u64()?, sample.received + MAX_AGE))
        })
    }

    pub(crate) fn training_sightings(&self, db: &Connection, viewer: i64) -> Result<HashMap<i64, TrainingSighting>> {
        Ok(self.scoped(db, viewer, None, None, ScopeKind::ExactLive, |id, sample, _, report, _, _| {
            Some((id, TrainingSighting::observed(sample, report)))
        })?.into_iter().collect())
    }

    pub(crate) fn current_progress(&self, db: &Connection, id: i64, running: Option<bool>)
        -> Result<Option<ProgressObservation>> {
        self.current(db, id, |sample| {
            let at = sample.observed_at?;
            let botting_spans = running
                .filter(|_| sample.values.get("botting").and_then(Value::as_bool).is_some())
                .and_then(|running| sample.botting_spans(at, running));
            Some(ProgressObservation { at, values: Value::Object(sample.values.clone()), botting_spans })
        })
    }

    pub(crate) fn settled_botting_spans(&self, db: &Connection, id: i64, end: i64, running: bool)
        -> Result<Option<crate::progress::BottingSpans>> {
        self.bound_sample(db, id, |sample| sample.botting_spans(end, running))
    }

    pub(crate) fn botting_at_or_before(&self, db: &Connection, id: i64, at: i64) -> Result<Option<BottingSample>> {
        self.current(db, id, |sample| {
            let (observed, running) = sample.botting_observation?;
            (observed <= at).then_some(BottingSample { running, sequence: sample.sequence, received_at: sample.received_at })
        })
    }

    pub(crate) fn botting_run_at_or_before(&self, db: &Connection, id: i64, at: i64) -> Result<Option<BotRun>> {
        // Keep the transition for the next report even after its live display lease ends.
        self.bound_sample(db, id, |sample| sample.bot_run.filter(|run| run.since.unwrap_or(run.observed_at) <= at))
    }

    pub(crate) fn current_values(&self, db: &Connection, id: i64) -> Result<Option<CurrentValues>> {
        self.current(db, id, |sample| Some(CurrentValues {
            values: sample.values.clone(), observed_at: sample.observed_at, expires: sample.received + MAX_AGE,
        }))
    }

    pub(crate) fn current_pets(&self, db: &Connection, id: i64) -> Result<Option<(i64, PetFrame)>> {
        self.current(db, id, |sample| Some((sample.observed_at.unwrap_or(sample.at), sample.pets.clone()?)))
    }

    pub(crate) fn current_party_members(&self, db: &Connection, id: i64) -> Result<Option<(i64, i64, Vec<PartyMember>)>> {
        self.current(db, id, |sample| Some((sample.observed_at.unwrap_or(sample.at), sample.received_at,
            sample.party_members.clone()?)))
    }

    pub(crate) fn current_taxi(&self, db: &Connection, id: i64) -> Result<Option<(i64, i64, TaxiFrame)>> {
        self.current(db, id, |sample| Some((sample.observed_at.unwrap_or(sample.at), sample.received_at, sample.taxi.clone()?)))
    }

    pub(crate) fn current_guild(&self, db: &Connection, id: i64) -> Result<Option<(i64, i64, GuildFrame)>> {
        self.current(db, id, |sample| sample.guild.as_deref()?.snapshot())
    }

    pub(crate) fn current_academy(&self, db: &Connection, id: i64) -> Result<Option<(i64, i64, AcademyFrame)>> {
        self.current(db, id, |sample| sample.academy.as_deref()?.snapshot())
    }

    pub(crate) fn current_quests(&self, db: &Connection, id: i64) -> Result<Option<(i64, QuestFrame)>> {
        self.current(db, id, |sample| {
            let (at, _, frame) = sample.quests.as_deref()?.snapshot()?;
            Some((at, frame))
        })
    }

    pub(crate) fn town_shops(&self, db: &Connection, id: i64) -> Result<TownShopsReading> {
        // Once the report has newer telemetry, an expired or cleared reading
        // must not fall back to the full report's earlier location.
        Ok(self.bound_sample(db, id, |sample| {
            Some(match sample.town_shops.as_deref().and_then(LeasedObservation::snapshot) {
                Some((at, _, frame)) => TownShopsReading::Observed { at, stock: frame.rows },
                None => TownShopsReading::Missing,
            })
        })?.unwrap_or(TownShopsReading::Pending))
    }

    pub(crate) fn current_players(&self, db: &Connection, id: i64) -> Result<Option<(i64, i64, PlayersFrame)>> {
        self.current(db, id, |sample| sample.players.as_deref()?.snapshot())
    }

    #[cfg(test)]
    fn record(&self, id: i64, sample: Sample) -> Changes {
        self.record_with(id, sample, |_, _| Ok(DeliveryChanges::default())).unwrap()
    }

    fn record_with(&self, id: i64, mut sample: Sample,
        accept: impl FnOnce(&mut Sample, Option<&Sample>) -> Result<DeliveryChanges>,
    ) -> Result<Changes> {
        let mut latest = self.latest.lock().unwrap();
        latest.retain(|_, previous| previous.retain_sequence());
        let previous = latest.get(&id);
        if previous.is_some_and(|previous| {
            previous.at > sample.at
                || (previous.reporter == sample.reporter && previous.sequence >= sample.sequence)
        }) {
            return Ok(Changes::default());
        }
        let same_report = previous.filter(|prior| prior.at == sample.at && prior.reporter == sample.reporter);
        if let Some(previous) = same_report {
            sample.bot_observations.clone_from(&previous.bot_observations);
        }
        if let Some((at, running)) = sample.botting_observation.filter(|_| sample.received.elapsed() < MAX_AGE) {
            match sample.bot_observations.last_mut() {
                Some(last) if last.0 == at => last.1 = running,
                Some(last) if last.0 > at => {}
                _ => sample.bot_observations.push((at, running)),
            }
        }
        let deliveries = accept(&mut sample, same_report)?;
        let bot_run = same_report.and_then(|prior| prior.bot_run.map(|run| run.since))
            != sample.bot_run.map(|run| run.since);
        let previous = previous.filter(|previous| previous.current(&sample.reporter, sample.at));
        let guild_changed = LeasedObservation::update(&mut sample.guild, previous.and_then(|previous| previous.guild.as_ref()));
        let academy_changed = LeasedObservation::update(&mut sample.academy, previous.and_then(|previous| previous.academy.as_ref()));
        let quests_changed = LeasedObservation::update(&mut sample.quests, previous.and_then(|previous| previous.quests.as_ref()));
        let previous_players = previous.and_then(|previous| previous.players.as_ref());
        let same_teleport = previous.is_some_and(|previous| previous.teleport == sample.teleport);
        let previous_shops = previous.and_then(|previous| previous.town_shops.as_ref());
        let same_shop_scope = same_teleport && previous.and_then(|previous| previous.point).map(|point| point.region)
            == sample.point.map(|point| point.region);
        let town_shops_changed = LeasedObservation::update(&mut sample.town_shops, previous_shops.filter(|_| same_shop_scope))
            || (previous_shops.is_some() && !same_shop_scope);
        let players_changed = LeasedObservation::update(&mut sample.players, previous_players.filter(|_| same_teleport))
            || (previous_players.is_some() && !same_teleport);
        let previous_area = previous.and_then(|previous| previous.point).map(Point::area);
        let area_changed = previous_area != sample.point.map(Point::area);
        let old_height = previous.and_then(|previous| previous.point).and_then(Point::cave_height);
        let map_height = sample.point.and_then(Point::cave_height)
            .filter(|height| !area_changed && old_height != Some(*height));
        let horizontal = |point: Point| (point.region, point.x, point.y);
        let zone_changed = sample.point.is_some()
            && previous.and_then(|prior| prior.values.get("zone")) != sample.values.get("zone");
        let location_changed = !same_teleport
            || previous.and_then(|previous| previous.point).map(horizontal) != sample.point.map(horizontal)
            || zone_changed;
        let character_level = previous.and_then(|prior| prior.values.get("level")) != sample.values.get("level");
        let training_sightings = !same_teleport || zone_changed
            || previous.and_then(|prior| prior.point).map(|point| point.region) != sample.point.map(|point| point.region)
            || previous.and_then(|prior| prior.values.get("mobs")) != sample.values.get("mobs");
        let pets_changed = previous.and_then(|previous| previous.pets.as_ref()) != sample.pets.as_ref();
        let party_roster_changed = previous.and_then(|previous| previous.party_members.as_ref()) != sample.party_members.as_ref();
        let taxi_changed = previous.and_then(|previous| previous.taxi.as_ref()) != sample.taxi.as_ref();
        let overlay_panels = crate::overlays::panel_measurements_changed(previous.map(|sample| &sample.values), &sample.values)
            || previous.and_then(|sample| sample.observed_at).is_some() != sample.observed_at.is_some();
        let values_or_position = previous.is_none_or(|previous| previous.teleport != sample.teleport
            || previous.point != sample.point || previous.values != sample.values
            || previous.bot_run.and_then(BotRun::elapsed) != sample.bot_run.and_then(BotRun::elapsed));
        let changed = values_or_position || previous.is_some_and(|previous| {
            previous.map_observer != sample.map_observer
                || previous.party != sample.party
                || party_roster_changed
                || previous.nearby != sample.nearby
                || previous.nearby_objects != sample.nearby_objects
        });
        latest.insert(id, sample);
        if changed {
            let _ = self.changes.send(MeasurementChange { character: id, values_or_position });
        }
        Ok(Changes { measurements: changed, bot_run, character_level, map_area: area_changed, map_motion: !same_teleport,
            map_height, location: location_changed,
            training_sightings,
            pets: pets_changed, party_roster: party_roster_changed, taxi: taxi_changed,
            guild: guild_changed, academy: academy_changed, quests: quests_changed, town_shops: town_shops_changed,
            players: players_changed, overlay_panels,
            reminders: deliveries.reminders, observed_stop: deliveries.observed_stop, job_history: deliveries.job_history })
    }

    fn scoped<T>(&self, db: &Connection, viewer: i64, server: Option<&str>, focus: Option<i64>,
        kind: ScopeKind, mut select: impl FnMut(i64, &Sample, i64, ReportLocation, i64, Option<i64>) -> Option<T>) -> Result<Vec<T>> {
        let mut query = db.prepare(&format!(
            "SELECT c.id,c.installation_id,c.account_id,f.session,i.credential_digest,c.reported_at,
                c.latest->>'region',c.latest->>'previous_snapshot_at',c.latest->>'location_epoch',unixepoch(c.received_at)+{ONLINE_SECONDS}+1,{last_return_at}
             FROM sroster_character c
             JOIN sroster_installation i ON i.id=c.installation_id AND i.revoked_at IS NULL
             JOIN social_frames f ON f.character=c.id AND f.installation=i.id AND f.account IS c.account_id
               AND f.game_disconnected_at IS NULL
             WHERE {VISIBLE} AND (?2 IS NULL OR c.server=?2) AND (?3 IS NULL OR c.id=?3)
                AND unixepoch(c.received_at)>=unixepoch()-{ONLINE_SECONDS}
             ORDER BY c.id", last_return_at=crate::roster::returns::LAST_AT
        ))?;
        let rows = query.query_map(params![viewer, server, focus], |row| Ok((
            row.get::<_, i64>(0)?,
            Reporter { installation: row.get(1)?, account: row.get(2)?, session: row.get(3)?, credential: row.get(4)? },
            row.get::<_, i64>(5)?,
            ReportLocation { region: row.get(6)?, epoch: row.get(8)? },
            row.get::<_, Option<i64>>(7)?, row.get::<_, i64>(9)?, row.get::<_, Option<i64>>(10)?,
        )))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let mut latest = self.latest.lock().unwrap();
        latest.retain(|_, sample| sample.retain_sequence());
        Ok(rows.into_iter().filter_map(|(id, reporter, at, location, previous, online_until, last_return)| {
            let sample = latest.get(&id)?;
            let allowed = match kind {
                ScopeKind::LiveFrames => sample.current(&reporter, at)
                    || (previous == Some(sample.at) && sample.point.is_some() && location.allows(sample)
                        && sample.current(&reporter, sample.at)),
                ScopeKind::ExactLive => sample.current(&reporter, at),
                // The coordinates expire quickly. Keep a known motion change
                // so expiry cannot revive pre-teleport map observations.
                ScopeKind::MapContext => sample.reporter == reporter && sample.at == at,
            };
            if allowed { select(id, sample, at, location, online_until, last_return) } else { None }
        }).collect())
    }

    fn snapshot(&self, db: &Connection, viewer: i64, scope: &Scope) -> Result<(Vec<Frame>, Option<Instant>)> {
        let mut expires: Option<Instant> = None;
        let now = Instant::now();
        let wall_now = chrono::Utc::now().timestamp_millis();
        let actors = scope.actors != Some(false);
        let frames = self.scoped(db, viewer, scope.server.as_deref(), scope.focus, ScopeKind::LiveFrames, |id, sample, reported_at, _, online_until, last_return| {
            let until_offline = (online_until.saturating_mul(1000) - wall_now).max(0) as u64;
            let mut deadline = (sample.received + MAX_AGE).min(now + Duration::from_millis(until_offline));
            // Hold the map layer across one new snapshot. Only the exact anchor
            // supplies measurements and revisioned gameplay choices.
            let current = sample.at == reported_at;
            let mut values = Map::new();
            if current {
                values.clone_from(&sample.values);
                if let Some(run) = sample.bot_run.filter(|run| run.received.elapsed() < MAX_AGE) {
                    deadline = deadline.min(run.received + MAX_AGE);
                    values.insert("botting".into(), json!(run.since.is_some()));
                    values.insert("botting_seconds".into(), json!(run.since.map(|since| (run.observed_at - since.max(last_return.unwrap_or(since))).max(0))));
                } else if values.get("botting").and_then(Value::as_bool) == Some(false) {
                    values.insert("botting_seconds".into(), Value::Null);
                }
            }
            expires = Some(expires.map_or(deadline, |previous| previous.min(deadline)));
            Some(Frame {
                id, reported_at, position_snapshot_at: (!current).then_some(sample.at),
                values, party: sample.party.as_ref().filter(|_| actors).cloned(),
                map_observer: sample.map_observer.filter(|_| actors && (scope.focus.is_some() || sample.party.is_some())),
                party_members: sample.party_members.as_ref().filter(|_| actors).cloned(),
                nearby: sample.nearby.as_ref().filter(|_| actors && scope.focus.is_some()).cloned(),
                nearby_objects: sample.nearby_objects.as_ref().filter(|_| actors && scope.focus.is_some()).cloned(),
                position: sample.point.map(|point| Position {
                    point, motion: position_motion(&sample.reporter.session, sample.teleport),
                }),
            })
        })?;
        Ok((frames, expires))
    }

    pub(crate) fn map_contexts(&self, db: &Connection, viewer: i64, server: &str) -> Result<HashMap<i64, MapContext>> {
        Ok(self.scoped(db, viewer, Some(server), None, ScopeKind::MapContext, |id, sample, _, _, _, _| {
            Some((id, MapContext::observed(sample)))
        })?
            .into_iter().collect())
    }
}

fn values(mut values: Map<String, Value>) -> Map<String, Value> {
    let details = ["bot_activity", "botting", "tracing", "trading", "exp_ratio", "gold_per_loop", "native_sp",
        "party_size", "buffs", "weapon", "shield", "free_slots", "durability", "potions", "scrolls", "session_events"];
    let input = details.into_iter().filter_map(|key| values.remove(key).map(|value| (key.to_owned(), value)))
        .collect::<Map<_, _>>();
    values.retain(|key, value| {
        let valid_level = || value.as_u64().is_some_and(|n| (1..=255).contains(&n));
        let valid_counter = || value.as_u64().is_some_and(|n| n <= 9_007_199_254_740_991);
        match key.as_str() {
            "level" => valid_level(),
            "job_level" => value.is_null() || valid_level(),
            "job_type" | "job_name" => value.is_null() || value.as_str().is_some_and(|job| label(job, 120)),
            "zone" => value.as_str().is_some_and(|zone| label(zone, 120)),
            "mobs" => value.is_null() || value.as_array().is_some_and(|names|
                names.len() <= 4 && names.iter().all(|name| name.as_str().is_some_and(|name| label(name, 120)))),
            "xp" | "max_xp" | "job_xp" | "job_max_xp" => value.is_null() || valid_counter(),
            "hp" | "hp_max" | "mp" | "mp_max" | "gold" | "sp" | "kill_count" => valid_counter(),
            "dead" => value.is_boolean(),
            _ => false,
        }
    });
    if !input.is_empty() {
        values.extend(crate::telemetry::clean(1, &input).into_iter()
            .filter(|(key, _)| details.contains(&key.as_str())));
    }
    // Older publishers omit fields. A current native read can explicitly clear these.
    for field in ["bot_activity", "exp_ratio", "gold_per_loop", "native_sp", "potions", "scrolls", "free_slots",
        "durability", "weapon", "shield"] {
        if input.get(field).is_some_and(Value::is_null) {
            values.insert(field.into(), Value::Null);
        }
    }
    if let (Some(xp), Some(total)) = (values.get("xp").and_then(Value::as_f64),
        values.get("max_xp").and_then(Value::as_f64)) && total > 0.0 && xp <= total
    {
        values.insert("xp_percent".into(), json!(100.0 * xp / total));
    }
    values
}

fn valid_party(markers: &[Marker], reporter: &str) -> bool {
    let reporter = reporter.to_lowercase();
    let mut names = HashSet::new();
    markers.len() <= PARTY_LIMIT && markers.iter().all(|marker| {
        let name = marker.name.to_lowercase();
        marker.valid_observation() && marker.region != 0 && name != reporter && names.insert(name)
    })
}

fn live_trace_choices(values: &Map<String, Value>, reporter: &str) -> Option<(Value, Option<String>)> {
    let targets = values.get("trace_targets")?;
    if targets.is_null() {
        return Some((Value::Null, None));
    }
    let rows = targets.as_array().filter(|rows| rows.len() <= 128)?;
    let source @ ("nearby" | "spawns" | "party") = values.get("trace_targets_source")?.as_str()? else {
        return None;
    };
    let mut names = HashSet::from([reporter.to_lowercase()]);
    rows.iter().all(|name| name.as_str().is_some_and(|name|
        crate::telemetry::trace_player(name) && names.insert(name.to_lowercase())))
        .then(|| (targets.clone(), Some(source.to_owned())))
}

pub(crate) const REVERSE_LIVE_FIELDS: [&str; 3] = ["reverse_scrolls", "reverse_busy", "reverse_party_targets"];

fn live_reverse(values: &Map<String, Value>, reporter: &str) -> Option<Map<String, Value>> {
    let scrolls = u32::try_from(values.get("reverse_scrolls")?.as_u64()?).ok()?;
    let busy = values.get("reverse_busy")?.as_bool()?;
    let mut reverse = Map::from_iter([("reverse_scrolls".into(), json!(scrolls)), ("reverse_busy".into(), json!(busy))]);
    if let Some(targets) = values.get("reverse_party_targets") {
        let mut names = HashSet::from([reporter.to_lowercase()]);
        if targets.as_array().is_some_and(|rows| rows.len() <= 128 && rows.iter().all(|row| {
            row.as_str().is_some_and(|name| crate::telemetry::trace_player(name) && names.insert(name.to_lowercase()))
        })) {
            reverse.insert("reverse_party_targets".into(), targets.clone());
        }
    }
    Some(reverse)
}

pub(crate) const JOB_SUIT_FIELDS: [&str; 4] = [
    "job_suit_worn", "job_suit_name", "job_suit_on_revision", "job_suit_off_revision",
];

fn live_job_suit(values: &Map<String, Value>) -> Option<Map<String, Value>> {
    let worn = values.get("job_suit_worn")?.as_bool()?;
    let mut suit = Map::from_iter([("job_suit_worn".to_owned(), json!(worn))]);
    if let Some(name) = values.get("job_suit_name").and_then(Value::as_str).filter(|name| label(name, 120)) {
        suit.insert("job_suit_name".into(), json!(name));
    }
    let revision = if worn { "job_suit_off_revision" } else { "job_suit_on_revision" };
    if let Some(value) = values.get(revision).and_then(Value::as_str).filter(|value| crate::telemetry::hex_revision(value)) {
        suit.insert(revision.into(), json!(value));
    }
    Some(suit)
}

#[derive(PartialEq, Eq)]
struct ReportObservation {
    character: i64,
    installation: i64,
    account: Option<i64>,
    guild: Option<String>,
    received_at: i64,
    botting: Option<bool>,
    botting_since: Option<i64>,
    tracks_job: bool,
    live_trace: bool,
    live_job_suit: bool,
    live_reverse: bool,
}

fn report_observation(db: &Connection, upload: &Upload, hash: &str) -> Result<ReportObservation> {
    let (character, installation, account) = upload.target.resolve(db, hash)?;
    let observation = db.query_row(
        "SELECT f.guild,unixepoch(c.received_at),
                CASE WHEN json_type(c.latest,'$.botting') IN ('true','false') THEN c.latest->>'botting' END,
                coalesce(lower(c.latest->>'job_type')!='none',0),
                coalesce(c.latest->>'trace_targets_live'=1,0),coalesce(c.latest->>'job_suit_live'=1,0),
                c.latest->>'botting_since', coalesce(c.latest->>'reverse_controls_live'=1,0)
         FROM social_frames f
         JOIN sroster_character c ON c.id=f.character
         WHERE f.character=?1 AND f.installation=?2 AND f.account IS ?3 AND f.session=?4
         AND f.game_disconnected_at IS NULL
         AND (?5 IS NULL OR c.latest->>'game_locale'=?5)
         AND (NOT ?6 OR c.latest->>'town_shops_live'=1)",
        params![character, installation, account, upload.game_session, party_region_locale(&upload.party_members), upload.town_shops.is_some()],
        |row| Ok((row.get::<_, Option<String>>(0)?, row.get::<_, i64>(1)?, row.get::<_, Option<bool>>(2)?,
            row.get::<_, bool>(3)?, row.get::<_, bool>(4)?, row.get::<_, bool>(5)?, row.get::<_, Option<i64>>(6)?,
            row.get::<_, bool>(7)?)),
    ).optional()?;
    let Some((guild, received_at, botting, tracks_job, live_trace, live_job_suit, since, live_reverse)) = observation else {
        return Err(ApiError(StatusCode::CONFLICT, "Measurements do not match the accepted game session."));
    };
    let botting_since = (botting == Some(true)).then(|| since.unwrap_or(upload.target.at)).filter(|since| *since <= upload.target.at);
    Ok(ReportObservation { character, installation, account, guild, received_at, botting, botting_since,
        tracks_job, live_trace, live_job_suit, live_reverse })
}

pub async fn ingest(
    State(app): State<App>,
    headers: HeaderMap,
    Json(mut upload): Json<Upload>,
) -> Result<StatusCode> {
    let hash = installation_hash(&headers)?;
    let point = upload.position;
    let trace = live_trace_choices(&upload.values, &upload.target.name);
    let suit = live_job_suit(&upload.values);
    let reverse = live_reverse(&upload.values, &upload.target.name);
    let mut values = values(std::mem::take(&mut upload.values));
    if point.is_none() {
        values.remove("zone");
    }
    if !valid_session(&upload.game_session)
        || (point.is_none() && values.is_empty() && trace.is_none() && suit.is_none() && reverse.is_none() && upload.party.is_none()
            && upload.party_members.is_none() && upload.nearby.is_none() && upload.pets.is_none()
            && upload.taxi.is_none() && upload.guild.is_none() && upload.academy.is_none() && upload.quests.is_none()
            && upload.players.is_none() && upload.town_shops.is_none())
        || point.is_some_and(|point| !point.valid())
        || upload.map_observer.is_some_and(|observer| !observer.valid()
            || point.is_none_or(|point| point.region != observer.region)
            || (upload.party.is_none() && upload.nearby.is_none() && upload.nearby_objects.is_none()))
        || upload.party.as_deref().is_some_and(|party| !valid_party(party, &upload.target.name))
        || !valid_party_members(&upload.party_members)
        || upload.nearby.as_ref().is_some_and(|nearby| !nearby.valid(&upload.target.name, point))
        || upload.nearby_objects.as_ref().is_some_and(|objects| point.is_none() || !objects.valid())
        || upload.pets.as_ref().is_some_and(|pets| !pets.valid())
        || upload.taxi.as_ref().is_some_and(|taxi| !taxi.valid())
        || upload.guild.as_ref().is_some_and(|guild| !guild.valid(&upload.target.name))
        || upload.academy.as_ref().is_some_and(|academy| !academy.valid(&upload.target.name))
        || upload.quests.as_ref().is_some_and(|quests| !quests.valid())
        || upload.town_shops.as_ref().is_some_and(|shops| !shops.valid(point.is_some()))
        || upload.players.as_ref().is_some_and(|players| !players.valid(&upload.target.name))
    {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid live measurements."));
    }
    if let Some(pets) = upload.pets.as_mut() {
        pets.attach_model_names(upload.pet_model_names.as_ref());
    }
    let measurements = app.live_measurements.clone();
    let (id, changes) = app.db(move |db| {
        let mut tx = db.transaction()?;
        let binding = report_observation(&tx, &upload, &hash)?;
        let id = binding.character;
        let received_at = chrono::Utc::now().timestamp();
        let received = Instant::now();
        let observed_at = upload.observed_at.filter(|at| {
            (1..=ONLINE_SECONDS).contains(&at.saturating_sub(upload.target.at))
                && at.abs_diff(received_at) <= REPORT_CLOCK_SKEW as u64
        });
        let publisher_now = upload.target.at + (received_at - binding.received_at).max(0);
        let fresh_at = observed_at.filter(|at| at.abs_diff(publisher_now) <= MAX_AGE.as_secs());
        let scoped_at = upload.observed_at.filter(|at| {
            (0..=ONLINE_SECONDS).contains(&at.saturating_sub(upload.target.at))
                && at.abs_diff(received_at) <= REPORT_CLOCK_SKEW as u64
                && at.abs_diff(publisher_now) <= MAX_AGE.as_secs()
        });
        if binding.live_trace && scoped_at.is_some() && let Some((targets, source)) = trace {
            values.insert("trace_targets".into(), targets);
            if let Some(source) = source {
                values.insert("trace_targets_source".into(), json!(source));
            }
        }
        if binding.live_job_suit && scoped_at.is_some() && let Some(suit) = suit {
            values.extend(suit);
        }
        if binding.live_reverse && scoped_at.is_some() && let Some(reverse) = reverse {
            values.extend(reverse);
        }
        let job = if binding.tracks_job && let Some(at) = fresh_at
            && let Ok(sequence) = i64::try_from(upload.sequence) && sequence > 0
        {
            JobReading::from_live(&values).map(|reading| (at, sequence, reading))
        } else { None };
        let botting_observation = fresh_at.zip(values.get("botting").and_then(Value::as_bool));
        let reading = fresh_at.and_then(|at| LiveReading::from_sample(at, &values));
        let pending = match &reading {
            Some(reading) => reading.has_pending(&tx, id)?,
            None => false,
        };
        let end_stall = fresh_at.is_some() && no_progress::can_end_live(&tx, id, &upload.game_session, &values)?;
        if pending || end_stall || job.is_some() || botting_observation.is_some_and(|(_, running)| !running) {
            // Reserve the write before accepting an observation that can change durable records.
            tx.commit()?;
            tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if report_observation(&tx, &upload, &hash)? != binding {
                return Err(ApiError(StatusCode::CONFLICT, "Measurements do not match the accepted game session."));
            }
        }
        let guild = upload.guild.map(|frame| Arc::new(LeasedObservation {
            observed_at: observed_at.unwrap_or(upload.target.at), received_at, received,
            frame: frame.bind(binding.guild.as_deref()),
        }));
        let academy = upload.academy.map(|frame| Arc::new(LeasedObservation {
            observed_at: observed_at.unwrap_or(upload.target.at), received_at, received, frame,
        }));
        let quests = upload.quests.map(|frame| Arc::new(LeasedObservation {
            observed_at: observed_at.unwrap_or(upload.target.at), received_at, received, frame,
        }));
        let town_shops = upload.town_shops.zip(scoped_at).map(|(frame, observed_at)| Arc::new(LeasedObservation {
            observed_at, received_at, received, frame,
        }));
        let players = upload.players.map(|frame| Arc::new(LeasedObservation {
            observed_at: observed_at.unwrap_or(upload.target.at), received_at, received, frame,
        }));
        let changes = measurements.record_with(id, Sample {
            reporter: Reporter { installation: binding.installation, account: binding.account,
                session: upload.game_session, credential: hash },
            at: upload.target.at, observed_at, botting_observation, bot_run: None, bot_observations: Vec::new(),
            sequence: upload.sequence, teleport: upload.teleport,
            received, received_at, point, map_observer: upload.map_observer,
            party: upload.party, party_members: upload.party_members,
            nearby: upload.nearby, nearby_objects: upload.nearby_objects, pets: upload.pets, taxi: upload.taxi,
            guild, academy, quests, town_shops, players, values,
        }, |sample, previous| {
            let fresh = received.elapsed() < MAX_AGE;
            sample.bot_run = BotRun::update(previous.and_then(|sample| sample.bot_run),
                botting_observation.filter(|_| fresh), binding.botting_since, received);
            let mut previous_botting = match previous {
                Some(previous) => previous.botting_observation
                    .filter(|(prior, _)| fresh_at.is_some_and(|at| *prior <= at))
                    .map(|(_, botting)| botting),
                None => binding.botting,
            };
            let mut observed_stop = false;
            if let Some((at, false)) = botting_observation.filter(|_| fresh && previous_botting == Some(true)) {
                let last_stop = presence::last_live_stop(&tx, id, sample.at)?;
                if last_stop.is_some_and(|sequence| previous.is_none_or(|sample| sample.sequence <= sequence)) {
                    previous_botting = Some(false);
                } else {
                    let prior_received = previous.map_or(binding.received_at, |sample| {
                        sample.received_at.saturating_sub(MAX_AGE.as_secs() as i64).max(binding.received_at)
                    });
                    observed_stop = presence::Stop {
                        character: id, installation: binding.installation, account: binding.account,
                        session: Some(&sample.reporter.session), observed_at: at, prior_received, received_at,
                    }.live_sample(&tx, sample.at, sample.sequence)?;
                }
            }
            let reminders = match reading.filter(|_| pending && fresh) {
                Some(reading) => reading.deliver(&tx, id, received_at, previous_botting)?,
                None => false,
            };
            if end_stall && fresh && fresh_at.is_some_and(|at| {
                previous.and_then(|sample| sample.observed_at).is_none_or(|prior| prior <= at)
            }) {
                no_progress::clear(&tx, id)?;
            }
            let job_history = if let Some((observed_at, sequence, reading)) = job.filter(|_| fresh)
                && previous.and_then(|sample| sample.observed_at).is_none_or(|prior| prior <= observed_at)
            {
                LiveJob { character: id, installation: binding.installation, account: binding.account,
                    session: &sample.reporter.session, report_at: sample.at, observed_at, sequence, reading }.record(&tx)?
            } else { false };
            tx.commit()?;
            Ok(DeliveryChanges { reminders, observed_stop, job_history })
        })?;
        Ok((id, changes))
    }).await?;
    if changes.measurements {
        let _ = app.view_changes.send(crate::live::Change::Overview(id));
    }
    if changes.bot_run {
        let _ = app.view_changes.send(crate::live::Change::BottingRun(id));
    }
    if changes.character_level {
        let _ = app.view_changes.send(crate::live::Change::CharacterLevel(id));
    }
    if changes.map_area {
        let _ = app.view_changes.send(crate::live::Change::MapFocus(id));
    } else if let Some(height) = changes.map_height {
        let _ = app.view_changes.send(crate::live::Change::MapHeight(id, height));
    }
    if changes.map_motion {
        let _ = app.view_changes.send(crate::live::Change::Radar(id));
    }
    if changes.location {
        let _ = app.view_changes.send(crate::live::Change::Position(id));
    }
    if changes.training_sightings {
        let _ = app.view_changes.send(crate::live::Change::TrainingSighting(id));
    }
    if changes.pets {
        let _ = app.view_changes.send(crate::live::Change::Pets(id));
    }
    if changes.party_roster {
        let _ = app.view_changes.send(crate::live::Change::PartyRoster(id));
    }
    if changes.taxi {
        let _ = app.view_changes.send(crate::live::Change::Taxi(id));
    }
    if changes.guild {
        let _ = app.view_changes.send(crate::live::Change::GuildRoster(id));
    }
    if changes.academy {
        let _ = app.view_changes.send(crate::live::Change::Academy(id));
    }
    if changes.quests {
        let _ = app.view_changes.send(crate::live::Change::ActiveQuests(id));
    }
    if changes.town_shops {
        let _ = app.view_changes.send(crate::live::Change::TownShops(id));
    }
    if changes.players {
        let _ = app.view_changes.send(crate::live::Change::NearbyPlayers(id));
    }
    if changes.overlay_panels {
        let _ = app.view_changes.send(crate::live::Change::OverlayMeasurements(id));
    }
    if changes.reminders {
        let _ = app.view_changes.send(crate::live::Change::ReminderInbox(None));
    }
    if changes.job_history || changes.observed_stop {
        let _ = app.view_changes.send(crate::live::Change::HistoryEvents(id));
    }
    if changes.observed_stop {
        let _ = app.view_changes.send(crate::live::Change::AlertInbox(None));
    }
    Ok(StatusCode::NO_CONTENT)
}

fn validate_scope(scope: &Scope) -> Result<()> {
    if scope.server.as_ref().is_some_and(|server| !label(server, 120)) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid map server."));
    }
    if scope.focus.is_some_and(|id| id <= 0) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid focused character."));
    }
    Ok(())
}

pub async fn get(State(app): State<App>, headers: HeaderMap, Query(scope): Query<Scope>) -> Result<Response> {
    let viewer = auth::user(&app, &headers).await?.id;
    validate_scope(&scope)?;
    let measurements = app.live_measurements.clone();
    let (frame, _) = app.db(move |db| measurements.snapshot(db, viewer, &scope)).await?;
    Ok(Json(frame).into_response())
}

pub async fn upgrade(
    State(app): State<App>,
    headers: HeaderMap,
    Query(mut scope): Query<Scope>,
    ws: WebSocketUpgrade,
) -> Result<Response> {
    if headers.get(header::ORIGIN).map(|value| value.as_bytes()) != Some(app.origin.as_bytes()) {
        return Err(ApiError(StatusCode::FORBIDDEN, "WebSocket origin rejected."));
    }
    let viewer = auth::user_with_scope(&app, &headers, scope.cache_scope.take()).await?;
    validate_scope(&scope)?;
    Ok(ws.max_message_size(1024).max_frame_size(1024)
        .on_upgrade(move |socket| stream(socket, app, viewer, scope)).into_response())
}

async fn stream(mut socket: WebSocket, app: App, viewer: auth::User, scope: Scope) {
    let mut measurements_changed = app.live_measurements.changes.subscribe();
    let mut roster_changed = app.changes.subscribe();
    let mut ping = tokio::time::interval(Duration::from_secs(15));
    ping.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    ping.tick().await;
    let mut last = None;
    loop {
        let measurements = app.live_measurements.clone();
        let session = viewer.session_digest().to_owned();
        let projection = scope.clone();
        let player = viewer.id;
        let Ok(state) = app.db(move |db| {
            let tx = db.transaction()?;
            // Access expires at the stored deadline even on a completely idle socket.
            let access_until: Option<i64> = tx.query_row(
                "SELECT min(s.expires,coalesce((
                    SELECT min(x.expires_at) FROM friend_grant_expirations x
                    JOIN sroster_friendgrant g ON g.id=x.grant_id
                    WHERE g.grantee_id=s.player AND x.expires_at>unixepoch()
                ),s.expires)) FROM web_sessions s WHERE s.digest=?1 AND s.player=?2 AND s.expires>unixepoch()",
                params![session, player], |row| row.get(0),
            ).optional()?;
            access_until.map(|until| Ok((measurements.snapshot(&tx, player, &projection)?, until))).transpose()
        }).await else { return };
        let Some(((frame, expires), access_until)) = state else {
            let _ = socket.send(Message::Close(None)).await;
            return;
        };
        if last.as_ref() != Some(&frame) {
            let Ok(body) = serde_json::to_string(&frame) else { return };
            if !crate::live::send(&mut socket, Message::Text(body.into())).await { return; }
            last = Some(frame);
        }
        // Coalesce a burst from multiple bots. Quiet sockets sleep until a
        // relevant sample, lease, permission, or connection deadline.
        let next_frame = tokio::time::Instant::now() + Duration::from_millis(250);
        let mut dirty = false;
        loop {
            tokio::select! {
                _ = tokio::time::sleep_until(next_frame), if dirty => break,
                _ = crate::live::until_unix(Some(access_until)) => break,
                _ = crate::live::until_instant(expires) => break,
                result = roster_changed.changed() => {
                    if result.is_err() { return; }
                    break;
                }
                result = measurements_changed.recv() => match result {
                    Ok(change) if scope.focus.is_none_or(|id| id == change.character)
                        && (scope.actors != Some(false) || change.values_or_position) => dirty = true,
                    Ok(_) => (),
                    Err(broadcast::error::RecvError::Lagged(_)) => dirty = true,
                    Err(broadcast::error::RecvError::Closed) => return,
                },
                _ = ping.tick() => {
                    if !crate::live::send(&mut socket, Message::Ping(Default::default())).await { return; }
                }
                message = socket.recv() => match message {
                    Some(Ok(Message::Ping(_) | Message::Pong(_))) => (),
                    _ => return,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
