pub(crate) mod coordinates;
pub mod events;
pub mod monsters;
pub(crate) mod spawn_catalog;
pub mod native;
pub mod preferences;
pub mod radar;
pub mod routes;
pub mod scripts;
pub mod terrain;
use crate::{
    auth,
    db::{ApiError, App, Result},
    roster::{GAME_DISCONNECTED_AT, ONLINE_SECONDS, VISIBLE},
    telemetry::{ReportTarget, installation_hash, label},
};
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Deserialize, PartialEq, Serialize)]
pub(crate) struct Marker {
    pub(crate) name: String,
    pub(crate) region: u16,
    pub(crate) x: f64,
    pub(crate) y: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    estimated: Option<bool>,
}

impl Marker {
    fn valid(&self) -> bool {
        label(&self.name, 120) && self.x.abs() <= 1_000_000.0 && self.y.abs() <= 1_000_000.0
    }

    pub(crate) fn valid_observation(&self) -> bool {
        self.estimated.is_none() && self.valid()
    }

    pub(crate) fn valid_player(&self) -> bool {
        self.valid() && (self.estimated.is_none()
            || self.region & 0x8000 == 0 && coordinates::outdoor_region(self.x, self.y) == Some(self.region))
    }
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
pub(crate) struct MonsterMarker {
    #[serde(flatten)]
    pub(crate) position: Marker,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) level: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) model: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) z: Option<f64>,
}

impl MonsterMarker {
    pub(crate) fn valid_observation(&self) -> bool {
        self.position.valid_observation() && self.level != Some(0) && self.model != Some(0)
            && self.z.is_none_or(|z| z.abs() <= 1_000_000.0)
    }
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
pub(crate) struct GroundDrop {
    #[serde(flatten)]
    pub(crate) position: Marker,
    #[serde(skip_serializing_if = "Option::is_none")]
    model: Option<std::num::NonZeroU32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    plus: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    blue: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    can_pick: Option<bool>,
}

#[derive(Deserialize, Serialize)]
pub(crate) struct Layers {
    pub(crate) monsters: Option<Vec<MonsterMarker>>,
    npcs: Option<Vec<Marker>>,
    drops: Option<Vec<GroundDrop>>,
    party: Option<Vec<Marker>>,
    players: Option<Vec<Marker>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    monster_models: Option<bool>,
}

impl Layers {
    fn retain_in_area(&mut self, area: &coordinates::MapArea, floor: Option<&terrain::StandingFloor>) {
        for layer in [&mut self.npcs, &mut self.party, &mut self.players].into_iter().flatten() {
            layer.retain(|marker| area.contains(marker.region, marker.x, marker.y));
        }
        if let Some(layer) = &mut self.monsters {
            layer.retain(|marker| area.contains(marker.position.region, marker.position.x, marker.position.y)
                && floor.is_none_or(|floor| marker.z.is_none_or(|z| floor.contains(z))));
        }
        if let Some(layer) = &mut self.drops {
            layer.retain(|drop| area.contains(drop.position.region, drop.position.x, drop.position.y));
        }
    }
}

#[derive(Deserialize)]
pub struct Frame {
    #[serde(flatten)]
    target: ReportTarget,
    layers: Layers,
}

pub(crate) fn decode_layers(raw: &str) -> Result<Layers> {
    serde_json::from_str(raw).map_err(|_| {
        ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Map observations unavailable.")
    })
}

pub async fn ingest(
    State(app): State<App>,
    headers: HeaderMap,
    Json(frame): Json<Frame>,
) -> Result<StatusCode> {
    let hash = installation_hash(&headers)?;
    validate_layers(&frame.layers)?;
    let (character, updated) = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (character, installation, account) = frame.target.resolve(&tx, &hash)?;
        let updated = tx.execute(
            "INSERT INTO map_frames(character,at,layers) VALUES (?1,?2,?3)
             ON CONFLICT(character) DO UPDATE SET at=excluded.at,layers=excluded.layers WHERE excluded.at>map_frames.at",
            params![character, frame.target.at, json!(frame.layers).to_string()],
        )?;
        if updated != 0 && frame.layers.monster_models == Some(true)
            && let Some(markers) = &frame.layers.monsters
        {
            monsters::observe(&tx, character, installation, account, frame.target.at, markers)?;
        }
        tx.commit()?;
        Ok((character, updated))
    }).await?;
    if updated != 0 {
        let _ = app.view_changes.send(crate::live::Change::Map(character));
    }
    Ok(StatusCode::NO_CONTENT)
}

fn validate_layers(layers: &Layers) -> Result<()> {
    if layers.monsters.as_ref().is_some_and(|monsters| {
        monsters.len() > 128 || monsters.iter().any(|marker| !marker.valid_observation())
    }) || layers.drops.as_ref().is_some_and(|drops| {
        drops.len() > 128 || drops.iter().any(|drop| !drop.position.valid_observation())
    }) || [
        &layers.npcs,
        &layers.party,
    ]
    .into_iter()
    .flatten()
    .any(|layer| layer.len() > 128 || layer.iter().any(|marker| !marker.valid_observation()))
        || layers.players.as_ref().is_some_and(|players| {
            players.len() > 128 || players.iter().any(|marker| !marker.valid_player())
        })
    {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid map observations."));
    }
    Ok(())
}

pub async fn nearby(
    State(app): State<App>,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?;
    let state = app.clone();
    app.db(move |db| {
        let tx = db.transaction()?;
        nearby_snapshot(&tx, &state, viewer.id, id).map(Json)
    }).await
}

pub(crate) fn nearby_snapshot(db: &Connection, app: &App, viewer: i64, id: i64) -> Result<Value> {
    type Observation = (Option<i64>, Option<String>);
    let active = format!("{GAME_DISCONNECTED_AT} IS NULL
        AND unixepoch(c.received_at)>=unixepoch()-{ONLINE_SECONDS}
        AND EXISTS(SELECT 1 FROM sroster_installation i WHERE i.id=c.installation_id AND i.revoked_at IS NULL)");
    let (server, region, height, regular, sampled, sample_region, sample_height, report_epoch, report_motion, sampled_epoch):
        (String, Option<u16>, Option<f64>, Observation, Observation, Option<u16>, Option<f64>,
            Option<u32>, Option<String>, Option<u32>) =
        db.query_row(&format!(
                    "SELECT c.server,c.latest->>'region',c.latest->>'z',f.at,f.layers,r.at,r.layers,r.observer_region,r.observer_z,
                            c.latest->>'location_epoch',c.latest->>'position_motion',r.location_epoch
                       FROM sroster_character c LEFT JOIN map_frames f
                      ON f.character=c.id AND f.at=c.reported_at AND {active}
                      LEFT JOIN map_radar_frames r ON r.character=c.id AND r.report_at=c.reported_at
                      AND r.installation=c.installation_id AND r.account IS c.account_id
                      AND r.at>=unixepoch()-20 AND c.latest->>'radar_sampling'=1
                      AND {active}
                      WHERE c.id=?2 AND {VISIBLE}"
                ),
                params![viewer, id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?,
                    (row.get(3)?, row.get(4)?), (row.get(5)?, row.get(6)?), row.get(7)?, row.get(8)?,
                    row.get(9)?, row.get(10)?, row.get(11)?)),
        )?;
    let current = app.live_measurements.map_context(db, id)?;
    let (current_region, current_height) = current.as_ref().and_then(|context| context.point)
        .map_or((region, height), |point| (Some(point.region), Some(point.z)));
    let current_epoch = current.as_ref().map(|context| context.teleport).or(report_epoch.map(u64::from));
    let cave = current_region.filter(|region| *region >= 0x8000);
    let floor = cave.zip(app.terrain.as_deref())
        .and_then(|(region, terrain)| terrain.standing_floor(&server, region, current_height));
    let matches = |source_region, source_height: Option<f64>| floor.as_ref().is_none_or(|floor| {
        source_region == current_region && source_height.is_some_and(|height| floor.contains(height))
    });
    let matches_epoch = |epoch: Option<u32>| epoch.zip(current_epoch)
        .is_none_or(|(frame, current)| u64::from(frame) == current);
    let ((at, raw), motion) = if sampled.0.is_some() && matches(sample_region, sample_height)
        && matches_epoch(sampled_epoch.or(report_epoch))
    {
        let motion = sampled_epoch.and_then(|epoch| current.as_ref()
            .filter(|context| context.teleport == u64::from(epoch)).map(|context| context.motion.as_str()))
            .or(report_motion.as_deref());
        (sampled, motion)
    } else if matches(region, height) && matches_epoch(report_epoch) {
        (regular, report_motion.as_deref())
    } else {
        ((None, None), None)
    };
    let mut layers = raw.as_deref().map(decode_layers).transpose()?;
    if let Some((region, floor)) = cave.zip(floor.as_ref())
        && let Some(layers) = &mut layers
    {
        layers.retain_in_area(&coordinates::MapArea::new(region, None, None), Some(floor));
    }
    let mut response = json!({"at":at,"layers":layers});
    if let (Some(_), Some(motion)) = (at, motion) {
        response["position_motion"] = json!(motion);
    }
    if let Some(region) = cave {
        response["cave"] = json!({"server":server,"region":region,"floor":floor});
    }
    Ok(response)
}

#[cfg(test)]
mod scripts_tests;
#[cfg(test)]
mod tests;
