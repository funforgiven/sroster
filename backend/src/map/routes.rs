use crate::{
    auth,
    db::{ApiError, App, Result},
    roster::VISIBLE,
    telemetry::label,
};
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

use super::coordinates::{coordinate, native_region, section_position};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Script {
    script: String,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Point {
    line: usize,
    x: f64,
    y: f64,
    z: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    region: Option<u16>,
}

impl Point {
    pub(super) fn inspected(line: usize, region: u16, x: f64, y: f64, z: f64) -> Self {
        Self { line, x, y, z, region: (region >= 0x8000).then_some(region) }
    }

    pub(super) fn native_region(&self) -> Option<u16> {
        match self.region {
            Some(region) => (region >= 0x8000).then_some(region),
            None => super::coordinates::outdoor_region(self.x, self.y),
        }
    }

    fn matches_position(&self, ([x, y], z): ([f64; 2], Option<f64>)) -> bool {
        // The solver can project an explicit height to a standing surface
        // within two units. The remaining tolerance is script rounding.
        (self.x - x).abs() <= 0.001 && (self.y - y).abs() <= 0.001
            && z.is_none_or(|height| (self.z - height).abs() <= 2.001)
    }

    pub(super) fn matches_region(&self, region: u16, position: ([f64; 2], Option<f64>)) -> bool {
        self.native_region() == Some(region) && self.matches_position(position)
    }

    pub(super) fn matches_recorded(&self, region: u16, [x, y]: [f64; 2], z: f64) -> bool {
        self.native_region() == Some(region) && (self.x - x).abs() <= 0.001
            && (self.y - y).abs() <= 0.001 && (self.z - z).abs() <= 0.001
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct WalkOnLines {
    pub approach_line: usize,
    pub entry_line: usize,
    pub arrival_line: usize,
    pub source: String,
    pub destination: String,
}

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct WalkOnStep {
    pub lines: WalkOnLines,
    pub trigger: Point,
}

pub(super) struct WalkOnClip {
    pub approach: Point,
    pub entry: Point,
    pub waits: Vec<u32>,
    pub arrival: Point,
}

#[derive(Deserialize, Serialize)]
pub(super) struct TeleportStep {
    line: usize,
    source: String,
    destination: String,
    fare: Option<TeleportFare>,
    #[serde(skip_serializing_if = "Option::is_none")]
    walk_on_trigger: Option<Point>,
    #[serde(skip_serializing_if = "Option::is_none")]
    walk_on_arrival: Option<Point>,
}

impl TeleportStep {
    pub(super) fn new(line: usize, source: String, destination: String) -> Self {
        Self { line, source, destination, fare: None, walk_on_trigger: None, walk_on_arrival: None }
    }

    pub(super) fn with_walk_on(mut self, trigger: Point, arrival: Point) -> Self {
        self.walk_on_trigger = Some(trigger);
        self.walk_on_arrival = Some(arrival);
        self
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TeleportFare {
    gold: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    source_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    destination_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) reverse_gold: Option<u32>,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum FareSource {
    Calculation(uuid::Uuid),
    Library(i64),
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FareQuote {
    pub at: i64,
    pub fares: Vec<Option<TeleportFare>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub walk_on_steps: Vec<WalkOnStep>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recorded_itinerary: Option<super::native::Itinerary>,
}

impl FareQuote {
    pub(super) fn reversed(self) -> Option<Self> {
        if !self.walk_on_steps.is_empty() {
            return None;
        }
        let fares = self.fares.into_iter().rev().map(|fare| {
            let fare = fare?;
            Some(Some(TeleportFare {
                gold: fare.reverse_gold?,
                source_name: fare.destination_name,
                destination_name: fare.source_name,
                reverse_gold: Some(fare.gold),
            }))
        }).collect::<Option<Vec<_>>>()?;
        Some(Self { at: self.at, fares, walk_on_steps: Vec::new(), recorded_itinerary: None })
    }

    pub(super) fn for_script(self, original: &str, script: &str) -> Option<Self> {
        if original == script {
            return Some(self);
        }
        if reverse_script(original).ok()? == script {
            self.reversed()
        } else {
            None
        }
    }
}

#[derive(Deserialize, Serialize)]
struct FareEstimate {
    at: i64,
    source: FareSource,
}

#[derive(Deserialize, Serialize)]
struct TerrainSource {
    request: uuid::Uuid,
    expires_at: i64,
}

impl TeleportFare {
    pub(super) fn catalog(gold: u32, source: &str, destination: &str, reverse_gold: Option<u32>) -> Self {
        Self { gold, source_name: Some(source.into()), destination_name: Some(destination.into()), reverse_gold }
    }

    fn valid(&self) -> bool {
        [&self.source_name, &self.destination_name]
            .into_iter().flatten().all(|name| crate::telemetry::label(name, 120))
    }
}

#[derive(Default, Deserialize, Serialize)]
pub struct Preview {
    legs: Vec<Vec<Point>>,
    distance: f64,
    estimated_seconds: f64,
    wait_ms: u64,
    pub(super) teleports: usize,
    teleport_steps: Vec<TeleportStep>,
    estimated_gold: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fare_estimate: Option<FareEstimate>,
    skipped_lines: Vec<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    training: Option<TrainingPreview>,
    #[serde(skip_serializing_if = "Option::is_none")]
    preview_only: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    terrain_source: Option<TerrainSource>,
}

#[derive(Deserialize, Serialize)]
struct TrainingPreview { x: f64, y: f64, radius: Option<f64> }

impl Preview {
    pub(super) fn endpoints(&self) -> Option<[(u16, [f64; 2], f64); 2]> {
        let first = self.legs.first()?.first()?;
        let last = self.legs.last()?.last()?;
        Some([
            (first.native_region()?, [first.x, first.y], first.z),
            (last.native_region()?, [last.x, last.y], last.z),
        ])
    }

    pub(super) fn set_terrain_source(&mut self, request: uuid::Uuid, expires_at: i64) {
        self.terrain_source = Some(TerrainSource { request, expires_at });
    }

    pub(super) fn terrain_position(&self, leg: usize, waypoint: usize) -> Option<(u16, Option<f64>)> {
        let point = self.legs.get(leg)?.get(waypoint)?;
        let region = point.native_region()?;
        Some((region, (region >= 0x8000).then_some(point.z)))
    }

    pub(super) fn restore_inspected_arrivals(&mut self) {
        if self.legs.len() != self.teleport_steps.len() + 1 {
            return;
        }
        // Stored inspection previews used the crossing's ordinal for the first point after it.
        for (step, legs) in self.teleport_steps.iter_mut().zip(self.legs.windows(2)) {
            if step.walk_on_trigger.is_some() && step.walk_on_arrival.is_none()
                && legs[0].last().is_some_and(|before| before.line < step.line)
                && let Some(arrival) = legs[1].first().filter(|point| point.line == step.line)
            {
                step.walk_on_arrival = Some(arrival.clone());
            }
        }
    }

    pub(super) fn inspected(
        legs: Vec<Vec<Point>>,
        teleport_steps: Vec<TeleportStep>,
        quote: &FareQuote,
        source: FareSource,
    ) -> Option<Self> {
        let walk_on = teleport_steps.iter().filter(|step| step.walk_on_trigger.is_some()).count();
        if walk_on == 0 {
            return None;
        }
        let teleports = teleport_steps.len();
        let distance: f64 = legs.iter().flat_map(|leg| leg.windows(2))
            .map(|points| (points[1].x - points[0].x).hypot(points[1].y - points[0].y)).sum();
        let wait_ms = (teleports - walk_on) as u64 * 10_000;
        // The worker estimates all crossings at 25 seconds. Only named
        // crossings have an established script wait at this stage.
        let estimated_seconds = distance / 5. + teleports as f64 * 25.;
        let mut preview = Self { legs, distance, estimated_seconds, wait_ms, teleports, teleport_steps,
            preview_only: Some(true), ..Self::default() };
        preview.apply_quote(quote, source).then_some(preview)
    }

    pub(super) fn is_native_route(&self, allows_teleports: bool) -> bool {
        !self.legs.is_empty() && self.skipped_lines.is_empty()
            && (allows_teleports || self.teleports == 0)
    }

    pub(super) fn teleport_pairs(&self) -> impl Iterator<Item = (&str, &str)> {
        self.teleport_steps.iter().map(|step| (step.source.as_str(), step.destination.as_str()))
    }

    pub(super) fn matches_itinerary(
        &self, cave: Option<u16>, start: ([f64; 2], Option<f64>),
        stops: impl Iterator<Item = ([f64; 2], Option<f64>)>,
        end: ([f64; 2], Option<f64>),
    ) -> bool {
        let Some(first) = self.legs.first().and_then(|leg| leg.first()) else { return false };
        let Some(last) = self.legs.last().and_then(|leg| leg.last()) else { return false };
        if cave.is_some() && (self.legs.len() != 1 || self.wait_ms > 0 || self.teleports > 0) {
            return false;
        }
        if !(first.matches_position(start) && last.matches_position(end)) {
            return false;
        }
        let mut stops = stops.peekable();
        for point in self.legs.iter().flatten() {
            if point.region != cave || (cave.is_none() && super::coordinates::outdoor_region(point.x, point.y).is_none()) {
                return false;
            }
            while stops.next_if(|&stop| point.matches_position(stop)).is_some() {}
        }
        stops.next().is_none()
    }

    pub(super) fn matches_regional_itinerary(
        &self,
        start: (u16, [f64; 2], Option<f64>),
        stops: impl Iterator<Item = (u16, [f64; 2], Option<f64>)>,
        end: (u16, [f64; 2], Option<f64>),
        allowed: impl Fn(u16) -> bool,
    ) -> bool {
        let matches = |p: &Point, (region, xy, z)| p.matches_region(region, (xy, z));
        let Some(first) = self.legs.first().and_then(|leg| leg.first()) else { return false };
        let Some(last) = self.legs.last().and_then(|leg| leg.last()) else { return false };
        if !(matches(first, start) && matches(last, end)) {
            return false;
        }
        let mut stops = stops.peekable();
        for point in self.legs.iter().flatten() {
            if !point.native_region().is_some_and(&allowed) {
                return false;
            }
            while stops.next_if(|&stop| matches(point, stop)).is_some() {}
        }
        stops.next().is_none()
    }

    pub(super) fn regional_fares(
        &self,
        mut quote: impl FnMut(&str, &str, usize, &Point, &Point) -> Option<TeleportFare>,
    ) -> Option<Vec<Option<TeleportFare>>> {
        if self.legs.len() != self.teleport_steps.len() + 1 {
            return None;
        }
        self.teleport_steps.iter().zip(self.legs.windows(2)).map(|(step, legs)| {
            let before = legs[0].last()?;
            let after = legs[1].first()?;
            if !(before.line < step.line && step.line < after.line) {
                return None;
            }
            quote(&step.source, &step.destination, step.line, before, after).map(Some)
        }).collect()
    }

    pub(super) fn set_training(&mut self, input: &Training, active_radius: Option<f64>) {
        if let Some(end) = self.legs.last().and_then(|leg| leg.last()) {
            self.training = Some(TrainingPreview { x: end.x, y: end.y,
                radius: input.radius.map(f64::from).or(active_radius.filter(|r| (0.0..=1000.0).contains(r))),
            });
        }
    }

    pub(super) fn apply_teleport_fares(&mut self, fares: &[Option<TeleportFare>]) -> bool {
        if fares.len() != self.teleport_steps.len() || fares.iter().flatten().any(|fare| !fare.valid()) {
            return false;
        }
        for (step, fare) in self.teleport_steps.iter_mut().zip(fares) {
            step.fare.clone_from(fare);
        }
        self.estimated_gold = fares.iter().map(|fare| fare.as_ref().map(|fare| u64::from(fare.gold))).sum();
        true
    }

    pub(super) fn apply_quote(&mut self, quote: &FareQuote, source: FareSource) -> bool {
        if !quote.fares.iter().any(Option::is_some) || !self.apply_teleport_fares(&quote.fares) {
            return false;
        }
        self.fare_estimate = Some(FareEstimate { at: quote.at, source });
        true
    }
}

fn waypoint(args: &[&str], line: usize) -> Option<Point> {
    let (x, y, z, region) = match args {
        [x, y, z] => (coordinate(x)?, coordinate(y)?, coordinate(z)?, None),
        [region, x, y, z] => (coordinate(x)?, coordinate(y)?, coordinate(z)?, Some(native_region(region)?)),
        [rx, ry, x, y, z] => {
            let (x, y) = section_position(rx.parse().ok()?, ry.parse().ok()?, coordinate(x)?, coordinate(y)?);
            (x, y, coordinate(z)?, None)
        }
        _ => return None,
    };
    Some(Point { line, x, y, z, region })
}

pub(super) fn parse(script: &str) -> Result<Preview> {
    parse_with_walk_on(script, &[])
}

impl WalkOnLines {
    pub(super) fn clip(&self, lines: &[&str]) -> Option<WalkOnClip> {
        if self.entry_line != self.approach_line.checked_add(1)?
            || self.arrival_line <= self.entry_line.checked_add(1)? {
            return None;
        }
        let read_walk = |line: usize| recorded_walk(lines.get(line.checked_sub(1)?)?, line);
        let waits = lines.get(self.entry_line..self.arrival_line - 1)?.iter()
            .map(|line| line.strip_prefix("wait,")?.parse::<u32>().ok()).collect::<Option<Vec<_>>>()?;
        Some(WalkOnClip { approach: read_walk(self.approach_line)?, entry: read_walk(self.entry_line)?,
            waits, arrival: read_walk(self.arrival_line)? })
    }
}

pub(super) fn recorded_walk(text: &str, line: usize) -> Option<Point> {
    let (verb, args) = text.split_once(',')?;
    (verb == "walk").then_some(())?;
    waypoint(&args.split(',').map(str::trim).collect::<Vec<_>>(), line)
}

pub(super) fn parse_with_walk_on(script: &str, walk_on: &[WalkOnStep]) -> Result<Preview> {
    if script.len() > 64 * 1024 || script.lines().count() > 1024 {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Scripts support up to 64 KiB and 1024 lines.",
        ));
    }
    let mut result = Preview::default();
    let mut leg: Vec<Point> = Vec::new();
    let invalid_crossing = || ApiError(StatusCode::BAD_REQUEST, "Invalid recorded portal in route.");
    let crossings = if walk_on.is_empty() {
        Vec::new()
    } else {
        let lines: Vec<_> = script.lines().collect();
        if walk_on.windows(2).any(|pair| pair[0].lines.arrival_line > pair[1].lines.approach_line) {
            return Err(invalid_crossing());
        }
        walk_on.iter().map(|step| {
            let arrival = step.lines.clip(&lines).ok_or_else(invalid_crossing)?.arrival;
            Ok((step, arrival))
        }).collect::<Result<Vec<_>>>()?
    };
    let mut crossings = crossings.into_iter().peekable();
    for (index, raw) in script.lines().enumerate() {
        let line = index + 1;
        if let Some((step, arrival)) = crossings.next_if(|(step, _)| step.lines.entry_line == line) {
            let before = leg.last().filter(|point| point.line == step.lines.approach_line)
                .ok_or_else(invalid_crossing)?;
            result.distance += (before.x - step.trigger.x).hypot(before.y - step.trigger.y);
            result.legs.push(std::mem::take(&mut leg));
            result.teleports += 1;
            result.teleport_steps.push(TeleportStep::new(line, step.lines.source.clone(), step.lines.destination.clone())
                .with_walk_on(step.trigger.clone(), arrival));
            continue;
        }
        let raw = raw.trim().trim_start_matches('\u{feff}');
        if raw.is_empty() || raw.starts_with("//") || raw.starts_with('#') {
            continue;
        }
        let fields: Vec<_> = raw.split(',').map(str::trim).collect();
        let (op, args) = fields.split_first().expect("split always yields a field");
        match op.to_ascii_lowercase().as_str() {
            "walk" => {
                if let Some(point) = waypoint(args, line) {
                    if leg.last().is_some_and(|prev| prev.region != point.region) {
                        result.legs.push(std::mem::take(&mut leg));
                    } else if let Some(prev) = leg.last() {
                        result.distance += (point.x - prev.x).hypot(point.y - prev.y);
                    }
                    leg.push(point);
                } else {
                    return Err(ApiError(
                        StatusCode::BAD_REQUEST,
                        "Invalid walk coordinates.",
                    ));
                }
            }
            "wait" => {
                let [value] = args else {
                    return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid wait duration."));
                };
                let ms = value
                    .parse::<u32>()
                    .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "Invalid wait duration."))?;
                result.wait_ms += u64::from(ms);
            }
            "teleport" => {
                let [source, destination] = args else {
                    return Err(missing_teleport());
                };
                if source.is_empty() || destination.is_empty() {
                    return Err(missing_teleport());
                }
                if !leg.is_empty() {
                    result.legs.push(std::mem::take(&mut leg));
                }
                result.teleports += 1;
                result.teleport_steps.push(TeleportStep::new(line, (*source).to_owned(), (*destination).to_owned()));
            }
            _ => result.skipped_lines.push(line),
        }
    }
    if !leg.is_empty() {
        result.legs.push(leg);
    }
    if result.legs.is_empty() {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Add at least one walk waypoint.",
        ));
    }
    result.estimated_seconds =
        result.distance / 5. + result.wait_ms as f64 / 1000. + 15. * result.teleports as f64;
    result.estimated_gold = (result.teleports == 0).then_some(0);
    Ok(result)
}

fn missing_teleport() -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, "A teleport needs its source and destination.")
}

pub(super) fn reverse_script(script: &str) -> Result<String> {
    let preview = parse(script)?;
    if !preview.skipped_lines.is_empty() || preview.legs.iter().map(Vec::len).sum::<usize>() < 2 {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Reverse needs at least two waypoints and only walk, wait or teleport commands."));
    }
    let (prefix, body) = script.strip_prefix('\u{feff}').map_or(("", script), |body| ("\u{feff}", body));
    let lines: Vec<_> = body.split_inclusive('\n').map(|line| {
        if let Some(body) = line.strip_suffix("\r\n") { (body, "\r\n") }
        else if let Some(body) = line.strip_suffix('\n') { (body, "\n") }
        else { (line, "") }
    }).collect();
    let mut reversed = String::with_capacity(script.len());
    reversed.push_str(prefix);
    for ((line, _), (_, ending)) in lines.iter().rev().zip(&lines) {
        if let Some((op, args)) = line.split_once(',')
            && op.trim().trim_start_matches('\u{feff}').eq_ignore_ascii_case("teleport")
            && let Some((source, target)) = args.split_once(',')
        {
            reversed.push_str(op);
            reversed.push(',');
            reversed.push_str(target);
            reversed.push(',');
            reversed.push_str(source);
        } else {
            reversed.push_str(line);
        }
        reversed.push_str(ending);
    }
    Ok(reversed)
}

pub(crate) struct TrainingScript {
    pub(crate) text: String,
    pub(crate) needs_named_gates: bool,
}

pub(crate) fn training_script(script: &str) -> Result<TrainingScript> {
    let unsupported = || ApiError(
        StatusCode::BAD_REQUEST, "Training scripts accept walk, wait and teleport only.",
    );
    if !parse(script)?.is_native_route(true) {
        return Err(unsupported());
    }
    let mut native = String::new();
    let mut needs_named_gates = false;
    for line in script.lines() {
        let line = line.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with("//") || line.starts_with('#') {
            continue;
        }
        if line.chars().any(|ch| ch.is_control() || matches!(ch, '\u{2028}' | '\u{2029}' | '\u{feff}')) {
            return Err(unsupported());
        }
        let mut fields = line.split(',').map(str::trim);
        let command = fields.next().expect("split yields a command").to_ascii_lowercase();
        let args: Vec<_> = fields.collect();
        if command == "teleport" {
            if args.iter().any(|gate| !label(gate, 120) || gate.contains('|')) {
                return Err(unsupported());
            }
            needs_named_gates |= args.iter().any(|gate| {
                !gate.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
            });
        } else if !line.is_ascii() {
            return Err(unsupported());
        }
        native.push_str(&command);
        for arg in args {
            native.push(',');
            native.push_str(arg);
        }
        native.push('\n');
    }
    if native.len() > 64 * 1024 {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Training script is larger than 64 KiB."));
    }
    Ok(TrainingScript { text: native, needs_named_gates })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DraftPoint { x: f64, y: f64, z: f64 }

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Training { pub(super) radius: Option<u16> }

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Draft { region: u16, points: Vec<DraftPoint>, training: Option<Training> }

pub async fn draft(
    State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap, Json(input): Json<Draft>,
) -> Result<Json<serde_json::Value>> {
    let player = auth::csrf_user(&app, &headers).await?;
    if !(2..=32).contains(&input.points.len()) || input.points.iter().any(|point| {
        [point.x, point.y, point.z].iter().any(|n| !n.is_finite() || n.abs() > 1_000_000.)
    }) || input.training.as_ref().and_then(|training| training.radius).is_some_and(|radius| radius > 1000) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Use 2–32 valid waypoints and a training radius from 0 to 1000."));
    }
    app.db(move |db| {
        let (region, radius): (Option<u16>, Option<f64>) = db.query_row(&format!(
            "SELECT json_extract(c.latest,'$.region'),json_extract(c.latest,'$.radius')
             FROM sroster_character c WHERE {VISIBLE} AND c.id=?2"), params![player.id,id], |row| Ok((row.get(0)?,row.get(1)?)))?;
        if region != Some(input.region) {
            return Err(ApiError(StatusCode::CONFLICT, "The map region has changed. Check the waypoints."));
        }
        let cave = input.region >= 0x8000;
        let script = input.points.iter().map(|p| {
            if cave { format!("walk,{},{},{},{}",input.region,p.x,p.y,p.z) }
            else { format!("walk,{},{},{}",p.x,p.y,p.z) }
        }).collect::<Vec<_>>().join("\n");
        let mut preview = parse(&script)?;
        if let Some(training) = input.training {
            preview.set_training(&training, radius);
        }
        Ok(Json(serde_json::json!({"script":script,"preview":preview})))
    }).await
}

pub(super) fn visible_server(db: &Connection, player: i64, character: i64) -> Result<String> {
    Ok(db.query_row(
        &format!("SELECT c.server FROM sroster_character c WHERE c.id=?2 AND {VISIBLE}"),
        params![player, character],
        |row| row.get(0),
    )?)
}

pub async fn preview(
    State(app): State<App>,
    Path(id): Path<i64>,
    headers: HeaderMap,
    Json(input): Json<Script>,
) -> Result<Json<Preview>> {
    let player = auth::csrf_user(&app, &headers).await?;
    app.db(move |db| {
        visible_server(db, player.id, id)?;
        Ok(Json(parse(&input.script)?))
    })
    .await
}
