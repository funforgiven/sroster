use super::{Layers, coordinates::{MapArea, area_filter}, decode_layers, terrain::StandingFloor};
use crate::{
    auth,
    db::{App, Result},
    live_measurements::Point,
    roster::{GAME_DISCONNECTED_AT, ONLINE_SECONDS, VISIBLE},
};
use axum::{
    Json,
    extract::{Path, State},
    http::HeaderMap,
};
use rusqlite::{Connection, params};
use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

pub mod sampling;

const MAX_REPORTERS: usize = 16;

struct Scope {
    server: String,
    area: Option<MapArea>,
    members: String,
    live_contexts: String,
    floor: Option<StandingFloor>,
}

impl Scope {
    fn floor_parameters(&self) -> (bool, Option<f64>, Option<f64>, String) {
        let bounds = self.floor.as_ref().and_then(|floor| floor.bounds);
        let overlaps = self.floor.as_ref().map(|floor| floor.overlaps.as_slice()).unwrap_or_default();
        (self.floor.is_some(), bounds.map(|[low, _]| low), bounds.map(|[_, high]| high), json!(overlaps).to_string())
    }

    fn accepts_observer(&self, observer: Point) -> bool {
        self.floor.as_ref().is_none_or(|floor| {
            self.area.as_ref().is_some_and(|area| area.region == observer.region) && floor.contains(observer.z)
        })
    }
}

fn scope(db: &Connection, app: &App, viewer: i64, focus: i64, group: Option<&str>) -> Result<Scope> {
    let (server, region, x, y, z): (String, Option<u16>, Option<f64>, Option<f64>, Option<f64>) = db.query_row(
        &format!("SELECT c.server,c.latest->>'region',c.latest->>'x',c.latest->>'y',c.latest->>'z'
            FROM sroster_character c WHERE c.id=?2 AND {VISIBLE}"),
        params![viewer, focus], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
    )?;
    let members = match group {
        Some(group) => db.query_row(
            "SELECT g.value->'members' FROM roster_organization o
             JOIN json_each(o.organization,'$.groups') g WHERE o.player=?1 AND g.value->>'id'=?2",
            params![viewer, group], |row| row.get(0),
        )?,
        None => json!([focus]).to_string(),
    };
    let contexts = app.live_measurements.map_contexts(db, viewer, &server)?;
    let (area, height) = contexts.get(&focus).and_then(|context| context.point).map_or_else(
        || (region.map(|region| MapArea::new(region, x, y)), z),
        |point| (Some(point.area()), Some(point.z)),
    );
    let floor = if group.is_some() {
        area.as_ref().filter(|area| area.region >= 0x8000).zip(app.terrain.as_deref())
            .and_then(|(area, terrain)| terrain.standing_floor(&server, area.region, height))
    } else { None };
    Ok(Scope { server, area, members, live_contexts: json!(contexts).to_string(), floor })
}

fn reporter_area_filter() -> String {
    area_filter("coalesce(l.value->>'$.point.region',c.latest->>'region')",
        "coalesce(l.value->>'$.point.x',c.latest->>'x')", "coalesce(l.value->>'$.point.y',c.latest->>'y')")
}

fn reporter_floor_filter() -> String {
    floor_filter("coalesce(l.value->>'$.point.region',c.latest->>'region')", "coalesce(l.value->>'$.point.z',c.latest->>'z')")
}

// Calibrated caves use a half-open band minus any overlap with another floor.
fn floor_filter(region: &str, height: &str) -> String {
    format!("(NOT ?8 OR ({region}=?3 AND {height}>=?9 AND {height}<?10 AND NOT EXISTS (
        SELECT 1 FROM json_each(?11) AS band WHERE {height}>=(band.value->>0) AND {height}<(band.value->>1))))")
}

#[derive(Serialize)]
struct Reporter {
    id: i64,
    name: String,
    at: i64,
    layers: Layers,
    #[serde(skip_serializing_if = "Option::is_none")]
    position_motion: Option<String>,
}

pub async fn group(
    State(app): State<App>,
    Path((focus, group)): Path<(i64, Uuid)>,
    headers: HeaderMap,
) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    let state = app.clone();
    app.db(move |db| {
        let tx = db.transaction()?;
        group_snapshot(&tx, &state, viewer, focus, group).map(Json)
    }).await
}

pub(crate) fn group_snapshot(tx: &Connection, app: &App, viewer: i64, focus: i64, group: Uuid) -> Result<Value> {
        let scope = scope(tx, app, viewer, focus, Some(&group.to_string()))?;
        let (calibrated, low, high, overlaps) = scope.floor_parameters();
        let mut reporters = Vec::new();
        let mut truncated = false;
        if let Some(area) = &scope.area {
            let position = reporter_area_filter();
            let current_floor = reporter_floor_filter();
            let report_floor = floor_filter("c.latest->>'region'", "c.latest->>'z'");
            let sample_floor = floor_filter("r.observer_region", "r.observer_z");
            let report_epoch = "c.latest->>'location_epoch'";
            let current_epoch = format!("coalesce(l.value->>'teleport',{report_epoch})");
            let sample_epoch = format!("coalesce(r.location_epoch,{report_epoch})");
            let mut query = tx.prepare(&format!(
                "SELECT c.id,c.name,coalesce(r.at,f.at),coalesce(r.layers,f.layers),
                    CASE WHEN r.location_epoch IS NOT NULL THEN coalesce(l.value->>'motion',c.latest->>'position_motion')
                         ELSE c.latest->>'position_motion' END
                 FROM sroster_character c
                 LEFT JOIN json_each(?7) l ON CAST(l.key AS INTEGER)=c.id
                 LEFT JOIN map_frames f ON f.character=c.id AND f.at=c.reported_at AND {report_floor}
                   AND ({report_epoch} IS NULL OR {report_epoch}={current_epoch})
                 LEFT JOIN map_radar_frames r ON r.character=c.id AND r.report_at=c.reported_at
                   AND r.installation=c.installation_id AND r.account IS c.account_id
                   AND r.at>=unixepoch()-20 AND c.latest->>'radar_sampling'=1 AND {sample_floor}
                   AND ({sample_epoch} IS NULL OR {current_epoch} IS NULL OR {sample_epoch}={current_epoch})
                 JOIN sroster_installation i ON i.id=c.installation_id AND i.revoked_at IS NULL
                 WHERE {VISIBLE} AND c.server=?2 AND {position} AND {current_floor}
                   AND c.id IN (SELECT value FROM json_each(?5) WHERE type='integer')
                   AND unixepoch(c.received_at)>=unixepoch()-{ONLINE_SECONDS}
                   AND {GAME_DISCONNECTED_AT} IS NULL
                   AND (r.character IS NOT NULL OR f.character IS NOT NULL)
                 ORDER BY coalesce(r.at,f.at) DESC,c.id LIMIT ?6",
            ))?;
            let mut rows = query.query(params![viewer,scope.server,area.region,json!(area.regions()).to_string(),scope.members,
                (MAX_REPORTERS+1) as i64,scope.live_contexts,calibrated,low,high,overlaps])?;
            while let Some(row) = rows.next()? {
                if reporters.len() == MAX_REPORTERS {
                    truncated = true;
                    break;
                }
                let raw: String = row.get(3)?;
                let mut layers = decode_layers(&raw)?;
                layers.retain_in_area(area, scope.floor.as_ref());
                reporters.push(Reporter { id: row.get(0)?, name: row.get(1)?, at: row.get(2)?,
                    layers, position_motion: row.get(4)? });
            }
        }
        let height_range = scope.floor.and_then(|floor| floor.reusable_heights);
        Ok(json!({"server":scope.server,"region":scope.area.map(|area|area.region),"reporters":reporters,
            "truncated":truncated,"floor_calibrated":calibrated,"height_range":height_range}))
}

#[cfg(test)]
mod tests;
