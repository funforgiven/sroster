use crate::{
    auth,
    db::{ApiError, App, Result},
    roster::VISIBLE,
};
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Script {
    script: String,
}

#[derive(Serialize)]
pub struct Point {
    line: usize,
    x: f64,
    y: f64,
    z: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    region: Option<u16>,
}

#[derive(Default, Serialize)]
pub struct Preview {
    legs: Vec<Vec<Point>>,
    distance: f64,
    estimated_seconds: f64,
    wait_ms: u64,
    teleports: usize,
    skipped_lines: Vec<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    training: Option<TrainingPreview>,
}

#[derive(Serialize)]
struct TrainingPreview { x: f64, y: f64, radius: Option<f64> }

impl Preview {
    pub(super) fn is_native_route(&self, allows_teleports: bool) -> bool {
        !self.legs.is_empty() && self.skipped_lines.is_empty()
            && (allows_teleports || self.teleports == 0)
    }
}

fn coordinate(s: &str) -> Option<f64> {
    s.parse::<f64>().ok().filter(|n| n.abs() <= 1_000_000.)
}

fn waypoint(args: &[&str], line: usize) -> Option<Point> {
    let (x, y, z, region) = match args {
        [x, y, z] => (coordinate(x)?, coordinate(y)?, coordinate(z)?, None),
        [region, x, y, z] => {
            let region = region.parse::<u16>().ok().or_else(|| region.parse::<i16>().ok().map(|n| n as u16))?;
            (coordinate(x)?, coordinate(y)?, coordinate(z)?, Some(region))
        }
        [rx, ry, x, y, z] => {
            let rx = f64::from(rx.parse::<u8>().ok()?);
            let ry = f64::from(ry.parse::<u8>().ok()?);
            (
                (rx - 135.) * 192. + coordinate(x)? / 10.,
                (ry - 92.) * 192. + coordinate(y)? / 10.,
                coordinate(z)?,
                None,
            )
        }
        _ => return None,
    };
    Some(Point { line, x, y, z, region })
}

pub(super) fn parse(script: &str) -> Result<Preview> {
    if script.len() > 64 * 1024 || script.lines().count() > 1024 {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Scripts support up to 64 KiB and 1024 lines.",
        ));
    }
    let mut result = Preview::default();
    let mut leg: Vec<Point> = Vec::new();
    for (index, raw) in script.lines().enumerate() {
        let line = index + 1;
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
                if !matches!(args, [source, destination] if !source.is_empty() && !destination.is_empty())
                {
                    return Err(ApiError(
                        StatusCode::BAD_REQUEST,
                        "A teleport needs its source and destination.",
                    ));
                }
                if !leg.is_empty() {
                    result.legs.push(std::mem::take(&mut leg));
                }
                result.teleports += 1;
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
    Ok(result)
}

pub(crate) fn training_script(script: &str) -> Result<String> {
    let unsupported = || ApiError(
        StatusCode::BAD_REQUEST, "Training scripts accept walk, wait and teleport only.",
    );
    if !parse(script)?.is_native_route(true) {
        return Err(unsupported());
    }
    let mut native = String::new();
    for line in script.lines() {
        let line = line.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with("//") || line.starts_with('#') {
            continue;
        }
        if !line.is_ascii() || line.bytes().any(|byte| byte.is_ascii_control()) {
            return Err(unsupported());
        }
        let mut fields = line.split(',').map(str::trim);
        let command = fields.next().expect("split yields a command").to_ascii_lowercase();
        let args: Vec<_> = fields.collect();
        if command == "teleport" && args.iter().any(|gate| {
            gate.len() > 80 || !gate.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        }) {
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
    Ok(native)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DraftPoint { x: f64, y: f64, z: f64 }

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Training { radius: Option<u16> }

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
            let end = input.points.last().expect("validated waypoint count");
            preview.training = Some(TrainingPreview { x:end.x, y:end.y,
                radius:training.radius.map(f64::from).or(radius.filter(|r| (0.0..=1000.0).contains(r))),
            });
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
