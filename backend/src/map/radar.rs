use super::{Layers, decode_layers};
use crate::{
    auth,
    db::{App, Result},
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
    region: Option<u16>,
    members: String,
}

fn scope(db: &Connection, viewer: i64, focus: i64, group: Option<&str>) -> Result<Scope> {
    let (server, region) = db.query_row(
        &format!("SELECT c.server,c.latest->>'region' FROM sroster_character c WHERE c.id=?2 AND {VISIBLE}"),
        params![viewer, focus], |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let members = match group {
        Some(group) => db.query_row(
            "SELECT g.value->'members' FROM roster_organization o
             JOIN json_each(o.organization,'$.groups') g WHERE o.player=?1 AND g.value->>'id'=?2",
            params![viewer, group], |row| row.get(0),
        )?,
        None => json!([focus]).to_string(),
    };
    Ok(Scope { server, region, members })
}

#[derive(Serialize)]
struct Reporter {
    id: i64,
    name: String,
    at: i64,
    layers: Layers,
}

fn in_region(mut layers: Layers, region: u16) -> Layers {
    for layer in [&mut layers.npcs, &mut layers.party, &mut layers.players].into_iter().flatten() {
        layer.retain(|marker| marker.region == region);
    }
    if let Some(layer) = &mut layers.monsters {
        layer.retain(|marker| marker.position.region == region);
    }
    if let Some(layer) = &mut layers.drops {
        layer.retain(|marker| marker.position.region == region);
    }
    layers
}

pub async fn group(
    State(app): State<App>,
    Path((focus, group)): Path<(i64, Uuid)>,
    headers: HeaderMap,
) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    app.db(move |db| {
        let tx = db.transaction()?;
        let Scope { server, region, members } = scope(&tx, viewer, focus, Some(&group.to_string()))?;
        let mut reporters = Vec::new();
        let mut truncated = false;
        if let Some(region) = region {
            let mut query = tx.prepare(&format!(
                "SELECT c.id,c.name,coalesce(r.at,f.at),coalesce(r.layers,f.layers) FROM sroster_character c
                 LEFT JOIN map_frames f ON f.character=c.id AND f.at=c.reported_at
                 LEFT JOIN map_radar_frames r ON r.character=c.id AND r.report_at=c.reported_at
                   AND r.installation=c.installation_id AND r.account IS c.account_id
                   AND r.at>=unixepoch()-20 AND c.latest->>'radar_sampling'=1
                 JOIN sroster_installation i ON i.id=c.installation_id AND i.revoked_at IS NULL
                 WHERE {VISIBLE} AND c.server=?2 AND json_extract(c.latest,'$.region')=?3
                   AND c.id IN (SELECT value FROM json_each(?4) WHERE type='integer')
                   AND unixepoch(c.received_at)>=unixepoch()-{ONLINE_SECONDS}
                   AND (r.character IS NOT NULL OR f.character IS NOT NULL)
                 ORDER BY coalesce(r.at,f.at) DESC,c.id LIMIT ?5",
            ))?;
            let mut rows = query.query(params![viewer,server,region,members,MAX_REPORTERS+1])?;
            while let Some(row) = rows.next()? {
                if reporters.len() == MAX_REPORTERS {
                    truncated = true;
                    break;
                }
                let raw: String = row.get(3)?;
                reporters.push(Reporter { id: row.get(0)?, name: row.get(1)?, at: row.get(2)?,
                    layers: in_region(decode_layers(&raw)?, region) });
            }
        }
        Ok(Json(json!({"server":server,"region":region,"reporters":reporters,"truncated":truncated})))
    }).await
}

#[cfg(test)]
mod tests;
