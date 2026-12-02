//! Authorized 3D scene projection and live 3D frame streaming.

use super::{assets, consent};
use crate::{
    auth,
    db::{ApiError, App, Result},
    map::{
        self,
        coordinates::{MapArea, area_filter},
    },
    roster::{ONLINE_SECONDS, VISIBLE},
    sharing::permissions,
    telemetry::{ReportTarget, installation_hash, label},
};
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
};
use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

const LIVE_INTERVAL: i64 = 1;
const LIVE_LEASE: i64 = 15;
const LIVE_FRESH_SECONDS: i64 = 25;
const MAX_SCENE_ENTITIES: usize = 128;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BuffObservation {
    #[serde(default)]
    pub id: Option<u32>,
    pub name: String,
    #[serde(default)]
    pub remaining_seconds: Option<f64>,
    #[serde(default)]
    pub element: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TeleportLinkOption {
    pub id: u32,
    pub name: String,
    #[serde(default)]
    pub gold: Option<u64>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TeleportObservation {
    pub source_id: u32,
    pub name: String,
    pub region: u16,
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub z: Option<f64>,
    #[serde(default)]
    pub destinations: Vec<TeleportLinkOption>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SkillEffectEvent {
    pub id: String,
    pub at: i64,
    #[serde(default)]
    pub skill_id: Option<u32>,
    #[serde(default)]
    pub source_uid: Option<u32>,
    #[serde(default)]
    pub target_uid: Option<u32>,
    pub name: String,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub element: Option<String>,
    pub source_x: f64,
    pub source_y: f64,
    #[serde(default)]
    pub source_z: Option<f64>,
    #[serde(default)]
    pub target_x: Option<f64>,
    #[serde(default)]
    pub target_y: Option<f64>,
    #[serde(default)]
    pub target_z: Option<f64>,
    #[serde(default)]
    pub damage: Option<u32>,
    #[serde(default)]
    pub critical: Option<bool>,
    #[serde(default)]
    pub blocked: Option<bool>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LiveEntity {
    #[serde(default)]
    pub uid: Option<u32>,
    pub name: String,
    #[serde(default)]
    pub guild: Option<String>,
    pub region: u16,
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub z: Option<f64>,
    #[serde(default)]
    pub heading: Option<f64>,
    #[serde(default)]
    pub model: Option<u32>,
    #[serde(default)]
    pub level: Option<u16>,
    #[serde(default)]
    pub hp: Option<f64>,
    #[serde(default)]
    pub hp_max: Option<f64>,
    #[serde(default)]
    pub mp: Option<f64>,
    #[serde(default)]
    pub mp_max: Option<f64>,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub race: Option<String>,
    #[serde(default)]
    pub gender: Option<String>,
    #[serde(default)]
    pub last_skill: Option<String>,
    #[serde(default)]
    pub active_skill: Option<u32>,
    #[serde(default)]
    pub weapon_hint: Option<String>,
    #[serde(default)]
    pub hostility: Option<String>,
    #[serde(default)]
    pub moving: Option<bool>,
    #[serde(default)]
    pub estimated: Option<bool>,
    #[serde(default)]
    pub stall: Option<bool>,
    #[serde(default)]
    pub buffs: Vec<BuffObservation>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TargetObservation {
    #[serde(default)]
    pub uid: Option<u32>,
    pub name: String,
    pub kind: String,
    #[serde(default)]
    pub level: Option<u16>,
    #[serde(default)]
    pub hp: Option<f64>,
    #[serde(default)]
    pub hp_max: Option<f64>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct LiveScenePayload {
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub z: Option<f64>,
    pub region: Option<u16>,
    pub heading: Option<f64>,
    pub speed: Option<f64>,
    pub moving: Option<bool>,
    pub destination_x: Option<f64>,
    pub destination_y: Option<f64>,
    pub model: Option<u32>,
    pub race: Option<String>,
    pub gender: Option<String>,
    pub sp: Option<u64>,
    pub berserk: Option<u8>,
    pub gold: Option<u64>,
    pub active_skill: Option<u32>,
    pub buffs: Vec<BuffObservation>,
    pub target: Option<TargetObservation>,
    pub players: Vec<LiveEntity>,
    pub party: Vec<LiveEntity>,
    pub monsters: Vec<LiveEntity>,
    pub npcs: Vec<LiveEntity>,
    pub pets: Vec<LiveEntity>,
    pub teleports: Vec<TeleportObservation>,
    pub effects: Vec<SkillEffectEvent>,
    pub world_time_seconds: Option<u32>,
}

fn valid_coord(value: f64) -> bool {
    value.is_finite() && value.abs() <= 1_000_000.0
}

fn valid_opt_coord(value: Option<f64>) -> bool {
    value.is_none_or(valid_coord)
}

fn valid_buff(b: &BuffObservation) -> bool {
    label(&b.name, 120)
        && b.remaining_seconds.is_none_or(|s| s.is_finite() && (0.0..=864_000.0).contains(&s))
        && b.element.as_deref().is_none_or(|e| label(e, 32))
        && b.icon.as_deref().is_none_or(|i| label(i, 120))
}

fn valid_entity(e: &LiveEntity) -> bool {
    label(&e.name, 120)
        && e.guild.as_deref().is_none_or(|g| label(g, 120))
        && valid_coord(e.x)
        && valid_coord(e.y)
        && valid_opt_coord(e.z)
        && e.heading.is_none_or(|h| h.is_finite() && h.abs() <= 100.0)
        && e.hp.is_none_or(|v| v.is_finite() && v >= 0.0 && v <= 1e12)
        && e.hp_max.is_none_or(|v| v.is_finite() && v >= 0.0 && v <= 1e12)
        && e.mp.is_none_or(|v| v.is_finite() && v >= 0.0 && v <= 1e12)
        && e.mp_max.is_none_or(|v| v.is_finite() && v >= 0.0 && v <= 1e12)
        && e.kind.as_deref().is_none_or(|k| label(k, 40))
        && e.race.as_deref().is_none_or(|r| matches!(r, "chinese" | "european"))
        && e.gender.as_deref().is_none_or(|g| matches!(g, "male" | "female"))
        && e.last_skill.as_deref().is_none_or(|s| label(s, 120))
        && e.weapon_hint.as_deref().is_none_or(|w| label(w, 60))
        && e.hostility
            .as_deref()
            .is_none_or(|h| matches!(h, "friendly" | "neutral" | "enemy" | "party"))
        && e.buffs.len() <= 32
        && e.buffs.iter().all(valid_buff)
}

fn valid_teleport(t: &TeleportObservation) -> bool {
    t.source_id > 0
        && label(&t.name, 120)
        && valid_coord(t.x)
        && valid_coord(t.y)
        && valid_opt_coord(t.z)
        && t.destinations.len() <= 32
        && t.destinations
            .iter()
            .all(|d| d.id > 0 && label(&d.name, 120))
}

fn valid_effect(e: &SkillEffectEvent) -> bool {
    label(&e.id, 64)
        && label(&e.name, 120)
        && e.kind.as_deref().is_none_or(|k| label(k, 40))
        && e.element.as_deref().is_none_or(|el| label(el, 32))
        && valid_coord(e.source_x)
        && valid_coord(e.source_y)
        && valid_opt_coord(e.source_z)
        && valid_opt_coord(e.target_x)
        && valid_opt_coord(e.target_y)
        && valid_opt_coord(e.target_z)
}

fn validate_payload(p: &LiveScenePayload) -> Result<()> {
    let ok = valid_opt_coord(p.x)
        && valid_opt_coord(p.y)
        && valid_opt_coord(p.z)
        && valid_opt_coord(p.destination_x)
        && valid_opt_coord(p.destination_y)
        && p.heading.is_none_or(|h| h.is_finite() && h.abs() <= 100.0)
        && p.speed.is_none_or(|s| s.is_finite() && (0.0..=500.0).contains(&s))
        && p.race.as_deref().is_none_or(|r| matches!(r, "chinese" | "european"))
        && p.gender.as_deref().is_none_or(|g| matches!(g, "male" | "female"))
        && p.berserk.is_none_or(|b| b <= 5)
        && p.buffs.len() <= 64
        && p.buffs.iter().all(valid_buff)
        && p.target.as_ref().is_none_or(|t| {
            label(&t.name, 120)
                && label(&t.kind, 40)
                && t.hp.is_none_or(|v| v.is_finite() && v >= 0.0 && v <= 1e12)
                && t.hp_max.is_none_or(|v| v.is_finite() && v >= 0.0 && v <= 1e12)
        })
        && p.players.len() <= MAX_SCENE_ENTITIES
        && p.party.len() <= 16
        && p.monsters.len() <= MAX_SCENE_ENTITIES
        && p.npcs.len() <= MAX_SCENE_ENTITIES
        && p.pets.len() <= 32
        && p.teleports.len() <= 32
        && p.effects.len() <= 64
        && p.players.iter().all(valid_entity)
        && p.party.iter().all(valid_entity)
        && p.monsters.iter().all(valid_entity)
        && p.npcs.iter().all(valid_entity)
        && p.pets.iter().all(valid_entity)
        && p.teleports.iter().all(valid_teleport)
        && p.effects.iter().all(valid_effect);
    if !ok {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Invalid 3D scene observations.",
        ));
    }
    Ok(())
}

fn load_equipment_projection(
    db: &Connection,
    character: i64,
    installation: i64,
    account: Option<i64>,
) -> Result<(Vec<Value>, bool)> {
    let mut stmt = db.prepare(
        "SELECT kind,contents FROM inventory_containers
         WHERE character=?1 AND installation=?2 AND account IS ?3
           AND kind IN ('equipment','avatar','pet','transport')",
    )?;
    let mut equipment = Vec::new();
    let mut has_pet_bag = false;
    let mut rows = stmt.query(params![character, installation, account])?;
    while let Some(row) = rows.next()? {
        let kind: String = row.get(0)?;
        let raw: Option<String> = row.get(1)?;
        let Some(raw) = raw else { continue };
        let Ok(parsed) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        if matches!(kind.as_str(), "pet" | "transport") {
            if parsed.get("items").and_then(Value::as_array).is_some()
                || parsed.get("size").and_then(Value::as_u64).is_some_and(|s| s > 0)
            {
                has_pet_bag = true;
            }
            continue;
        }
        if let Some(items) = parsed.get("items").and_then(Value::as_array) {
            for item in items {
                equipment.push(json!({
                    "container": kind,
                    "slot": item.get("slot").cloned().unwrap_or(Value::Null),
                    "name": item.get("name").cloned().unwrap_or(Value::Null),
                    "model": item.get("model").cloned().unwrap_or(Value::Null),
                    "code": item.get("code").cloned().unwrap_or(Value::Null),
                    "plus": item.get("plus").cloned().unwrap_or(Value::Null),
                    "rare": item.get("facts").and_then(|f| f.get("rare")).cloned().unwrap_or(Value::Null),
                }));
            }
        }
    }
    Ok((equipment, has_pet_bag))
}

fn infer_race(role: Option<&str>, weapon: Option<&str>, model: Option<u32>, code_hint: Option<&str>) -> &'static str {
    if let Some(hint) = code_hint {
        let upper = hint.to_ascii_uppercase();
        if upper.contains("_EU_") || upper.contains("EUROPE") {
            return "european";
        }
        if upper.contains("_CH_") || upper.contains("CHINA") {
            return "chinese";
        }
    }
    if let Some(r) = role {
        let low = r.to_ascii_lowercase();
        if ["wizard", "bard", "cleric", "warrior", "warlock", "rogue"]
            .iter()
            .any(|k| low.contains(k))
        {
            return "european";
        }
        if ["blade", "glaive", "spear", "bow", "sword", "nuker", "heuksal", "bicheon", "pacheon"]
            .iter()
            .any(|k| low.contains(k))
        {
            return "chinese";
        }
    }
    if let Some(w) = weapon {
        let low = w.to_ascii_lowercase();
        if ["staff", "harp", "rod", "crossbow", "dagger", "axe", "two-handed", "one-handed"]
            .iter()
            .any(|k| low.contains(k))
        {
            return "european";
        }
    }
    if let Some(m) = model
        && (14717..=14900).contains(&m)
    {
        return "european";
    }
    "chinese"
}

fn load_live_frame(
    db: &Connection,
    character: i64,
    installation: i64,
    account: Option<i64>,
    report_at: i64,
    now: i64,
) -> Result<Option<(i64, LiveScenePayload)>> {
    let row: Option<(i64, String)> = db
        .query_row(
            "SELECT at,scene FROM world3d_frames
             WHERE character=?1 AND installation=?2 AND account IS ?3
               AND report_at=?4 AND at>=?5",
            params![character, installation, account, report_at, now - LIVE_FRESH_SECONDS],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((at, raw)) = row else {
        return Ok(None);
    };
    let parsed = serde_json::from_str::<LiveScenePayload>(&raw).ok();
    Ok(parsed.map(|payload| (at, payload)))
}

/// Checks whether a `use_teleport` command targets a currently observed usable teleport on the character.
pub(crate) fn teleport_allowed(
    db: &Connection,
    character: i64,
    expected_region: u16,
    source_id: u32,
    destination_id: u32,
) -> Result<bool> {
    let row: Option<(i64, Option<i64>, i64, String)> = db
        .query_row(
            "SELECT installation_id,account_id,reported_at,latest FROM sroster_character WHERE id=?1",
            [character],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    let Some((installation, account, report_at, latest_raw)) = row else {
        return Ok(false);
    };
    let latest: Value = serde_json::from_str(&latest_raw).unwrap_or(Value::Null);
    let current_region = latest["region"].as_u64().and_then(|v| u16::try_from(v).ok());
    let current_x = latest["x"].as_f64();
    let current_y = latest["y"].as_f64();
    let Some(region) = current_region else {
        return Ok(false);
    };
    let area = MapArea::new(region, current_x, current_y);
    let now = Utc::now().timestamp();
    let Some((_, live)) = load_live_frame(db, character, installation, account, report_at, now)?
    else {
        return Ok(false);
    };
    Ok(live.teleports.iter().any(|tp| {
        tp.source_id == source_id
            && (tp.region == expected_region || area.contains(tp.region, tp.x, tp.y))
            && tp.destinations.iter().any(|d| d.id == destination_id)
    }))
}

pub async fn get(
    State(app): State<App>,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?;
    let world3d = app.world3d.clone();
    let payload = app
        .db(move |db| {
            let now = Utc::now().timestamp();
            let run_bot_scope = permissions::write_scope(&[permissions::RUN_BOT]);
            let sql = format!(
                "SELECT c.id,c.name,c.server,c.owner_id,c.installation_id,c.account_id,
                        c.reported_at,unixepoch(c.received_at),c.latest,
                        i.revoked_at IS NULL,
                        ({run_bot_scope}) AS can_run_bot,
                        CASE WHEN c.owner_id=?1 THEN 'owner'
                             WHEN EXISTS(SELECT 1 FROM active_character_grants g
                               WHERE g.grantee_id=?1 AND g.access='play' AND g.character_id=c.id)
                             THEN 'play' ELSE 'read' END AS access
                 FROM sroster_character c
                 JOIN sroster_installation i ON i.id=c.installation_id
                 WHERE c.id=?2 AND {VISIBLE}"
            );
            let row: Option<(
                i64,
                String,
                String,
                i64,
                i64,
                Option<i64>,
                i64,
                i64,
                String,
                bool,
                bool,
                String,
            )> = db
                .query_row(&sql, params![viewer.id, id], |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                        r.get(8)?,
                        r.get(9)?,
                        r.get(10)?,
                        r.get(11)?,
                    ))
                })
                .optional()?;
            let Some((
                char_id,
                name,
                server,
                _owner,
                installation,
                account,
                report_at,
                received_at,
                latest_raw,
                install_active,
                can_run_bot,
                access,
            )) = row
            else {
                return Err(ApiError(StatusCode::NOT_FOUND, "Resource unavailable."));
            };

            let latest: Value = serde_json::from_str(&latest_raw).unwrap_or_else(|_| json!({}));
            let online = install_active && now - received_at <= ONLINE_SECONDS;
            let live = if online {
                load_live_frame(db, char_id, installation, account, report_at, now)?
            } else {
                None
            };
            let live_at = live.as_ref().map(|(at, _)| *at);
            let live_data = live.map(|(_, data)| data);

            let region = live_data
                .as_ref()
                .and_then(|d| d.region)
                .or_else(|| latest["region"].as_u64().and_then(|v| u16::try_from(v).ok()));
            let x = live_data.as_ref().and_then(|d| d.x).or_else(|| latest["x"].as_f64());
            let y = live_data.as_ref().and_then(|d| d.y).or_else(|| latest["y"].as_f64());
            let z = live_data.as_ref().and_then(|d| d.z).or_else(|| latest["z"].as_f64());

            let (own_equipment, has_pet_bag) =
                load_equipment_projection(db, char_id, installation, account)?;

            // Collect all characters in the same area that this viewer is authorized to inspect
            // so owned/shared party members and nearby players receive their real worn equipment.
            let mut visible_peers: HashMap<String, (i64, Value, Vec<Value>)> = HashMap::new();
            let mut visible_same_area_party = Vec::new();
            if let Some(reg) = region {
                let area = MapArea::new(reg, x, y);
                let position = area_filter("c.latest->>'region'", "c.latest->>'x'", "c.latest->>'y'");
                let peer_sql = format!(
                    "SELECT c.id,c.name,c.installation_id,c.account_id,c.latest,unixepoch(c.received_at),
                            i.revoked_at IS NULL
                     FROM sroster_character c
                     JOIN sroster_installation i ON i.id=c.installation_id
                     WHERE {VISIBLE} AND c.server=?2 AND c.id!=?5 AND {position}
                       AND unixepoch(c.received_at)>=?6"
                );
                let mut stmt = db.prepare(&peer_sql)?;
                let mut rows = stmt.query(params![
                    viewer.id,
                    server,
                    area.region,
                    json!(area.regions()).to_string(),
                    char_id,
                    now - ONLINE_SECONDS
                ])?;
                while let Some(r) = rows.next()? {
                    let pid: i64 = r.get(0)?;
                    let pname: String = r.get(1)?;
                    let pinst: i64 = r.get(2)?;
                    let pacc: Option<i64> = r.get(3)?;
                    let platest: Value =
                        serde_json::from_str(&r.get::<_, String>(4)?).unwrap_or_else(|_| json!({}));
                    let pactive: bool = r.get(6)?;
                    if !pactive {
                        continue;
                    }
                    let (peq, _) = load_equipment_projection(db, pid, pinst, pacc)?;
                    visible_same_area_party.push((pid, pname.clone(), platest.clone(), peq.clone()));
                    visible_peers.insert(pname.to_lowercase(), (pid, platest, peq));
                }
            }

            // Fallback to existing map_frames / radar frames when high-frequency 3D frame is absent.
            let fallback_layers: Option<Value> = if online {
                db.query_row(
                    "SELECT coalesce(r.layers,f.layers) FROM sroster_character c
                     LEFT JOIN map_frames f ON f.character=c.id AND f.at=c.reported_at
                     LEFT JOIN map_radar_frames r ON r.character=c.id AND r.report_at=c.reported_at
                       AND r.installation=c.installation_id AND r.account IS c.account_id
                       AND r.at>=?2
                     WHERE c.id=?1",
                    params![char_id, now - 20],
                    |r| r.get::<_, Option<String>>(0),
                )
                .optional()?
                .flatten()
                .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
            } else {
                None
            };

            // Fallback active buffs & summoned pets from activity_frames / latest report.
            let activity: Option<Value> = db
                .query_row(
                    "SELECT observations FROM activity_frames WHERE character=?1 AND at=?2",
                    params![char_id, report_at],
                    |r| r.get::<_, String>(0),
                )
                .optional()?
                .and_then(|raw| serde_json::from_str::<Value>(&raw).ok());

            let buffs: Vec<Value> = if let Some(ref d) = live_data
                && !d.buffs.is_empty()
            {
                d.buffs.iter().map(|b| json!(b)).collect()
            } else if let Some(arr) = latest.get("buffs").and_then(Value::as_array) {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(|b| json!({"name": b}))
                    .collect()
            } else {
                Vec::new()
            };

            // Build party list combining live 3D frame, fallback map_frames, and visible same-area peers.
            let mut party_out = Vec::new();
            let mut seen_party = HashSet::new();
            if let Some(ref d) = live_data {
                for p in &d.party {
                    if p.name.eq_ignore_ascii_case(&name) {
                        continue;
                    }
                    seen_party.insert(p.name.to_lowercase());
                    let peer = visible_peers.get(&p.name.to_lowercase());
                    party_out.push(project_actor(p, peer, true));
                }
            } else if let Some(arr) = fallback_layers
                .as_ref()
                .and_then(|l| l.get("party"))
                .and_then(Value::as_array)
            {
                for item in arr {
                    let Some(pname) = item.get("name").and_then(Value::as_str) else {
                        continue;
                    };
                    if pname.eq_ignore_ascii_case(&name) || !seen_party.insert(pname.to_lowercase()) {
                        continue;
                    }
                    let entity = LiveEntity {
                        uid: None,
                        name: pname.to_string(),
                        guild: None,
                        region: item["region"].as_u64().unwrap_or(0) as u16,
                        x: item["x"].as_f64().unwrap_or(0.0),
                        y: item["y"].as_f64().unwrap_or(0.0),
                        z: item["z"].as_f64(),
                        heading: None,
                        model: None,
                        level: None,
                        hp: None,
                        hp_max: None,
                        mp: None,
                        mp_max: None,
                        kind: Some("party".into()),
                        race: None,
                        gender: None,
                        last_skill: None,
                        active_skill: None,
                        weapon_hint: None,
                        hostility: Some("party".into()),
                        moving: None,
                        estimated: item["estimated"].as_bool(),
                        stall: None,
                        buffs: Vec::new(),
                    };
                    let peer = visible_peers.get(&pname.to_lowercase());
                    party_out.push(project_actor(&entity, peer, true));
                }
            }
            // Only append visible same-area roster peers into `party` when they are not already
            // reported in the live 3D `players` list (so non-party shared characters stay in `players`
            // with real equipment instead of being misclassified as party members).
            let live_player_names: HashSet<String> = live_data
                .as_ref()
                .map(|d| d.players.iter().map(|p| p.name.to_lowercase()).collect())
                .unwrap_or_default();
            for (pid, pname, platest, peq) in &visible_same_area_party {
                if live_player_names.contains(&pname.to_lowercase())
                    || !seen_party.insert(pname.to_lowercase())
                {
                    continue;
                }
                let Some(px) = platest["x"].as_f64() else { continue };
                let Some(py) = platest["y"].as_f64() else { continue };
                let preg = platest["region"].as_u64().unwrap_or(0) as u16;
                let pbuffs: Vec<Value> = platest
                    .get("buffs")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(|b| json!({"name": b}))
                            .collect()
                    })
                    .unwrap_or_default();
                let race = infer_race(
                    platest["role"].as_str(),
                    platest["weapon"].as_str(),
                    None,
                    peq.first().and_then(|e| e["code"].as_str()),
                );
                party_out.push(json!({
                    "character_id": pid,
                    "name": pname,
                    "guild": platest.get("guild").cloned().unwrap_or(Value::Null),
                    "level": platest.get("level").cloned().unwrap_or(Value::Null),
                    "region": preg,
                    "x": px,
                    "y": py,
                    "z": platest.get("z").cloned().unwrap_or(Value::Null),
                    "hp": platest.get("hp").cloned().unwrap_or(Value::Null),
                    "hp_max": platest.get("hp_max").cloned().unwrap_or(Value::Null),
                    "mp": platest.get("mp").cloned().unwrap_or(Value::Null),
                    "mp_max": platest.get("mp_max").cloned().unwrap_or(Value::Null),
                    "model": platest.get("model").cloned().unwrap_or(Value::Null),
                    "race": race,
                    "gender": platest.get("gender").cloned().unwrap_or(Value::Null),
                    "weapon": platest.get("weapon").cloned().unwrap_or(Value::Null),
                    "shield": platest.get("shield").cloned().unwrap_or(Value::Null),
                    "hostility": "party",
                    "appearance": "real",
                    "equipment": peq,
                    "buffs": pbuffs,
                }));
            }

            // Build nearby players (real gear ONLY if visible to viewer, otherwise approximate!).
            let mut players_out = Vec::new();
            let mut seen_players: HashSet<String> = seen_party.clone();
            seen_players.insert(name.to_lowercase());
            if let Some(ref d) = live_data {
                for p in &d.players {
                    if !seen_players.insert(p.name.to_lowercase()) {
                        continue;
                    }
                    let peer = visible_peers.get(&p.name.to_lowercase());
                    players_out.push(project_actor(p, peer, false));
                }
            } else if let Some(arr) = fallback_layers
                .as_ref()
                .and_then(|l| l.get("players"))
                .and_then(Value::as_array)
            {
                for item in arr {
                    let Some(pname) = item.get("name").and_then(Value::as_str) else {
                        continue;
                    };
                    if !seen_players.insert(pname.to_lowercase()) {
                        continue;
                    }
                    let entity = LiveEntity {
                        uid: None,
                        name: pname.to_string(),
                        guild: None,
                        region: item["region"].as_u64().unwrap_or(0) as u16,
                        x: item["x"].as_f64().unwrap_or(0.0),
                        y: item["y"].as_f64().unwrap_or(0.0),
                        z: item["z"].as_f64(),
                        heading: None,
                        model: None,
                        level: None,
                        hp: None,
                        hp_max: None,
                        mp: None,
                        mp_max: None,
                        kind: Some("player".into()),
                        race: None,
                        gender: None,
                        last_skill: None,
                        active_skill: None,
                        weapon_hint: None,
                        hostility: Some("neutral".into()),
                        moving: None,
                        estimated: item["estimated"].as_bool(),
                        stall: None,
                        buffs: Vec::new(),
                    };
                    let peer = visible_peers.get(&pname.to_lowercase());
                    players_out.push(project_actor(&entity, peer, false));
                }
            }

            let monsters_out: Vec<Value> = if let Some(ref d) = live_data {
                d.monsters.iter().map(|m| json!(m)).collect()
            } else if let Some(arr) = fallback_layers
                .as_ref()
                .and_then(|l| l.get("monsters"))
                .and_then(Value::as_array)
            {
                arr.clone()
            } else {
                Vec::new()
            };

            let npcs_out: Vec<Value> = if let Some(ref d) = live_data {
                d.npcs
                    .iter()
                    .map(|n| {
                        let mut v = json!(n);
                        v["interactive"] = json!(false);
                        v
                    })
                    .collect()
            } else if let Some(arr) = fallback_layers
                .as_ref()
                .and_then(|l| l.get("npcs"))
                .and_then(Value::as_array)
            {
                arr.iter()
                    .map(|n| {
                        let mut v = n.clone();
                        v["interactive"] = json!(false);
                        v
                    })
                    .collect()
            } else {
                Vec::new()
            };

            let drops_out: Vec<Value> = fallback_layers
                .as_ref()
                .and_then(|l| l.get("drops"))
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();

            let pets_out: Vec<Value> = if let Some(ref d) = live_data
                && !d.pets.is_empty()
            {
                d.pets.iter().map(|p| json!(p)).collect()
            } else if let Some(summoned) = activity
                .as_ref()
                .and_then(|a| a.get("pets"))
                .and_then(|p| p.get("summoned"))
                .and_then(Value::as_array)
            {
                summoned
                    .iter()
                    .enumerate()
                    .map(|(idx, pet)| {
                        json!({
                            "name": pet.get("name").and_then(Value::as_str).unwrap_or("Pet"),
                            "kind": pet.get("type").and_then(Value::as_str).unwrap_or("pick"),
                            "region": region.unwrap_or(0),
                            "x": x.unwrap_or(0.0) + 1.8 * ((idx as f64) + 1.0),
                            "y": y.unwrap_or(0.0) - 1.5,
                            "z": z,
                            "hp": pet.get("hp"),
                            "hp_max": pet.get("hp_max"),
                            "model": pet.get("model"),
                        })
                    })
                    .collect()
            } else {
                Vec::new()
            };

            let teleports_out: Vec<Value> = live_data
                .as_ref()
                .map(|d| d.teleports.iter().map(|t| json!(t)).collect())
                .unwrap_or_default();

            let effects_out: Vec<Value> = live_data
                .as_ref()
                .map(|d| d.effects.iter().map(|e| json!(e)).collect())
                .unwrap_or_default();

            let target_out = live_data
                .as_ref()
                .and_then(|d| d.target.as_ref())
                .map(|t| json!(t))
                .unwrap_or(Value::Null);

            let xp = latest["xp"].as_f64();
            let max_xp = latest["max_xp"].as_f64().filter(|n| *n > 0.0);
            let xp_percent = xp
                .zip(max_xp)
                .filter(|(x, m)| *x >= 0.0 && x <= m)
                .map(|(x, m)| 100.0 * x / m);

            let botting = latest["botting"].as_bool().unwrap_or(false);
            let dead = latest["dead"].as_bool().unwrap_or(false);
            let bot_controls = latest["bot_controls"].as_bool().unwrap_or(false);
            let walk_controls = latest["walk_controls"].as_bool().unwrap_or(false);
            let teleport_controls = latest["teleport_controls"].as_bool().unwrap_or(false);

            let can_walk = can_run_bot
                && !viewer.locked
                && online
                && bot_controls
                && walk_controls
                && !botting
                && !dead
                && region.is_some();
            let can_teleport = can_run_bot
                && !viewer.locked
                && online
                && bot_controls
                && teleport_controls
                && !dead
                && region.is_some();

            let build = latest["native_asset_build"].as_str().map(str::to_owned);
            let asset_source = assets::describe_source(&world3d, &server, build.as_deref());
            let consented = match region {
                Some(r) => consent::has_consent(db, viewer.id, &server, r)?,
                None => false,
            };

            let own_race = live_data
                .as_ref()
                .and_then(|d| d.race.as_deref())
                .unwrap_or_else(|| {
                    infer_race(
                        latest["role"].as_str(),
                        latest["weapon"].as_str(),
                        live_data.as_ref().and_then(|d| d.model),
                        own_equipment.first().and_then(|e| e["code"].as_str()),
                    )
                });
            let own_gender = live_data
                .as_ref()
                .and_then(|d| d.gender.as_deref())
                .unwrap_or("male");

            // Silkroad day cycle: 24 in-game hours = 2 real hours (7200s) when not explicitly reported.
            let world_time = live_data
                .as_ref()
                .and_then(|d| d.world_time_seconds)
                .unwrap_or_else(|| ((now.rem_euclid(7200) * 12) % 86400) as u32);

            let camp = match (
                latest["camp_region"].as_u64(),
                latest["camp_x"].as_f64(),
                latest["camp_y"].as_f64(),
                latest["radius"].as_f64(),
            ) {
                (Some(cr), Some(cx), Some(cy), Some(r)) if r > 0.0 => json!({
                    "name": latest.get("camp").cloned().unwrap_or(Value::Null),
                    "region": cr,
                    "x": cx,
                    "y": cy,
                    "radius": r,
                    "pick_radius": latest.get("pick_radius").cloned().unwrap_or(Value::Null),
                }),
                _ => Value::Null,
            };

            let capabilities_json = json!({
                "can_walk": can_walk,
                "can_teleport": can_teleport,
                "walk_blocked_reason": if !can_run_bot || viewer.locked {
                    Some("permission")
                } else if !online || !bot_controls || !walk_controls {
                    Some("unavailable")
                } else if dead {
                    Some("dead")
                } else if botting {
                    Some("bot_running")
                } else {
                    None::<&str>
                },
                "has_pet_bag": has_pet_bag || !pets_out.is_empty(),
            });
            let character_json = json!({
                "id": char_id,
                "name": name,
                "server": server,
                "guild": latest.get("guild").cloned().unwrap_or(Value::Null),
                "level": latest.get("level").cloned().unwrap_or(json!(1)),
                "role": latest.get("role").cloned().unwrap_or(Value::Null),
                "zone": latest.get("zone").cloned().unwrap_or(Value::Null),
                "hp": latest.get("hp").cloned().unwrap_or(Value::Null),
                "hp_max": latest.get("hp_max").cloned().unwrap_or(Value::Null),
                "mp": latest.get("mp").cloned().unwrap_or(Value::Null),
                "mp_max": latest.get("mp_max").cloned().unwrap_or(Value::Null),
                "xp": xp,
                "max_xp": max_xp,
                "xp_percent": xp_percent,
                "sp": live_data.as_ref().and_then(|d| d.sp).or_else(|| latest["sp"].as_u64()),
                "berserk": live_data.as_ref().and_then(|d| d.berserk).or_else(|| latest["berserk"].as_u64().and_then(|v| u8::try_from(v.min(5)).ok())),
                "gold": live_data.as_ref().and_then(|d| d.gold).or_else(|| latest["gold"].as_u64()),
                "active_skill": live_data.as_ref().and_then(|d| d.active_skill),
                "region": region,
                "x": x,
                "y": y,
                "z": z,
                "heading": live_data.as_ref().and_then(|d| d.heading).unwrap_or(0.0),
                "speed": live_data.as_ref().and_then(|d| d.speed),
                "moving": live_data.as_ref().and_then(|d| d.moving).unwrap_or(false),
                "destination_x": live_data.as_ref().and_then(|d| d.destination_x),
                "destination_y": live_data.as_ref().and_then(|d| d.destination_y),
                "botting": botting,
                "dead": dead,
                "online": online,
                "received_at": received_at,
                "model": live_data.as_ref().and_then(|d| d.model)
                    .or_else(|| latest["model"].as_u64().and_then(|v| u32::try_from(v).ok())),
                "race": own_race,
                "gender": own_gender,
                "weapon": latest.get("weapon").cloned().unwrap_or(Value::Null),
                "shield": latest.get("shield").cloned().unwrap_or(Value::Null),
                "job_type": latest.get("job_type").cloned().unwrap_or(Value::Null),
                "appearance": "real",
                "equipment": own_equipment,
                "buffs": buffs,
            });
            Ok(json!({
                "now": now,
                "live_at": live_at,
                "access": access,
                "world_time_seconds": world_time,
                "consent": {
                    "required": !consented,
                    "consented": consented,
                },
                "assets": asset_source,
                "capabilities": capabilities_json,
                "character": character_json,
                "camp": camp,
                "target": target_out,
                "party": party_out,
                "players": players_out,
                "monsters": monsters_out,
                "npcs": npcs_out,
                "pets": pets_out,
                "drops": drops_out,
                "teleports": teleports_out,
                "effects": effects_out,
            }))
        })
        .await?;
    Ok(Json(payload))
}

fn project_actor(
    entity: &LiveEntity,
    visible_peer: Option<&(i64, Value, Vec<Value>)>,
    is_party: bool,
) -> Value {
    if let Some((pid, platest, peq)) = visible_peer {
        let race = entity.race.as_deref().unwrap_or_else(|| {
            infer_race(
                platest["role"].as_str(),
                platest["weapon"].as_str(),
                entity.model,
                peq.first().and_then(|e| e["code"].as_str()),
            )
        });
        let merged_buffs: Vec<Value> = if !entity.buffs.is_empty() {
            entity.buffs.iter().map(|b| json!(b)).collect()
        } else if let Some(arr) = platest.get("buffs").and_then(Value::as_array) {
            arr.iter()
                .filter_map(Value::as_str)
                .map(|b| json!({"name": b}))
                .collect()
        } else {
            Vec::new()
        };
        json!({
            "uid": entity.uid,
            "character_id": pid,
            "name": entity.name,
            "guild": entity.guild.as_deref().or_else(|| platest["guild"].as_str()),
            "level": entity.level.map(u64::from).or_else(|| platest["level"].as_u64()),
            "region": entity.region,
            "x": entity.x,
            "y": entity.y,
            "z": entity.z.or_else(|| platest["z"].as_f64()),
            "heading": entity.heading.unwrap_or(0.0),
            "hp": entity.hp.or_else(|| platest["hp"].as_f64()),
            "hp_max": entity.hp_max.or_else(|| platest["hp_max"].as_f64()),
            "mp": entity.mp.or_else(|| platest["mp"].as_f64()),
            "mp_max": entity.mp_max.or_else(|| platest["mp_max"].as_f64()),
            "model": entity.model.or_else(|| platest["model"].as_u64().and_then(|v| u32::try_from(v).ok())),
            "race": race,
            "gender": entity.gender.as_deref().or_else(|| platest["gender"].as_str()),
            "weapon": platest.get("weapon").cloned().unwrap_or(Value::Null),
            "shield": platest.get("shield").cloned().unwrap_or(Value::Null),
            "active_skill": entity.active_skill,
            "hostility": entity.hostility.as_deref().unwrap_or(if is_party { "party" } else { "friendly" }),
            "moving": entity.moving.unwrap_or(false),
            "estimated": entity.estimated.unwrap_or(false),
            "stall": entity.stall.unwrap_or(false),
            "appearance": "real",
            "equipment": peq,
            "buffs": merged_buffs,
        })
    } else {
        // Unshared player: approximate appearance inferred solely from race & last observed skill/weapon.
        let race = entity
            .race
            .as_deref()
            .unwrap_or_else(|| infer_race(None, entity.weapon_hint.as_deref(), entity.model, entity.last_skill.as_deref()));
        json!({
            "uid": entity.uid,
            "name": entity.name,
            "guild": entity.guild,
            "level": entity.level,
            "region": entity.region,
            "x": entity.x,
            "y": entity.y,
            "z": entity.z,
            "heading": entity.heading.unwrap_or(0.0),
            "hp": entity.hp,
            "hp_max": entity.hp_max,
            "mp": entity.mp,
            "mp_max": entity.mp_max,
            "model": entity.model,
            "race": race,
            "gender": entity.gender,
            "weapon_hint": entity.weapon_hint,
            "last_skill": entity.last_skill,
            "active_skill": entity.active_skill,
            "hostility": entity.hostility.as_deref().unwrap_or(if is_party { "party" } else { "neutral" }),
            "moving": entity.moving.unwrap_or(false),
            "estimated": entity.estimated.unwrap_or(false),
            "stall": entity.stall.unwrap_or(false),
            "appearance": "approximate",
            "equipment": Value::Null,
            "buffs": entity.buffs,
        })
    }
}

pub async fn heartbeat(
    State(app): State<App>,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> Result<Json<Value>> {
    let viewer = auth::csrf_user(&app, &headers).await?.id;
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let active: Option<bool> = tx
            .query_row(
                &format!(
                    "SELECT unixepoch(c.received_at)>=unixepoch()-{ONLINE_SECONDS}
                        AND i.revoked_at IS NULL
                     FROM sroster_character c
                     JOIN sroster_installation i ON i.id=c.installation_id
                     WHERE c.id=?2 AND {VISIBLE}"
                ),
                params![viewer, id],
                |r| r.get(0),
            )
            .optional()?;
        let Some(online) = active else {
            return Err(ApiError(StatusCode::NOT_FOUND, "Resource unavailable."));
        };
        if online {
            let now = Utc::now().timestamp();
            tx.execute(
                "INSERT INTO world3d_live_demands(character,actor,requested,expires)
                 VALUES(?1,?2,?3,?4)
                 ON CONFLICT(character) DO UPDATE SET actor=excluded.actor,
                   requested=excluded.requested,expires=excluded.expires",
                params![id, viewer, now, now + LIVE_LEASE],
            )?;
        }
        tx.commit()?;
        Ok(Json(json!({ "active": online })))
    })
    .await
}

fn demand_authorized(db: &Connection, actor: i64, character: i64) -> Result<bool> {
    Ok(db
        .prepare(&format!(
            "SELECT 1 FROM sroster_character c
             JOIN sroster_installation i ON i.id=c.installation_id AND i.revoked_at IS NULL
             WHERE c.id=?2 AND {VISIBLE} AND unixepoch(c.received_at)>=unixepoch()-{ONLINE_SECONDS}"
        ))?
        .exists(params![actor, character])?)
}

pub async fn publisher_next(
    State(app): State<App>,
    headers: HeaderMap,
    Json(target): Json<ReportTarget>,
) -> Result<Json<Value>> {
    let hash = installation_hash(&headers)?;
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (character, installation, account) = target.resolve(&tx, &hash)?;
        let now = Utc::now().timestamp();
        let demand: Option<i64> = tx
            .query_row(
                "SELECT actor FROM world3d_live_demands
                 WHERE character=?1 AND expires>?2
                   AND (claimed_at IS NULL OR (claimed_at<requested AND claimed_at<=?2-?3))",
                params![character, now, LIVE_INTERVAL],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(actor) = demand
            && demand_authorized(&tx, actor, character)?
        {
            tx.execute(
                "UPDATE world3d_live_demands
                 SET claimed_at=?2,claimed_report_at=?3,claimed_installation=?4,claimed_account=?5
                 WHERE character=?1",
                params![character, now, target.at, installation, account],
            )?;
            tx.commit()?;
            return Ok(Json(json!({ "claim": now })));
        }
        Ok(Json(json!({ "claim": Value::Null })))
    })
    .await
}

#[derive(Deserialize)]
pub struct FrameUpload {
    #[serde(flatten)]
    target: ReportTarget,
    claim: i64,
    scene: LiveScenePayload,
}

pub async fn publisher_frame(
    State(app): State<App>,
    headers: HeaderMap,
    Json(upload): Json<FrameUpload>,
) -> Result<StatusCode> {
    let hash = installation_hash(&headers)?;
    validate_payload(&upload.scene)?;
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (character, installation, account) = upload.target.resolve(&tx, &hash)?;
        let now = Utc::now().timestamp();
        let demand: Option<i64> = tx
            .query_row(
                "SELECT actor FROM world3d_live_demands
                 WHERE character=?1 AND expires>?2 AND claimed_at=?3
                   AND claimed_report_at=?4 AND claimed_installation=?5 AND claimed_account IS ?6",
                params![
                    character,
                    now,
                    upload.claim,
                    upload.target.at,
                    installation,
                    account
                ],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(actor) = demand
            && demand_authorized(&tx, actor, character)?
        {
            let encoded = serde_json::to_string(&upload.scene).map_err(|_| {
                ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Could not encode 3D frame.")
            })?;
            tx.execute(
                "INSERT INTO world3d_frames(character,installation,account,report_at,claim,at,scene)
                 VALUES(?1,?2,?3,?4,?5,?6,?7)
                 ON CONFLICT(character) DO UPDATE SET
                   installation=excluded.installation,account=excluded.account,
                   report_at=excluded.report_at,claim=excluded.claim,
                   at=excluded.at,scene=excluded.scene
                 WHERE excluded.claim>=world3d_frames.claim",
                params![
                    character,
                    installation,
                    account,
                    upload.target.at,
                    upload.claim,
                    now,
                    encoded
                ],
            )?;
            tx.commit()?;
            return Ok(StatusCode::NO_CONTENT);
        }
        Err(ApiError(
            StatusCode::CONFLICT,
            "3D live frame no longer requested.",
        ))
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(crate) fn prune(db: &Connection, now: i64) -> rusqlite::Result<()> {
    db.execute("DELETE FROM world3d_live_demands WHERE expires<=?1", [now])?;
    db.execute("DELETE FROM world3d_frames WHERE at<=?1", [now - 300])?;
    Ok(())
}

// Keep map import referenced even when unused directly.
#[allow(dead_code)]
fn _keep_map_ref() {
    let _ = map::nearby;
}
