use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::coordinates::{MapArea, area_filter};
use crate::{auth, db::{ApiError, App, Result}, items::DROP_EVENT_KIND, roster::VISIBLE};

const WINDOW_HOURS: &[u8] = &[1, 6, 12, 24];
const MAX_MARKERS: usize = 256;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Position {
    region: u16,
    x: f64,
    y: f64,
}

impl Position {
    pub(crate) fn valid(&self, kind: &str) -> bool {
        matches!(kind, "death" | "drop" | "rare_drop")
            && (-1_000_000.0..=1_000_000.0).contains(&self.x)
            && (-1_000_000.0..=1_000_000.0).contains(&self.y)
    }

    pub(crate) fn save(self, db: &Connection, event: i64, installation: i64, zone: Option<&str>, z: Option<f64>) -> Result<()> {
        db.execute("INSERT INTO map_event_positions(event,installation,region,x,y,zone,z) VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![event,installation,self.region,self.x,self.y,zone,z])?;
        Ok(())
    }
}

pub(crate) fn prune(db: &Connection, now: i64) -> Result<()> {
    db.execute("DELETE FROM map_event_positions AS p WHERE EXISTS (
        SELECT 1 FROM character_events e WHERE e.id=p.event AND e.at<?1)", [now - 86_400])?;
    Ok(())
}

#[derive(Clone, Copy, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Filter {
    hours: u8,
    deaths: bool,
    rares: bool,
    equipment: bool,
}

impl Default for Filter {
    fn default() -> Self {
        Self { hours: 1, deaths: true, rares: true, equipment: true }
    }
}

impl Filter {
    pub(crate) fn valid(self) -> bool {
        WINDOW_HOURS.contains(&self.hours)
    }
}

fn invalid() -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, "Choose a window of 1, 6, 12 or 24 hours and valid event settings.")
}

pub async fn list(
    State(app): State<App>,
    Path(id): Path<i64>,
    headers: HeaderMap,
    Query(filter): Query<Filter>,
) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    if !filter.valid() { return Err(invalid()); }
    let state = app.clone();
    app.db(move |db| {
        let tx = db.transaction()?;
        snapshot(&tx, &state, viewer, id, filter).map(Json)
    }).await
}

pub(crate) fn snapshot(db: &Connection, app: &App, viewer: i64, id: i64, filter: Filter) -> Result<Value> {
    let now = chrono::Utc::now().timestamp();
    let (server, region, x, y, z): (String, Option<u16>, Option<f64>, Option<f64>, Option<f64>) = db.query_row(&format!(
        "SELECT c.server,c.latest->>'region',c.latest->>'x',c.latest->>'y',c.latest->>'z'
         FROM sroster_character c WHERE c.id=?2 AND {VISIBLE}"),
        params![viewer,id], |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?,row.get(4)?)))?;
    let (area, height) = app.live_measurements.current_position(db, id)?
        .map_or_else(|| (region.map(|region| MapArea::new(region, x, y)), z),
            |point| (Some(point.area()), Some(point.z)));
    let region = area.as_ref().map(|area| area.region);
    let regions = area.as_ref().map(MapArea::regions).unwrap_or_default();
    let floor = region.filter(|region| *region >= 0x8000).zip(app.terrain.as_deref())
        .and_then(|(region, terrain)| terrain.standing_floor(&server, region, height));
    let floor_calibrated = floor.is_some();
    let bounds = floor.as_ref().and_then(|floor| floor.bounds);
    let overlaps = floor.as_ref().map(|floor| floor.overlaps.as_slice()).unwrap_or_default();
    let position = area_filter("p.region", "p.x", "p.y");
    let mut statement = db.prepare(&format!(
        "SELECT e.id,c.id,c.name,{DROP_EVENT_KIND},e.label,e.at,p.x,p.y,p.region,p.zone,p.z
         FROM character_events e JOIN sroster_character c ON c.id=e.character AND c.account_id IS e.account
         JOIN map_event_positions p ON p.event=e.id AND p.installation=c.installation_id
         LEFT JOIN drop_items d ON d.event=e.id
         WHERE {VISIBLE} AND c.server=?2 AND {position} AND e.at BETWEEN ?5 AND ?6
           AND (CASE {DROP_EVENT_KIND} WHEN 'death' THEN ?7 WHEN 'rare_drop' THEN ?8 WHEN 'drop' THEN ?9 ELSE 0 END)
           AND (NOT ?11 OR (p.z >= ?12 AND p.z < ?13 AND NOT EXISTS (
             SELECT 1 FROM json_each(?14) AS band
             WHERE p.z >= (band.value->>0) AND p.z < (band.value->>1))))
         ORDER BY e.at DESC,e.id DESC LIMIT ?10"))?;
    let mut markers = statement.query_map(params![viewer,server,region,json!(regions).to_string(),now-i64::from(filter.hours)*3600,now,
        filter.deaths,filter.rares,filter.equipment,(MAX_MARKERS+1) as i64,floor_calibrated,
        bounds.map(|[low, _]| low),bounds.map(|[_, high]| high),json!(overlaps).to_string()], |row| Ok(json!({
            "id":row.get::<_,i64>(0)?, "character_id":row.get::<_,i64>(1)?, "character":row.get::<_,String>(2)?,
            "kind":row.get::<_,String>(3)?, "label":row.get::<_,Option<String>>(4)?, "at":row.get::<_,i64>(5)?,
            "x":row.get::<_,f64>(6)?, "y":row.get::<_,f64>(7)?,
            "region":row.get::<_,u16>(8)?, "zone":row.get::<_,Option<String>>(9)?, "z":row.get::<_,Option<f64>>(10)?,
        })))?.collect::<rusqlite::Result<Vec<_>>>()?;
    let truncated = markers.len() > MAX_MARKERS;
    markers.truncate(MAX_MARKERS);
    let height_range = floor.and_then(|floor| floor.reusable_heights);
    Ok(json!({"server":server,"region":region,"now":now,"markers":markers,"truncated":truncated,
        "floor_calibrated":floor_calibrated,"height_range":height_range}))
}

#[derive(Default, Serialize)]
pub(super) struct Preferences {
    visible: bool,
    #[serde(flatten)]
    filter: Filter,
}

pub(super) fn preferences(db: &Connection, player: i64) -> Result<Preferences> {
    Ok(db.query_row("SELECT visible,hours,deaths,rares,equipment FROM map_event_preferences WHERE player=?1",
        [player], |row| Ok(Preferences { visible: row.get(0)?, filter: Filter {
            hours:row.get(1)?, deaths:row.get(2)?, rares:row.get(3)?, equipment:row.get(4)?,
        }})).optional()?.unwrap_or_default())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    visible: Option<bool>,
    hours: Option<u8>,
    deaths: Option<bool>,
    rares: Option<bool>,
    equipment: Option<bool>,
}

pub async fn set_preferences(
    State(app): State<App>, headers: HeaderMap, Json(change): Json<Change>,
) -> Result<Json<Value>> {
    let user = auth::writer(&app, &headers).await?.id;
    if change.hours.is_some_and(|hours| !WINDOW_HOURS.contains(&hours))
        || (change.visible.is_none() && change.hours.is_none() && change.deaths.is_none()
            && change.rares.is_none() && change.equipment.is_none())
    {
        return Err(invalid());
    }
    let view = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute("INSERT INTO map_event_preferences(player,visible,hours,deaths,rares,equipment)
            VALUES(?1,coalesce(?2,0),coalesce(?3,1),coalesce(?4,1),coalesce(?5,1),coalesce(?6,1))
            ON CONFLICT(player) DO UPDATE SET visible=coalesce(?2,visible),hours=coalesce(?3,hours),
                deaths=coalesce(?4,deaths),rares=coalesce(?5,rares),equipment=coalesce(?6,equipment)",
            params![user,change.visible,change.hours,change.deaths,change.rares,change.equipment])?;
        let response = super::preferences::snapshot(&tx, user)?;
        tx.commit()?;
        Ok(response)
    }).await?;
    let _ = app.view_changes.send(crate::live::Change::MapPreferences(user));
    Ok(Json(view))
}

#[cfg(test)]
mod tests;
