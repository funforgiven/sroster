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
use rusqlite::params;
use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

const MAX_REPORTERS: usize = 16;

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
        let (server, region): (String, Option<u16>) = tx.query_row(
            &format!("SELECT c.server,json_extract(c.latest,'$.region')
                FROM sroster_character c WHERE c.id=?2 AND {VISIBLE}"),
            params![viewer, focus], |row| Ok((row.get(0)?,row.get(1)?)),
        )?;
        let members: String = tx.query_row(
            "SELECT g.value->'members' FROM roster_organization o
             JOIN json_each(o.organization,'$.groups') g WHERE o.player=?1 AND g.value->>'id'=?2",
            params![viewer, group.to_string()], |row| row.get(0),
        )?;
        let mut reporters = Vec::new();
        let mut truncated = false;
        if let Some(region) = region {
            let mut query = tx.prepare(&format!(
                "SELECT c.id,c.name,f.at,f.layers FROM sroster_character c
                 JOIN map_frames f ON f.character=c.id AND f.at=c.reported_at
                 JOIN sroster_installation i ON i.id=c.installation_id AND i.revoked_at IS NULL
                 WHERE {VISIBLE} AND c.server=?2 AND json_extract(c.latest,'$.region')=?3
                   AND c.id IN (SELECT value FROM json_each(?4) WHERE type='integer')
                   AND unixepoch(c.received_at)>=unixepoch()-{ONLINE_SECONDS}
                 ORDER BY f.at DESC,c.id LIMIT ?5",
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
