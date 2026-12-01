use super::super::{Layers, validate_layers};
use crate::{
    auth,
    db::{ApiError, App, Result},
    live_measurements::Measurements,
    roster::{ONLINE_SECONDS, VISIBLE},
    telemetry::{ReportTarget, installation_hash},
};
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

const INTERVAL: i64 = 10;
const LEASE: i64 = 15;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    group: Option<Uuid>,
}

fn targets(db: &Connection, live: &Measurements, actor: i64, focus: i64, group: Option<&str>) -> Result<Vec<i64>> {
    let super::Scope { server, area, members, live_positions } = super::scope(db, live, actor, focus, group)?;
    let Some(area) = area else { return Ok(Vec::new()); };
    let position = super::reporter_area_filter();
    let mut query = db.prepare(&format!(
        "SELECT c.id FROM sroster_character c
         JOIN sroster_installation i ON i.id=c.installation_id AND i.revoked_at IS NULL
         LEFT JOIN json_each(?7) l ON CAST(l.key AS INTEGER)=c.id
         WHERE {VISIBLE} AND c.server=?2 AND {position} AND c.latest->>'radar_sampling'=1
           AND unixepoch(c.received_at)>=unixepoch()-{ONLINE_SECONDS}
           AND c.id IN (SELECT value FROM json_each(?5) WHERE type='integer')
         ORDER BY c.reported_at DESC,c.id LIMIT ?6",
    ))?;
    let rows = query.query_map(params![actor,server,area.region,json!(area.regions()).to_string(),members,super::MAX_REPORTERS as i64,live_positions], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub async fn request(
    State(app): State<App>, Path(focus): Path<i64>, headers: HeaderMap,
    Json(selection): Json<Selection>,
) -> Result<Json<Value>> {
    let actor = auth::csrf_user(&app, &headers).await?.id;
    let group = selection.group.map(|id| id.to_string());
    let live = app.live_measurements.clone();
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let eligible = targets(&tx, &live, actor, focus, group.as_deref())?;
        let now = chrono::Utc::now().timestamp();
        for character in &eligible {
            tx.execute(
                "INSERT INTO map_radar_demands(character,actor,focus,group_id,requested,expires)
                 VALUES(?1,?2,?3,?4,?5,?6)
                 ON CONFLICT(character) DO UPDATE SET actor=excluded.actor,focus=excluded.focus,
                   group_id=excluded.group_id,requested=excluded.requested,expires=excluded.expires",
                params![character, actor, focus, group, now, now + LEASE],
            )?;
        }
        tx.commit()?;
        Ok(Json(json!({"requested":eligible.len()})))
    }).await
}

fn authorized(db: &Connection, live: &Measurements, character: i64, actor: i64, focus: i64, group: Option<&str>) -> Result<bool> {
    match targets(db, live, actor, focus, group) {
        Ok(eligible) => Ok(eligible.contains(&character)),
        Err(ApiError(StatusCode::NOT_FOUND, _)) => Ok(false),
        Err(err) => Err(err),
    }
}

pub async fn next(
    State(app): State<App>, headers: HeaderMap, Json(target): Json<ReportTarget>,
) -> Result<Json<Value>> {
    let hash = installation_hash(&headers)?;
    let live = app.live_measurements.clone();
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (character, installation, account) = target.resolve(&tx, &hash)?;
        let now = chrono::Utc::now().timestamp();
        let demand: Option<(i64, i64, Option<String>)> = tx.query_row(
            "SELECT actor,focus,group_id FROM map_radar_demands WHERE character=?1 AND expires>?2
               AND (claimed_at IS NULL OR (claimed_at<requested AND claimed_at<=?2-?3))",
            params![character, now, INTERVAL], |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?)),
        ).optional()?;
        if let Some((actor, focus, group)) = demand
            && authorized(&tx, &live, character, actor, focus, group.as_deref())?
        {
            tx.execute("UPDATE map_radar_demands SET claimed_at=?2,claimed_report_at=?3,
                claimed_installation=?4,claimed_account=?5 WHERE character=?1",
                params![character,now,target.at,installation,account])?;
            tx.commit()?;
            return Ok(Json(json!({"claim":now})));
        }
        Ok(Json(json!({"claim":null})))
    }).await
}

#[derive(Deserialize)]
pub struct Sample {
    #[serde(flatten)]
    target: ReportTarget,
    claim: i64,
    layers: Layers,
}

pub async fn result(
    State(app): State<App>, headers: HeaderMap, Json(sample): Json<Sample>,
) -> Result<StatusCode> {
    let hash = installation_hash(&headers)?;
    validate_layers(&sample.layers)?;
    let live = app.live_measurements.clone();
    let (character, updated) = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (character, installation, account) = sample.target.resolve(&tx, &hash)?;
        let now = chrono::Utc::now().timestamp();
        let demand: Option<(i64, i64, Option<String>)> = tx.query_row(
            "SELECT actor,focus,group_id FROM map_radar_demands WHERE character=?1 AND expires>?2
               AND claimed_at=?3 AND claimed_at>?2-?4 AND claimed_report_at=?5
               AND claimed_installation=?6 AND claimed_account IS ?7",
            params![character,now,sample.claim,INTERVAL,sample.target.at,installation,account],
            |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?)),
        ).optional()?;
        if let Some((actor, focus, group)) = demand
            && authorized(&tx, &live, character, actor, focus, group.as_deref())?
        {
            let updated = tx.execute(
                "INSERT INTO map_radar_frames(character,installation,account,report_at,claim,at,layers)
                 VALUES(?1,?2,?3,?4,?5,?6,?7)
                 ON CONFLICT(character) DO UPDATE SET installation=excluded.installation,account=excluded.account,
                   report_at=excluded.report_at,claim=excluded.claim,
                   at=excluded.at,layers=excluded.layers WHERE excluded.claim>map_radar_frames.claim",
                params![character,installation,account,sample.target.at,sample.claim,now,json!(sample.layers).to_string()],
            )?;
            tx.commit()?;
            return Ok((character, updated));
        }
        Err(ApiError(StatusCode::CONFLICT, "Radar sample no longer requested."))
    }).await?;
    if updated != 0 {
        let _ = app.view_changes.send(crate::live::Change::Radar(character));
    }
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests;
