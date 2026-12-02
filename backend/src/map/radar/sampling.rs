use super::super::{Layers, validate_layers};
use crate::{
    auth,
    db::{ApiError, App, Result},
    live_measurements::Point,
    roster::{GAME_DISCONNECTED_AT, ONLINE_SECONDS, VISIBLE},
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

pub(crate) fn clear(db: &Connection, character: i64) -> Result<()> {
    db.execute("DELETE FROM map_radar_demands WHERE character=?1", [character])?;
    db.execute("DELETE FROM map_radar_frames WHERE character=?1", [character])?;
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    group: Option<Uuid>,
}

fn targets(db: &Connection, scope: &super::Scope, actor: i64) -> Result<Vec<i64>> {
    let Some(area) = &scope.area else { return Ok(Vec::new()); };
    let position = super::reporter_area_filter();
    let floor = super::reporter_floor_filter();
    let (calibrated, low, high, overlaps) = scope.floor_parameters();
    let mut query = db.prepare(&format!(
        "SELECT c.id FROM sroster_character c
         JOIN sroster_installation i ON i.id=c.installation_id AND i.revoked_at IS NULL
         LEFT JOIN json_each(?7) l ON CAST(l.key AS INTEGER)=c.id
         WHERE {VISIBLE} AND c.server=?2 AND {position} AND {floor} AND c.latest->>'radar_sampling'=1
           AND unixepoch(c.received_at)>=unixepoch()-{ONLINE_SECONDS}
           AND {GAME_DISCONNECTED_AT} IS NULL
           AND c.id IN (SELECT value FROM json_each(?5) WHERE type='integer')
         ORDER BY c.reported_at DESC,c.id LIMIT ?6",
    ))?;
    let rows = query.query_map(params![actor,scope.server,area.region,json!(area.regions()).to_string(),scope.members,
        super::MAX_REPORTERS as i64,scope.live_contexts,calibrated,low,high,overlaps], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub async fn request(
    State(app): State<App>, Path(focus): Path<i64>, headers: HeaderMap,
    Json(selection): Json<Selection>,
) -> Result<Json<Value>> {
    let actor = auth::csrf_user(&app, &headers).await?.id;
    let group = selection.group.map(|id| id.to_string());
    let state = app.clone();
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let scope = super::scope(&tx, &state, actor, focus, group.as_deref())?;
        let eligible = targets(&tx, &scope, actor)?;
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

fn authorized(db: &Connection, app: &App, character: i64, actor: i64, focus: i64, group: Option<&str>, observer: Option<Point>) -> Result<bool> {
    match super::scope(db, app, actor, focus, group) {
        Ok(scope) => Ok(observer.is_none_or(|position| scope.accepts_observer(position))
            && targets(db, &scope, actor)?.contains(&character)),
        Err(ApiError(StatusCode::NOT_FOUND, _)) => Ok(false),
        Err(err) => Err(err),
    }
}

pub async fn next(
    State(app): State<App>, headers: HeaderMap, Json(target): Json<ReportTarget>,
) -> Result<Json<Value>> {
    let hash = installation_hash(&headers)?;
    let state = app.clone();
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
            && authorized(&tx, &state, character, actor, focus, group.as_deref(), None)?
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
    observer: Option<Point>,
    location_epoch: Option<u32>,
}

pub async fn result(
    State(app): State<App>, headers: HeaderMap, Json(sample): Json<Sample>,
) -> Result<StatusCode> {
    let hash = installation_hash(&headers)?;
    validate_layers(&sample.layers)?;
    if sample.observer.is_some_and(|point| !point.valid()) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid radar observer position."));
    }
    let state = app.clone();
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
            && authorized(&tx, &state, character, actor, focus, group.as_deref(), sample.observer)?
        {
            let updated = tx.execute(
                "INSERT INTO map_radar_frames(character,installation,account,report_at,claim,at,layers,observer_region,observer_z,location_epoch)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)
                 ON CONFLICT(character) DO UPDATE SET installation=excluded.installation,account=excluded.account,
                   report_at=excluded.report_at,claim=excluded.claim,
                   at=excluded.at,layers=excluded.layers,observer_region=excluded.observer_region,
                   observer_z=excluded.observer_z,location_epoch=excluded.location_epoch
                 WHERE excluded.claim>map_radar_frames.claim",
                params![character,installation,account,sample.target.at,sample.claim,now,json!(sample.layers).to_string(),
                    sample.observer.map(|point| point.region),sample.observer.map(|point| point.z),sample.location_epoch],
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
