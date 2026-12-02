use super::{coordinates::outdoor_region, routes};
use crate::{
    auth, commands,
    db::{ApiError, App, Result},
    live::Change,
    live_measurements::Point,
    roster::{ONLINE_SECONDS, VISIBLE},
    telemetry,
};
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
};
use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

pub(crate) mod job;

#[cfg(test)]
mod tests;

const REQUEST_LIFETIME: i64 = 45;
const RESULT_LIFETIME: i64 = 15 * 60;

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Mode {
    Walking,
    AllowTeleports,
    JobFerries,
}

impl Mode {
    fn label(self) -> &'static str {
        match self {
            Self::Walking => "walking",
            Self::AllowTeleports => "allow_teleports",
            Self::JobFerries => job::MODE,
        }
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Destination {
    region: u16,
    x: f64,
    y: f64,
    z: Option<f64>,
}

impl From<Point> for Destination {
    fn from(point: Point) -> Self {
        Self { region: point.region, x: point.x, y: point.y, z: Some(point.z) }
    }
}

impl Destination {
    fn valid_coordinates(&self) -> bool {
        [Some(self.x), Some(self.y), self.z].into_iter().flatten().all(|n| n.is_finite() && n.abs() <= 1_000_000.)
    }

    fn xy(&self) -> [f64; 2] { [self.x, self.y] }
    fn position(&self) -> ([f64; 2], Option<f64>) { (self.xy(), self.z) }
    fn regional_position(&self) -> (u16, [f64; 2], Option<f64>) { (self.region, self.xy(), self.z) }
    fn cave_region(&self) -> Option<u16> { (self.region >= 0x8000).then_some(self.region) }

    fn valid_reporter_position(&self) -> bool {
        self.z.is_some() && self.valid_coordinates()
            && (self.cave_region().is_some() || outdoor_region(self.x, self.y) == Some(self.region))
    }
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Itinerary {
    start: Option<Destination>,
    #[serde(default)]
    stops: Vec<Destination>,
    training: Option<routes::Training>,
}

impl Itinerary {
    fn points(&self) -> impl Iterator<Item = &Destination> {
        self.start.iter().chain(&self.stops)
    }

    fn valid_coordinates(&self) -> bool {
        self.stops.len() <= 30 && self.points().all(Destination::valid_coordinates)
            && self.training.as_ref().and_then(|t| t.radius).is_none_or(|radius| radius <= 1000)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Calculate {
    request_id: Uuid,
    mode: Mode,
    destination: Destination,
    itinerary: Option<Itinerary>,
}

struct Scope {
    installation: i64,
    account: Option<i64>,
    age: i64,
    server: String,
    session: Option<String>,
    disconnected: bool,
    report: Value,
    reported_at: i64,
}

fn scope(db: &Connection, actor: i64, character: i64) -> Result<Option<Scope>> {
    Ok(db.query_row(
        &format!("SELECT c.installation_id,c.account_id,unixepoch()-unixepoch(c.received_at),c.latest,c.server,
            f.session,f.game_disconnected_at IS NOT NULL,c.reported_at
          FROM sroster_character c JOIN sroster_installation i ON i.id=c.installation_id
          LEFT JOIN social_frames f ON f.character=c.id AND f.installation=c.installation_id AND f.account IS c.account_id
          WHERE {VISIBLE} AND c.id=?2 AND i.revoked_at IS NULL"),
        params![actor,character], |r| {
            let raw: String = r.get(3)?;
            Ok(Scope { installation:r.get(0)?,account:r.get(1)?,age:r.get(2)?,server:r.get(4)?,
                session:r.get(5)?,disconnected:r.get(6)?,reported_at:r.get(7)?,
                report:serde_json::from_str(&raw)
                    .map_err(|e|rusqlite::Error::FromSqlConversionFailure(3,rusqlite::types::Type::Text,Box::new(e)))? })
        },
    ).optional()?)
}

pub(crate) fn cancel_pending(db: &Connection, character: i64) -> Result<()> {
    db.execute("UPDATE native_route_requests SET status='cancelled'
        WHERE character=?1 AND status IN ('queued','running') AND expires>unixepoch()", [character])?;
    Ok(())
}

pub(crate) fn cancel_without_access(db: &Connection, owner: i64, actor: i64) -> Result<()> {
    db.execute(&format!("UPDATE native_route_requests SET status='cancelled'
        WHERE actor=?1 AND status IN ('queued','running') AND expires>unixepoch()
          AND character IN (SELECT c.id FROM sroster_character c WHERE c.owner_id=?2 AND NOT {VISIBLE})"),
        params![actor, owner])?;
    Ok(())
}

impl Scope {
    fn online(&self) -> bool {
        !self.disconnected && self.age <= ONLINE_SECONDS
    }

    fn reported_position(&self) -> Option<Destination> {
        Some(Destination {
            region: u16::try_from(self.report["region"].as_u64()?).ok()?,
            x: self.report["x"].as_f64()?, y: self.report["y"].as_f64()?, z: Some(self.report["z"].as_f64()?),
        })
    }

    fn supports(&self, mode: &str, destination: &Destination, position: Option<&Destination>) -> bool {
        self.online() && match mode {
            "walking" => {
                let (region, start) = position.map_or_else(
                    || (self.report["region"].as_u64().and_then(|region| u16::try_from(region).ok()),
                        self.report["x"].as_f64().zip(self.report["y"].as_f64())),
                    |point| (Some(point.region), Some((point.x, point.y))),
                );
                self.report["route_walk"] == true && region.is_some_and(|region| {
                    region == destination.region || (self.report["route_walk_world"] == true
                        && start.and_then(|(x, y)| outdoor_region(x, y)) == Some(region)
                        && outdoor_region(destination.x, destination.y) == Some(destination.region))
                })
            }
            "allow_teleports" => self.report["route_teleports"] == true,
            _ => false,
        }
    }
}

fn unavailable() -> ApiError {
    ApiError(StatusCode::NOT_FOUND, "Route calculation unavailable.")
}

pub async fn capabilities(
    State(app): State<App>, Path(character): Path<i64>, headers: HeaderMap,
) -> Result<Json<Value>> {
    let actor = auth::user(&app, &headers).await?.id;
    let planner = app.job_routes.clone();
    let measurements = app.live_measurements.clone();
    app.db(move |db| {
        let scope = scope(db, actor, character)?.ok_or_else(unavailable)?;
        let capabilities = if let Some(planner) = planner
            && let Some(position) = job::reporter_position(db, &measurements, &scope, character)?
        {
            planner.capabilities(&scope.server, &position)
        } else {
            job::Capabilities::default()
        };
        Ok(Json(json!(capabilities)))
    }).await
}

pub async fn queue(
    State(app): State<App>,
    Path(character): Path<i64>,
    headers: HeaderMap,
    Json(input): Json<Calculate>,
) -> Result<(StatusCode,Json<Value>)> {
    let actor = auth::csrf_user(&app,&headers).await?.id;
    let routing = app.clone();
    let receipt = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let receipt = enqueue(&tx, &routing, actor, character, input)?;
        tx.commit()?;
        Ok(receipt)
    }).await?;
    publish_calculation(&app, actor, character);
    Ok((StatusCode::ACCEPTED,Json(receipt)))
}

pub(super) fn publish_calculation(app: &App, actor: i64, character: i64) {
    let _ = app.view_changes.send(Change::RouteCalculation { actor, character });
}

pub(super) fn enqueue_reverse(
    db: &Connection, app: &App, actor: i64, character: i64,
    request_id: Uuid, preview: &routes::Preview, itinerary: Option<Itinerary>,
) -> Result<Value> {
    let [destination, start] = preview.endpoints().ok_or(ApiError(
        StatusCode::CONFLICT, "The recorded route needs native coordinates at both ends to calculate a return route.",
    ))?;
    let as_destination = |(region, [x, y], z): (u16, [f64; 2], f64)| Destination { region, x, y, z: Some(z) };
    let mut itinerary = itinerary.unwrap_or_default();
    itinerary.start = Some(as_destination(start));
    itinerary.stops.reverse();
    enqueue(db, app, actor, character, Calculate {
        request_id,
        mode: Mode::AllowTeleports,
        destination: as_destination(destination),
        itinerary: Some(itinerary),
    })
}

fn enqueue(
    db: &Connection, app: &App, actor: i64, character: i64, input: Calculate,
) -> Result<Value> {
    let local = input.mode == Mode::JobFerries || input.itinerary.is_some();
    if !input.destination.valid_coordinates() || !local && input.destination.z.is_none()
    {
        return Err(ApiError(StatusCode::BAD_REQUEST,"Use finite destination coordinates within one million units."));
    }
    if let Some(itinerary) = &input.itinerary {
        if !itinerary.valid_coordinates() {
            return Err(ApiError(StatusCode::BAD_REQUEST, "Use a valid start, up to 30 stops and a training radius from 0 to 1000."));
        }
    }
    let request = input.request_id.to_string();
    let scope = scope(db,actor,character)?.ok_or_else(unavailable)?;
    let mode = input.mode.label();
    let destination = json!(input.destination).to_string();
    let itinerary = input.itinerary.as_ref().map(|plan| json!(plan).to_string());
    let now = Utc::now().timestamp();
    db.execute("DELETE FROM native_route_requests WHERE expires<=?1",[now-RESULT_LIFETIME])?;
    let prior: Option<(i64,i64,i64,Option<i64>,String,String,Option<String>)> = db.query_row(
        "SELECT actor,character,installation,account,mode,destination,itinerary FROM native_route_requests WHERE id=?1",
        [&request], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?)),
    ).optional()?;
    if let Some(prior) = prior {
        if prior == (actor,character,scope.installation,scope.account,mode.into(),destination,itinerary) {
            return Ok(json!({"id":request}));
        }
        return Err(ApiError(StatusCode::CONFLICT,"Request ID already used."));
    }
    if local {
        let position = job::reporter_position(db, &app.live_measurements, &scope, character)?;
        if !app.job_routes.as_ref().zip(position.as_ref()).is_some_and(|(planner, start)| {
            planner.supports(&scope.server, start, mode, &input.destination, input.itinerary.as_ref())
        }) {
            return Err(ApiError(StatusCode::CONFLICT, "Waypoint routing is unavailable for this character, mode or region."));
        }
    } else {
        let position = app.live_measurements.current_position(db, character)?.map(Destination::from);
        if !scope.supports(mode, &input.destination, position.as_ref()) {
            return Err(ApiError(StatusCode::CONFLICT,"This live publisher does not offer that route mode in the requested region."));
        }
    }
    if db.query_row(
        "SELECT EXISTS(SELECT 1 FROM native_route_requests WHERE character=?1 AND installation=?2 AND account IS ?3
         AND expires>?4 AND (status IN ('queued','running') OR coalesce(dispatched,created)>?4-5))",
        params![character,scope.installation,scope.account,now], |r|r.get::<_,bool>(0),
    )? {
        return Err(ApiError(StatusCode::TOO_MANY_REQUESTS,"Wait for the character’s current calculation or try again in five seconds."));
    }
    db.execute("INSERT INTO native_route_requests(id,actor,character,installation,account,destination,mode,status,created,expires,itinerary)
        VALUES(?1,?2,?3,?4,?5,?6,?7,'queued',?8,?9,?10)",
        params![request,actor,character,scope.installation,scope.account,destination,mode,now,now+REQUEST_LIFETIME,itinerary])?;
    Ok(json!({"id":request}))
}

struct Calculation {
    state: String,
    script: Option<String>,
    fares: Option<String>,
    quoted_at: i64,
    itinerary: Option<String>,
    inspection: Option<String>,
    walk_on: Option<String>,
    expires: i64,
}

impl Calculation {
    fn read(db: &Connection, scope: &Scope, actor: i64, character: i64, request: Uuid) -> Result<Self> {
        let now = Utc::now().timestamp();
        Ok(db.query_row(
            "SELECT CASE WHEN expires<=?6 AND status IN ('running','queued') THEN 'expired' ELSE status END,
                script,teleport_fares,coalesce(dispatched,created),itinerary,walk_on_preview,walk_on_steps,expires
             FROM native_route_requests WHERE id=?1 AND actor=?2 AND character=?3 AND installation=?4 AND account IS ?5 AND expires>?6-?7",
             params![request.to_string(),actor,character,scope.installation,scope.account,now,RESULT_LIFETIME],
            |r| Ok(Self { state: r.get(0)?, script: r.get(1)?, fares: r.get(2)?, quoted_at: r.get(3)?,
                itinerary: r.get(4)?, inspection: r.get(5)?, walk_on: r.get(6)?, expires: r.get(7)? }),
        ).optional()?.ok_or_else(unavailable)?)
    }

    fn walk_on_steps(&self) -> Result<Vec<routes::WalkOnStep>> {
        self.walk_on.as_deref().map(serde_json::from_str).transpose().map(Option::unwrap_or_default)
            .map_err(|_| unavailable())
    }

    fn preview(&self) -> Result<Option<routes::Preview>> {
        if let Some(raw) = &self.inspection {
            let mut preview: routes::Preview = serde_json::from_str(raw).map_err(|_| unavailable())?;
            preview.restore_inspected_arrivals();
            Ok(Some(preview))
        } else {
            self.script.as_deref().map(|script| routes::parse_with_walk_on(script, &self.walk_on_steps()?)).transpose()
        }
    }
}

pub(super) fn terrain_anchor(db: &Connection, actor: i64, character: i64, request: Uuid,
    leg: usize, waypoint: usize) -> Result<(String, u16, Option<f64>)> {
    let scope = scope(db, actor, character)?.ok_or_else(unavailable)?;
    let calculation = Calculation::read(db, &scope, actor, character, request)?;
    if calculation.state != "ready" {
        return Err(unavailable());
    }
    let (region, height) = calculation.preview()?.and_then(|preview| preview.terrain_position(leg, waypoint))
        .ok_or_else(unavailable)?;
    Ok((scope.server, region, height))
}

pub async fn status(
    State(app): State<App>, Path((character,request)): Path<(i64,Uuid)>, headers: HeaderMap,
) -> Result<Json<Value>> {
    let actor = auth::user(&app,&headers).await?.id;
    app.db(move |db| {
        let tx = db.transaction()?;
        calculation_snapshot(&tx, actor, character, request).map(Json)
    }).await
}

pub(crate) fn calculation_snapshot(db: &Connection, actor: i64, character: i64, request: Uuid) -> Result<Value> {
    let scope = scope(db, actor, character)?.ok_or_else(unavailable)?;
    let calculation = Calculation::read(db, &scope, actor, character, request)?;
    let mut preview = calculation.preview()?;
    if let (Some(preview), Some(raw)) = (&mut preview, &calculation.fares) {
        let fares = serde_json::from_str(raw).map_err(|_| unavailable())?;
        let quote = routes::FareQuote { at: calculation.quoted_at, fares,
            walk_on_steps: calculation.walk_on_steps()?, recorded_itinerary: None };
        if !preview.apply_quote(&quote, routes::FareSource::Calculation(request)) {
            return Err(unavailable());
        }
    }
    if let (Some(preview), Some(raw)) = (&mut preview, &calculation.itinerary) {
        let plan: Itinerary = serde_json::from_str(raw).map_err(|_| unavailable())?;
        if let Some(training) = plan.training {
            preview.set_training(&training, scope.report["radius"].as_f64());
        }
    }
    if let Some(preview) = preview.as_mut().filter(|_| calculation.state == "ready") {
        preview.set_terrain_source(request, calculation.expires.saturating_add(RESULT_LIFETIME));
    }
    Ok(json!({"status":calculation.state,"script":calculation.script,"preview":preview}))
}

pub(super) fn quote_for_script(
    db: &Connection, actor: i64, character: i64, request: Uuid, script: &str,
) -> Result<Option<routes::FareQuote>> {
    let Some(scope) = scope(db, actor, character)? else {
        return Ok(None);
    };
    let native: Option<(i64, String, String, Option<String>, Option<String>)> = db.query_row(
        "SELECT coalesce(dispatched,created),teleport_fares,script,walk_on_steps,itinerary FROM native_route_requests
         WHERE id=?1 AND actor=?2 AND character=?3 AND installation=?4 AND account IS ?5
           AND status='ready' AND script IS NOT NULL AND teleport_fares IS NOT NULL AND expires>unixepoch()-?6",
        params![request.to_string(), actor, character, scope.installation, scope.account, RESULT_LIFETIME],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
    ).optional()?;
    Ok(native.and_then(|(at, raw, original, walk_on, itinerary)| {
        let fares = serde_json::from_str(&raw).ok()?;
        let walk_on_steps: Vec<_> = walk_on.as_deref().map(serde_json::from_str).transpose().ok()?.unwrap_or_default();
        let recorded_itinerary = if walk_on_steps.is_empty() { None }
            else { itinerary.as_deref().map(serde_json::from_str).transpose().ok()? };
        routes::FareQuote { at, fares, walk_on_steps, recorded_itinerary }.for_script(&original, script)
    }))
}

pub async fn next(
    State(app): State<App>, headers: HeaderMap, Json(target): Json<commands::Target>,
) -> Result<Json<Value>> {
    let hash = telemetry::installation_hash(&headers)?;
    let measurements = app.live_measurements.clone();
    let (result, changed) = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (installation,character) = commands::target(&tx,&hash,&target.server,&target.name)?;
        let now = Utc::now().timestamp();
        let request = tx.query_row(
            "SELECT id,actor,account,mode,destination,expires FROM native_route_requests
             WHERE character=?1 AND installation=?2 AND status='queued' AND expires>?3 AND mode<>'job_ferries' AND itinerary IS NULL
             ORDER BY created,id LIMIT 1",
            params![character,installation,now], |r| {
                Ok((r.get::<_,String>(0)?,r.get::<_,i64>(1)?,r.get::<_,Option<i64>>(2)?,r.get::<_,String>(3)?,
                    r.get::<_,String>(4)?,r.get::<_,i64>(5)?))
            },
        ).optional()?;
        let Some((id,actor,account,mode,raw,expires)) = request else {
            return Ok((json!({"route":null}), None));
        };
        let destination: Destination = serde_json::from_str(&raw).map_err(|_|unavailable())?;
        let position = measurements.current_position(&tx, character)?.map(Destination::from);
        let valid = scope(&tx,actor,character)?.is_some_and(|s| {
            s.installation == installation && s.account == account
                && s.supports(&mode, &destination, position.as_ref())
        });
        let route = if valid {
            tx.execute("UPDATE native_route_requests SET status='running',dispatched=?2 WHERE id=?1",params![id,now])?;
            json!({"id":id,"server":target.server,"name":target.name,
                "mode":mode,"destination":destination,"expires":expires})
        } else {
            tx.execute("UPDATE native_route_requests SET status='cancelled' WHERE id=?1",[id])?;
            Value::Null
        };
        tx.commit()?;
        Ok((json!({"route":route}), Some((actor, character))))
    }).await?;
    if let Some((actor, character)) = changed {
        publish_calculation(&app, actor, character);
    }
    Ok(Json(result))
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    Ready,
    NoPath,
    Unavailable,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RouteOrigin {
    game_session: String,
    report_at: i64,
    sequence: u64,
    position: Destination,
}

#[derive(Deserialize)]
pub struct Finish {
    #[serde(flatten)]
    target: commands::Target,
    status: Outcome,
    script: Option<String>,
    teleport_fares: Option<Vec<Option<routes::TeleportFare>>>,
    reverse_teleport_gold: Option<Vec<Option<u32>>>,
    origin: Option<RouteOrigin>,
}

pub async fn finish(
    State(app): State<App>, Path(request): Path<Uuid>, headers: HeaderMap, Json(result): Json<Finish>,
) -> Result<StatusCode> {
    let hash = telemetry::installation_hash(&headers)?;
    let measurements = app.live_measurements.clone();
    let terrain = app.terrain.clone();
    let changed = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (installation,character) = commands::target(&tx,&hash,&result.target.server,&result.target.name)?;
        let id = request.to_string();
        let (actor,account,mode,old,old_script,expires,old_fares,destination):(i64,Option<i64>,String,String,Option<String>,i64,Option<String>,String) =
            tx.query_row("SELECT actor,account,mode,status,script,expires,teleport_fares,destination FROM native_route_requests
                WHERE id=?1 AND character=?2 AND installation=?3 AND mode<>'job_ferries' AND itinerary IS NULL",
                params![id,character,installation], |r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?,r.get(7)?)),
            ).optional()?.ok_or_else(unavailable)?;
        let now = Utc::now().timestamp();
        if old == "cancelled" || expires<=now {
            return Err(unavailable());
        }
        let current = scope(&tx,actor,character)?.filter(|s| s.account == account && s.installation == installation)
            .ok_or_else(unavailable)?;
        let invalid = || ApiError(StatusCode::BAD_REQUEST, "The publisher did not return a valid route.");
        if result.origin.as_ref().is_some_and(|origin| {
            !crate::social::valid_session(&origin.game_session) || !origin.position.valid_reporter_position()
                || origin.report_at > now + telemetry::REPORT_CLOCK_SKEW
        }) {
            return Err(invalid());
        }
        let mut quotes = result.teleport_fares;
        if quotes.iter().flatten().flatten().any(|fare| fare.reverse_gold.is_some()) {
            return Err(invalid());
        }
        if let Some(reverse_gold) = result.reverse_teleport_gold {
            let fares = quotes.as_mut().filter(|fares| fares.len() == reverse_gold.len()).ok_or_else(invalid)?;
            for (fare, gold) in fares.iter_mut().zip(reverse_gold) {
                if let Some(gold) = gold {
                    fare.as_mut().ok_or_else(invalid)?.reverse_gold = Some(gold);
                }
            }
        }
        let state = match (&result.status, &result.script, &quotes) {
            (Outcome::Ready, Some(script), fares) => {
                let mut preview = routes::parse(script)?;
                if !preview.is_native_route(mode == "allow_teleports")
                    || fares.as_ref().is_some_and(|fares| !preview.apply_teleport_fares(fares))
                {
                    return Err(invalid());
                }
                "ready"
            }
            (Outcome::NoPath, None, None) => "no_path",
            (Outcome::Unavailable, None, None) => "unavailable",
            _ => return Err(invalid()),
        };
        let fares = quotes.as_ref()
            .filter(|fares| fares.iter().any(Option::is_some))
            .map(|fares| json!(fares).to_string());
        if old != "running" {
            return if old == state && old_script == result.script && old_fares == fares { Ok(None) } else { Err(unavailable()) };
        }
        let destination = serde_json::from_str(&destination).map_err(|_| unavailable())?;
        let same_context = if let Some(origin) = result.origin {
            let later = measurements.current_position_after(&tx, character, origin.sequence)?.map(Destination::from)
                .or_else(|| (current.reported_at > origin.report_at).then(|| current.reported_position()).flatten());
            current.session.as_deref() == Some(origin.game_session.as_str())
                && current.supports(&mode, &destination, Some(&origin.position))
                && later.as_ref().is_none_or(|position| {
                    current.supports(&mode, &destination, Some(position))
                        && job::cave_standing(terrain.as_deref(), &current.server, position)
                            == job::cave_standing(terrain.as_deref(), &current.server, &origin.position)
                })
        } else {
            let position = measurements.current_position(&tx, character)?.map(Destination::from);
            current.supports(&mode, &destination, position.as_ref())
        };
        if !same_context {
            tx.execute("UPDATE native_route_requests SET status='cancelled' WHERE id=?1", [id])?;
            tx.commit()?;
            return Ok(Some((actor, character)));
        }
        tx.execute("UPDATE native_route_requests SET status=?2,script=?3,teleport_fares=?4 WHERE id=?1",
            params![id,state,result.script,fares])?;
        tx.commit()?;
        Ok(Some((actor, character)))
    }).await?;
    if let Some((actor, character)) = changed {
        publish_calculation(&app, actor, character);
    }
    Ok(StatusCode::NO_CONTENT)
}
