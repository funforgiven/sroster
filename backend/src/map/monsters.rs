use axum::{Json, extract::{Path, Query, State}, http::{HeaderMap, StatusCode}};
use rusqlite::{Connection, params};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{auth, db::{ApiError, App, Result}, roster::VISIBLE};

use super::MonsterMarker;

const RETENTION: i64 = 30 * 86_400;
const CELL_SIZE: f64 = 64.0;
const MAX_CELLS: i64 = 2_048;
const PAGE_SIZE: u32 = 128;

pub(super) fn observe(db: &Connection, character: i64, installation: i64, account: Option<i64>, at: i64,
    markers: &[MonsterMarker]) -> Result<()> {
    let (region, zone): (Option<i64>, Option<String>) = db.query_row(
        "SELECT json_extract(latest,'$.region'),json_extract(latest,'$.zone') FROM sroster_character WHERE id=?1",
        [character], |r| Ok((r.get(0)?,r.get(1)?)),
    )?;
    let mut save = db.prepare_cached("INSERT INTO monster_area_sightings
        (character,installation,account,model,name,level,region,cell_x,cell_y,x,y,z,zone,seen_at)
        VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)
        ON CONFLICT(character,model,region,cell_x,cell_y) DO UPDATE SET
            installation=excluded.installation,account=excluded.account,name=excluded.name,level=excluded.level,
            x=excluded.x,y=excluded.y,z=excluded.z,zone=excluded.zone,seen_at=excluded.seen_at
        WHERE excluded.seen_at>monster_area_sightings.seen_at")?;
    let mut updated = 0;
    for marker in markers {
        let Some((model,level)) = marker.model.zip(marker.level) else { continue; };
        let point = &marker.position;
        if point.region == 0 { continue; }
        let cell_x = (point.x / CELL_SIZE).floor() as i64;
        let cell_y = (point.y / CELL_SIZE).floor() as i64;
        let zone = zone.as_deref().filter(|_| region == Some(i64::from(point.region)));
        updated += save.execute(params![character,installation,account,model,point.name,level,point.region,
            cell_x,cell_y,point.x,point.y,marker.z,zone,at])?;
    }
    if updated != 0 {
        db.execute("DELETE FROM monster_area_sightings WHERE rowid IN (SELECT rowid FROM monster_area_sightings
            WHERE character=?1 ORDER BY seen_at DESC,rowid DESC LIMIT -1 OFFSET ?2)", params![character, MAX_CELLS])?;
    }
    Ok(())
}

pub(crate) fn prune(db: &Connection, now: i64) -> Result<()> {
    db.execute("DELETE FROM monster_area_sightings WHERE seen_at<?1", [now - RETENTION])?;
    Ok(())
}

#[derive(Deserialize)]
pub struct Filter { level: u8, model: Option<u32>, offset: Option<u32> }

pub async fn get(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap, Query(filter): Query<Filter>) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    let offset = filter.offset.unwrap_or_default();
    if filter.level == 0 || filter.model == Some(0) || (offset != 0 && filter.model.is_none())
        || offset > 100_000
    {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid monster level or model."));
    }
    app.db(move |db| {
        let tx = db.transaction()?;
        let (owner, server): (i64, String) = tx.query_row(
            &format!("SELECT c.owner_id,c.server FROM sroster_character c WHERE c.id=?2 AND {VISIBLE}"),
            params![viewer,id], |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let scoped = format!("WITH scoped AS (
            SELECT c.id,c.installation_id,c.account_id,c.reported_at FROM sroster_character c
            JOIN sroster_installation i ON i.id=c.installation_id AND i.revoked_at IS NULL
            WHERE c.owner_id=?2 AND c.server=?3 AND {VISIBLE}
        ), sightings AS (
            SELECT s.* FROM monster_area_sightings s JOIN scoped c ON c.id=s.character
                AND c.installation_id=s.installation AND c.account_id IS s.account WHERE s.seen_at>=?4
        )");
        let cutoff = chrono::Utc::now().timestamp() - RETENTION;
        let available: bool = tx.query_row(&format!("{scoped} SELECT
            EXISTS(SELECT 1 FROM sightings) OR EXISTS(SELECT 1 FROM scoped c
                JOIN map_frames f ON f.character=c.id AND f.at=c.reported_at AND f.at>=?4
                WHERE json_extract(f.layers,'$.monster_models')=1 AND json_type(f.layers,'$.monsters')='array')"),
            params![viewer,owner,server,cutoff], |r| r.get(0),
        )?;
        let ranked = format!("{scoped}, candidates AS (
            SELECT *,row_number() OVER (PARTITION BY model,region,cell_x,cell_y ORDER BY seen_at DESC,character) AS representative
            FROM sightings WHERE level=?5
        )");
        let mut catalog = tx.prepare(&format!("{ranked}, species AS (
            SELECT model,name,count(*) OVER(PARTITION BY model) AS area_count,
                row_number() OVER(PARTITION BY model ORDER BY seen_at DESC,region,cell_x,cell_y) AS latest
            FROM candidates WHERE representative=1
        ) SELECT model,name,area_count FROM species WHERE latest=1 ORDER BY name COLLATE NOCASE,model LIMIT 256"))?;
        let monsters = catalog.query_map(params![viewer,owner,server,cutoff,filter.level], |r| Ok(json!({
            "model":r.get::<_,u32>(0)?,"name":r.get::<_,String>(1)?,"area_count":r.get::<_,i64>(2)?,
        })))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let mut areas = if let Some(model) = filter.model {
            let mut query = tx.prepare(&format!("{ranked} SELECT region,x,y,z,zone,seen_at
                FROM candidates WHERE representative=1 AND model=?6 ORDER BY seen_at DESC,region,cell_x,cell_y LIMIT ?7 OFFSET ?8"))?;
            let rows = query.query_map(params![viewer,owner,server,cutoff,filter.level,model,PAGE_SIZE+1,offset], |r| Ok(json!({
                "region":r.get::<_,u16>(0)?,"x":r.get::<_,f64>(1)?,"y":r.get::<_,f64>(2)?,"z":r.get::<_,Option<f64>>(3)?,
                "zone":r.get::<_,Option<String>>(4)?,"seen_at":r.get::<_,i64>(5)?,
            })))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        } else { Vec::new() };
        let previous_offset = (offset > 0).then_some(offset.saturating_sub(PAGE_SIZE));
        let next_offset = (areas.len() > PAGE_SIZE as usize).then_some(offset + PAGE_SIZE);
        areas.truncate(PAGE_SIZE as usize);
        Ok(Json(json!({"status":if available { "ready" } else { "unavailable" },
            "level":filter.level,"model":filter.model,"monsters":monsters,"areas":areas,
            "previous_offset":previous_offset,"next_offset":next_offset})))
    }).await
}
