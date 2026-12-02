use std::collections::HashSet;

use axum::{Json, extract::{Path, Query, State}, http::{HeaderMap, StatusCode}};
use rusqlite::{Connection, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    auth,
    db::{ApiError, App, Result},
    live_measurements::Measurements,
    roster::VISIBLE,
    telemetry::{ReportTarget, installation_hash, label},
};

const VSRO_LOCALE: u8 = 22;

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct Position {
    region: Option<u16>,
    x: f64,
    y: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    estimated: Option<bool>,
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PartyMember {
    name: String,
    guild: Option<String>,
    level: Option<u8>,
    hp: Option<u8>,
    mp: Option<u8>,
    leader: Option<bool>,
    nearby: Option<bool>,
    position: Option<Position>,
    #[serde(skip_serializing_if = "Option::is_none")]
    zone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    distance: Option<f64>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct GuildMember {
    name: String,
    level: Option<u8>,
    online: Option<bool>,
    region: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    zone: Option<String>,
    donated_gp: Option<u32>,
    authority: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    member_class: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    role: Option<GuildRole>,
    #[serde(skip_serializing_if = "Option::is_none")]
    authorities: Option<GuildAuthorities>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum GuildRole { Master, Staff, Member }

impl GuildRole {
    fn from_vsro(member_class: u8) -> Option<Self> {
        match member_class {
            0 => Some(Self::Master),
            5 => Some(Self::Staff),
            10 => Some(Self::Member),
            _ => None,
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct GuildAuthorities {
    join: bool,
    withdraw: bool,
    union: bool,
    storage: bool,
    notice: bool,
}

impl GuildAuthorities {
    fn from_vsro(mask: u32) -> Self {
        Self {
            join: mask & 0x01 != 0,
            withdraw: mask & 0x02 != 0,
            union: mask & 0x04 != 0,
            storage: mask & 0x08 != 0,
            notice: mask & 0x10 != 0,
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct UnionGuild {
    name: String,
    level: Option<u8>,
    count: Option<u16>,
    master: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct AcademyMember {
    name: String,
    level: Option<u8>,
    online: Option<bool>,
    member_type: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    role: Option<AcademyRole>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum AcademyRole { Guardian, Assistant, Apprentice }

impl AcademyRole {
    fn from_vsro(member_type: u8) -> Option<Self> {
        match member_type {
            0 => Some(Self::Guardian),
            1 => Some(Self::Assistant),
            2 => Some(Self::Apprentice),
            _ => None,
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct AcademyNotice {
    title: String,
    body: String,
}

impl AcademyNotice {
    fn valid(&self) -> bool {
        self.title.chars().count() <= 128 && self.title.chars().all(|ch| !ch.is_control())
            && self.body.chars().count() <= 2048
            && self.body.chars().all(|ch| !ch.is_control() || matches!(ch, '\t' | '\r' | '\n'))
    }
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct TaxiPassenger {
    name: String,
    level: Option<u8>,
    remaining: Option<i32>,
    party: Option<bool>,
    exchanging: Option<bool>,
    dead: Option<bool>,
}

#[derive(Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct TaxiFrame {
    rows: Option<Vec<TaxiPassenger>>,
}

impl TaxiFrame {
    pub(crate) fn valid(&self) -> bool {
        valid_taxi(&self.rows)
    }
}

fn valid_taxi(rows: &Option<Vec<TaxiPassenger>>) -> bool {
    valid_roster(rows, 64, |m| m.name.as_str(), |m| m.level != Some(0))
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum PlayerSource { Nearby, Party, Spawns }

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct PlayerGear {
    name: String,
    model: Option<u32>,
    level: Option<u8>,
    degree: Option<u8>,
    plus: Option<u8>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct NearbyPlayer {
    name: String,
    guild: Option<String>,
    level: Option<u8>,
    position: Option<Position>,
    gear: Option<Vec<PlayerGear>>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Players {
    source: PlayerSource,
    rows: Vec<NearbyPlayer>,
}

impl Players {
    fn valid(&self) -> bool {
        let mut names = HashSet::new();
        self.rows.len() <= 128 && self.rows.iter().all(|player| {
            label(&player.name, 120) && names.insert(player.name.to_lowercase())
                && player.guild.as_deref().is_none_or(|guild| label(guild, 120))
                && player.level != Some(0)
                && player.position.as_ref().is_none_or(|p| {
                    p.x.abs() <= 1_000_000.0 && p.y.abs() <= 1_000_000.0 && (p.estimated.is_none()
                    || matches!(self.source, PlayerSource::Spawns) && p.region.is_some_and(|region| {
                        region & 0x8000 == 0 && crate::map::coordinates::outdoor_region(p.x, p.y) == Some(region)
                    }))
                })
                && player.gear.as_ref().is_none_or(|gear| matches!(self.source, PlayerSource::Nearby | PlayerSource::Spawns)
                    && gear.len() <= 32 && gear.iter().all(|item| label(&item.name, 120)
                        && item.model != Some(0) && item.degree.is_none_or(|degree| degree <= 32)))
        })
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Observations {
    #[serde(skip_serializing_if = "Option::is_none")]
    game_locale: Option<u8>,
    party: Option<Vec<PartyMember>>,
    guild: Option<Vec<GuildMember>>,
    guild_union: Option<Vec<UnionGuild>>,
    academy: Option<Vec<AcademyMember>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    academy_notice: Option<AcademyNotice>,
    players: Option<Players>,
    taxi: Option<Vec<TaxiPassenger>>,
}

impl Observations {
    fn has_guild_ranks(&self) -> bool {
        self.guild.as_ref().is_some_and(|rows| rows.iter().any(|member| member.member_class.is_some()))
    }

    fn valid(&self, reporter: &str) -> bool {
        let valid_guild_ranks = !self.has_guild_ranks() || self.game_locale == Some(VSRO_LOCALE)
            && self.guild.as_ref().is_some_and(|rows| {
                rows.iter().all(|member| member.member_class.is_some())
                    && rows.iter().any(|member| member.name == reporter)
                    && rows.iter().filter(|member| member.member_class == Some(0)).count() == 1
            });
        self.game_locale != Some(0) && valid_party_members(&self.party)
            && valid_roster(&self.guild, 256, |m| m.name.as_str(), |m| {
                m.role.is_none() && m.authorities.is_none() && (m.region.is_none() || m.online == Some(true))
                    && m.zone.as_deref().is_none_or(|zone| m.region.is_some_and(|region| region > 0) && label(zone, 120))
            })
            && valid_guild_ranks
            && valid_roster(&self.guild_union, 64, |g| g.name.as_str(), |g| g.master.as_deref().is_none_or(|name| label(name,120)))
            && valid_roster(&self.academy, 64, |m| m.name.as_str(), |m| m.role.is_none())
            && self.academy_notice.as_ref().is_none_or(|notice| {
                self.game_locale == Some(VSRO_LOCALE) && notice.valid()
                    && self.academy.as_ref().is_some_and(|rows| rows.iter().any(|m| m.name == reporter))
            })
            && self.players.as_ref().is_none_or(Players::valid)
            && valid_taxi(&self.taxi)
    }

    fn derive_guild_roles(&mut self, own_guild: &str) {
        if self.has_guild_ranks() {
            return;
        }
        let master = self.guild_union.as_deref()
            .and_then(|guilds| guilds.iter().find(|guild| guild.name == own_guild))
            .and_then(|guild| guild.master.as_deref());
        let (Some(master), Some(members)) = (master, self.guild.as_mut()) else { return; };
        if members.iter().any(|member| member.name == master) {
            for member in members {
                member.role = Some(if member.name == master { GuildRole::Master } else { GuildRole::Member });
            }
        }
    }

    fn derive_native_roles(&mut self, has_guild: bool) {
        if self.game_locale.take() == Some(VSRO_LOCALE) {
            if let Some(members) = self.guild.as_mut().filter(|_| has_guild) {
                for member in members {
                    member.authorities = member.authority.map(GuildAuthorities::from_vsro);
                    member.role = member.member_class.and_then(GuildRole::from_vsro);
                }
            }
            if let Some(members) = self.academy.as_mut() {
                for member in members {
                    member.role = member.member_type.and_then(AcademyRole::from_vsro);
                }
            }
        }
    }
}

fn valid_roster<T>(
    rows: &Option<Vec<T>>, limit: usize, name: impl Fn(&T) -> &str, fields: impl Fn(&T) -> bool,
) -> bool {
    let mut names = HashSet::new();
    rows.as_ref().is_none_or(|rows| rows.len() <= limit && rows.iter().all(|row| {
        label(name(row),120) && names.insert(name(row).to_lowercase()) && fields(row)
    }))
}

pub(crate) fn valid_party_members(rows: &Option<Vec<PartyMember>>) -> bool {
    valid_roster(rows, 32, |m| m.name.as_str(), |m| {
        let has_region = m.position.as_ref().and_then(|p| p.region).is_some_and(|region| region > 0);
        m.guild.as_deref().is_none_or(|guild| label(guild,120))
            && m.hp.is_none_or(|hp| hp <= 10) && m.mp.is_none_or(|mp| mp <= 10)
            && m.position.as_ref().is_none_or(|p| m.nearby == Some(true)
                && p.estimated.is_none() && p.x.abs() <= 1_000_000.0 && p.y.abs() <= 1_000_000.0)
            && m.zone.as_deref().is_none_or(|zone| has_region && label(zone, 120))
            && m.distance.is_none_or(|distance| has_region && (0.0..=3_000_000.0).contains(&distance))
    })
}

pub(crate) fn valid_session(value: &str) -> bool {
    value.len() == 32 && value.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub(crate) fn bind_report(
    db: &Connection, character: i64, installation: i64, account: Option<i64>, guild: Option<&str>, session: Option<&str>,
) -> Result<()> {
    if let Some(session) = session.filter(|s| valid_session(s)) {
        db.execute(
            "INSERT INTO social_frames(character,installation,account,session,guild) VALUES(?1,?2,?3,?4,?5)
             ON CONFLICT(character) DO UPDATE SET installation=excluded.installation,account=excluded.account,
               session=excluded.session,guild=excluded.guild,at=NULL,received=NULL,observations=NULL
             WHERE social_frames.installation!=excluded.installation OR social_frames.account IS NOT excluded.account
                OR social_frames.session!=excluded.session OR social_frames.guild IS NOT excluded.guild",
            params![character,installation,account,session,guild],
        )?;
    } else {
        db.execute("DELETE FROM social_frames WHERE character=?1", [character])?;
    }
    Ok(())
}

#[derive(Deserialize)]
pub struct Frame {
    #[serde(flatten)]
    target: ReportTarget,
    game_session: String,
    observations: Observations,
}

pub async fn ingest(State(app): State<App>, headers: HeaderMap, Json(frame): Json<Frame>) -> Result<StatusCode> {
    let hash = installation_hash(&headers)?;
    if !valid_session(&frame.game_session) || !frame.observations.valid(&frame.target.name) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid social observations."));
    }
    let (character, changed) = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (character, installation, account) = frame.target.resolve(&tx, &hash)?;
        let mut scope = tx.prepare("SELECT 1 FROM social_frames WHERE character=?1 AND installation=?2 AND account IS ?3
            AND session=?4 AND (NOT ?5 OR guild IS NOT NULL)")?;
        if !scope.exists(params![character,installation,account,frame.game_session,frame.observations.has_guild_ranks()])? {
            return Err(ApiError(StatusCode::CONFLICT, "Social observations do not match the accepted game session."));
        }
        drop(scope);
        let changed = tx.execute(
            "UPDATE social_frames SET at=?2,received=unixepoch(),observations=?3 WHERE character=?1 AND (at IS NULL OR at<?2)",
            params![character,frame.target.at,json!(frame.observations).to_string()],
        )?;
        tx.commit()?;
        Ok((character, changed))
    }).await?;
    if changed != 0 {
        let _ = app.view_changes.send(crate::live::Change::Social(character));
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct Selection {
    #[serde(default)]
    taxi_only: bool,
}

pub async fn get(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap,
    Query(selection): Query<Selection>,
) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    let measurements = app.live_measurements.clone();
    app.db(move |db| {
        let tx = db.transaction()?;
        read_snapshot(&tx, viewer, id, selection.taxi_only.then_some(measurements.as_ref())).map(Json)
    }).await
}

pub(crate) fn snapshot(db: &Connection, viewer: i64, id: i64) -> Result<Value> {
    read_snapshot(db, viewer, id, None)
}

pub(crate) fn taxi_snapshot(db: &Connection, measurements: &Measurements, viewer: i64, id: i64) -> Result<Value> {
    read_snapshot(db, viewer, id, Some(measurements))
}

fn read_snapshot(db: &Connection, viewer: i64, id: i64, taxi: Option<&Measurements>) -> Result<Value> {
    let (at, fresh, raw, active, received_at, now, guild):
        (Option<i64>, bool, Option<String>, bool, Option<i64>, i64, Option<String>) = db.query_row(
        &format!("SELECT f.at,coalesce(f.received>=unixepoch()-90 AND unixepoch(c.received_at)>=unixepoch()-90,0),
            CASE WHEN ?3 THEN json_extract(f.observations,'$.taxi') ELSE f.observations END,
            EXISTS(SELECT 1 FROM sroster_installation i WHERE i.id=c.installation_id AND i.revoked_at IS NULL),
            f.received,unixepoch(),f.guild
         FROM sroster_character c LEFT JOIN social_frames f ON f.character=c.id
            AND f.installation=c.installation_id AND f.account IS c.account_id
         WHERE c.id=?2 AND {VISIBLE}"),
        params![viewer,id,taxi.is_some()], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?)),
    )?;
    if let Some(measurements) = taxi {
        if let Some((observed_at, received_at, sample)) = measurements.current_taxi(db, id)? {
            return Ok(json!({"at":observed_at,"received_at":received_at,"now":now,"fresh":true,
                "taxi_live":true,"observations":{"taxi":sample.rows}}));
        }
        let rows = raw.filter(|_| active).map(|value| serde_json::from_str::<Vec<TaxiPassenger>>(&value)).transpose()
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Social observations unavailable."))?;
        let observations = at.map(|_| json!({"taxi":rows}));
        return Ok(json!({"at":at,"received_at":received_at,"now":now,"fresh":fresh,"observations":observations}));
    }
    let mut observations = raw.map(|value| serde_json::from_str::<Observations>(&value)).transpose()
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Social observations unavailable."))?;
    if let Some(frame) = observations.as_mut() {
        frame.derive_native_roles(guild.is_some());
        if let Some(guild) = guild {
            frame.derive_guild_roles(&guild);
        }
        if !active {
            frame.players = None;
            frame.taxi = None;
        }
    }
    Ok(json!({"at":at,"received_at":received_at,"now":now,"fresh":fresh,"observations":observations}))
}

#[cfg(test)]
mod tests;
