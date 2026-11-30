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
}

#[derive(Default, Serialize)]
pub struct Preview {
    legs: Vec<Vec<Point>>,
    distance: f64,
    estimated_seconds: f64,
    wait_ms: u64,
    teleports: usize,
    skipped_lines: Vec<usize>,
}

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
    let (x, y, z) = match args {
        [x, y, z] => (coordinate(x)?, coordinate(y)?, coordinate(z)?),
        [rx, ry, x, y, z] => {
            let rx = f64::from(rx.parse::<u8>().ok()?);
            let ry = f64::from(ry.parse::<u8>().ok()?);
            (
                (rx - 135.) * 192. + coordinate(x)? / 10.,
                (ry - 92.) * 192. + coordinate(y)? / 10.,
                coordinate(z)?,
            )
        }
        _ => return None,
    };
    Some(Point { line, x, y, z })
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
                    if let Some(prev) = leg.last() {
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
