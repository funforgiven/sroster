use super::{Layers, coordinates::{MapArea, area_filter}, decode_layers};
use crate::{
    auth,
    db::{App, Result},
    live_measurements::Measurements,
    roster::{ONLINE_SECONDS, VISIBLE},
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
    live_positions: String,
}

fn scope(db: &Connection, live: &Measurements, viewer: i64, focus: i64, group: Option<&str>) -> Result<Scope> {
    let (server, region, x, y): (String, Option<u16>, Option<f64>, Option<f64>) = db.query_row(
        &format!("SELECT c.server,c.latest->>'region',c.latest->>'x',c.latest->>'y'
            FROM sroster_character c WHERE c.id=?2 AND {VISIBLE}"),
        params![viewer, focus], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    )?;
    let members = match group {
        Some(group) => db.query_row(
            "SELECT g.value->'members' FROM roster_organization o
             JOIN json_each(o.organization,'$.groups') g WHERE o.player=?1 AND g.value->>'id'=?2",
            params![viewer, group], |row| row.get(0),
        )?,
        None => json!([focus]).to_string(),
    };
    let positions = live.current_positions(db, viewer, &server)?;
    let area = positions.get(&focus).map(|point| MapArea::new(point.region, Some(point.x), Some(point.y)))
        .or_else(|| region.map(|region| MapArea::new(region, x, y)));
    Ok(Scope { server, area, members, live_positions: json!(positions).to_string() })
}

fn reporter_area_filter() -> String {
    area_filter("coalesce(l.value->>'region',c.latest->>'region')",
        "coalesce(l.value->>'x',c.latest->>'x')", "coalesce(l.value->>'y',c.latest->>'y')")
}

#[derive(Serialize)]
struct Reporter {
    id: i64,
    name: String,
    at: i64,
    layers: Layers,
}

fn in_area(mut layers: Layers, area: &MapArea) -> Layers {
    for layer in [&mut layers.npcs, &mut layers.party, &mut layers.players].into_iter().flatten() {
        layer.retain(|marker| area.contains(marker.region, marker.x, marker.y));
    }
    if let Some(layer) = &mut layers.monsters {
        layer.retain(|marker| area.contains(marker.position.region, marker.position.x, marker.position.y));
    }
    if let Some(layer) = &mut layers.drops {
        layer.retain(|marker| area.contains(marker.position.region, marker.position.x, marker.position.y));
    }
    layers
}

pub async fn group(
    State(app): State<App>,
    Path((focus, group)): Path<(i64, Uuid)>,
    headers: HeaderMap,
) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    let live = app.live_measurements.clone();
    app.db(move |db| {
        let tx = db.transaction()?;
        group_snapshot(&tx, &live, viewer, focus, group).map(Json)
    }).await
}

pub(crate) fn group_snapshot(tx: &Connection, live: &Measurements, viewer: i64, focus: i64, group: Uuid) -> Result<Value> {
        let Scope { server, area, members, live_positions } = scope(tx, live, viewer, focus, Some(&group.to_string()))?;
        let mut reporters = Vec::new();
        let mut truncated = false;
        if let Some(area) = &area {
            let position = reporter_area_filter();
            let mut query = tx.prepare(&format!(
                "SELECT c.id,c.name,coalesce(r.at,f.at),coalesce(r.layers,f.layers) FROM sroster_character c
                 LEFT JOIN map_frames f ON f.character=c.id AND f.at=c.reported_at
                 LEFT JOIN map_radar_frames r ON r.character=c.id AND r.report_at=c.reported_at
                   AND r.installation=c.installation_id AND r.account IS c.account_id
                   AND r.at>=unixepoch()-20 AND c.latest->>'radar_sampling'=1
                 JOIN sroster_installation i ON i.id=c.installation_id AND i.revoked_at IS NULL
                 LEFT JOIN json_each(?7) l ON CAST(l.key AS INTEGER)=c.id
                 WHERE {VISIBLE} AND c.server=?2 AND {position}
                   AND c.id IN (SELECT value FROM json_each(?5) WHERE type='integer')
                   AND unixepoch(c.received_at)>=unixepoch()-{ONLINE_SECONDS}
                   AND (r.character IS NOT NULL OR f.character IS NOT NULL)
                 ORDER BY coalesce(r.at,f.at) DESC,c.id LIMIT ?6",
            ))?;
            let mut rows = query.query(params![viewer,server,area.region,json!(area.regions()).to_string(),members,(MAX_REPORTERS+1) as i64,live_positions])?;
            while let Some(row) = rows.next()? {
                if reporters.len() == MAX_REPORTERS {
                    truncated = true;
                    break;
                }
                let raw: String = row.get(3)?;
                reporters.push(Reporter { id: row.get(0)?, name: row.get(1)?, at: row.get(2)?,
                    layers: in_area(decode_layers(&raw)?, area) });
            }
        }
        Ok(json!({"server":server,"region":area.map(|area|area.region),"reporters":reporters,"truncated":truncated}))
}

#[cfg(test)]
mod tests;
