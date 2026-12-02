use std::collections::HashSet;

use axum::{Json, extract::{Path, Query, State}, http::{HeaderMap, StatusCode}};
use rusqlite::{Connection, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    auth,
    db::{ApiError, App, Result},
    live_measurements::Measurements,
    roster::{ONLINE_SECONDS, VISIBLE},
    telemetry::{ReportTarget, installation_hash, label},
};

pub(crate) const VSRO_LOCALE: u8 = 22;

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
    remote_region: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    zone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    distance: Option<f64>,
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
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

#[derive(Clone, Deserialize, PartialEq, Serialize)]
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

#[derive(Clone, Deserialize, PartialEq, Serialize)]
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

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct UnionGuild {
    name: String,
    level: Option<u8>,
    count: Option<u16>,
    master: Option<String>,
}

#[derive(Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct GuildFrame {
    name: Option<String>,
    observations: Option<GuildObservations>,
}

impl GuildFrame {
    pub(crate) fn valid(&self, reporter: &str) -> bool {
        if self.name.as_deref().is_some_and(|name| !label(name, 120)) {
            return false;
        }
        let Some(observations) = &self.observations else { return true; };
        observations.game_locale != Some(0)
            && valid_guild(&observations.guild, &observations.guild_union, observations.game_locale, reporter)
            && match &self.name {
                Some(name) => observations.guild.as_ref().is_none_or(|rows| rows.iter().any(|member| member.name == reporter))
                    && observations.guild_union.as_ref().is_none_or(|rows| {
                        rows.is_empty() || rows.iter().any(|union| union.name == *name)
                    }),
                None => observations.guild.as_ref().is_some_and(Vec::is_empty)
                    && observations.guild_union.as_ref().is_some_and(Vec::is_empty),
            }
    }

    pub(crate) fn bind(mut self, guild: Option<&str>) -> Self {
        if self.name.as_deref() != guild {
            self.observations = None;
        }
        self
    }
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct GuildObservations {
    #[serde(skip_serializing)]
    game_locale: Option<u8>,
    guild: Option<Vec<GuildMember>>,
    guild_union: Option<Vec<UnionGuild>>,
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct AcademyMember {
    name: String,
    level: Option<u8>,
    online: Option<bool>,
    member_type: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    role: Option<AcademyRole>,
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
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

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct AcademyNotice {
    title: String,
    body: String,
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AcademyFrame {
    #[serde(skip_serializing)]
    game_locale: Option<u8>,
    academy: Option<Vec<AcademyMember>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    academy_notice: Option<AcademyNotice>,
}

impl AcademyFrame {
    pub(crate) fn valid(&self, reporter: &str) -> bool {
        self.game_locale != Some(0)
            && valid_academy(&self.academy, self.academy_notice.as_ref(), self.game_locale, reporter)
            && self.academy.as_ref().is_none_or(|rows| rows.is_empty() || has_academy_member(rows, reporter))
    }

    fn project(mut self) -> Self {
        project_academy(&mut self.academy, self.game_locale);
        self
    }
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

#[derive(Clone, Copy, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum PlayerSource { Nearby, Party, Spawns }

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct PlayerGear {
    name: String,
    model: Option<u32>,
    level: Option<u8>,
    degree: Option<u8>,
    plus: Option<u8>,
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct NearbyPlayer {
    name: String,
    guild: Option<String>,
    level: Option<u8>,
    position: Option<Position>,
    gear: Option<Vec<PlayerGear>>,
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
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

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PlayersFrame {
    players: Option<Players>,
}

impl PlayersFrame {
    pub(crate) fn valid(&self, reporter: &str) -> bool {
        let reporter = reporter.to_lowercase();
        self.players.as_ref().is_none_or(|players| {
            players.valid() && players.rows.iter().all(|row| row.name.to_lowercase() != reporter)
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
        has_guild_ranks(&self.guild)
    }

    fn valid(&self, reporter: &str) -> bool {
        self.game_locale != Some(0) && valid_party_members(&self.party)
            && valid_guild(&self.guild, &self.guild_union, self.game_locale, reporter)
            && valid_academy(&self.academy, self.academy_notice.as_ref(), self.game_locale, reporter)
            && self.players.as_ref().is_none_or(Players::valid)
            && valid_taxi(&self.taxi)
    }

    fn derive_roles(&mut self, own_guild: Option<&str>) {
        project_guild(&mut self.guild, &self.guild_union, self.game_locale, own_guild);
        project_academy(&mut self.academy, self.game_locale.take());
    }
}

fn has_academy_member(rows: &[AcademyMember], reporter: &str) -> bool {
    rows.iter().any(|member| member.name == reporter)
}

fn valid_academy(academy: &Option<Vec<AcademyMember>>, notice: Option<&AcademyNotice>, locale: Option<u8>, reporter: &str) -> bool {
    valid_roster(academy, 64, |member| member.name.as_str(), |member| member.role.is_none())
        && notice.is_none_or(|notice| {
            locale == Some(VSRO_LOCALE) && notice.valid()
                && academy.as_ref().is_some_and(|rows| has_academy_member(rows, reporter))
        })
}

fn project_academy(academy: &mut Option<Vec<AcademyMember>>, locale: Option<u8>) {
    if locale == Some(VSRO_LOCALE) && let Some(members) = academy {
        for member in members {
            member.role = member.member_type.and_then(AcademyRole::from_vsro);
        }
    }
}

fn has_guild_ranks(guild: &Option<Vec<GuildMember>>) -> bool {
    guild.as_ref().is_some_and(|rows| rows.iter().any(|member| member.member_class.is_some()))
}

fn valid_guild(guild: &Option<Vec<GuildMember>>, union: &Option<Vec<UnionGuild>>, locale: Option<u8>, reporter: &str) -> bool {
    let valid_ranks = !has_guild_ranks(guild) || locale == Some(VSRO_LOCALE) && guild.as_ref().is_some_and(|rows| {
        rows.iter().all(|member| member.member_class.is_some())
            && rows.iter().any(|member| member.name == reporter)
            && rows.iter().filter(|member| member.member_class == Some(0)).count() == 1
    });
    valid_ranks && valid_roster(guild, 256, |m| m.name.as_str(), |m| {
        m.role.is_none() && m.authorities.is_none() && (m.region.is_none() || m.online == Some(true))
            && m.zone.as_deref().is_none_or(|zone| m.region.is_some_and(|region| region > 0) && label(zone, 120))
    }) && valid_roster(union, 64, |g| g.name.as_str(), |g| g.master.as_deref().is_none_or(|name| label(name,120)))
}

fn project_guild(guild: &mut Option<Vec<GuildMember>>, union: &Option<Vec<UnionGuild>>, locale: Option<u8>, name: Option<&str>) {
    let has_ranks = has_guild_ranks(guild);
    let (Some(name), Some(members)) = (name, guild.as_mut()) else { return; };
    if locale == Some(VSRO_LOCALE) {
        for member in &mut *members {
            member.authorities = member.authority.map(GuildAuthorities::from_vsro);
            member.role = member.member_class.and_then(GuildRole::from_vsro);
        }
    }
    if has_ranks {
        return;
    }
    let master = union.as_deref().and_then(|guilds| guilds.iter().find(|guild| guild.name == name))
        .and_then(|guild| guild.master.as_deref()).filter(|master| members.iter().any(|member| member.name == *master));
    if let Some(master) = master {
        for member in members {
            member.role = Some(if member.name == master { GuildRole::Master } else { GuildRole::Member });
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
            && m.remote_region.is_none_or(|region| region > 0 && m.nearby == Some(false)
                && m.position.is_none() && m.distance.is_none())
            && m.position.as_ref().is_none_or(|p| m.nearby == Some(true)
                && p.estimated.is_none() && p.x.abs() <= 1_000_000.0 && p.y.abs() <= 1_000_000.0)
            && m.zone.as_deref().is_none_or(|zone| (has_region || m.remote_region.is_some()) && label(zone, 120))
            && m.distance.is_none_or(|distance| has_region && (0.0..=3_000_000.0).contains(&distance))
    })
}

pub(crate) fn party_region_locale(rows: &Option<Vec<PartyMember>>) -> Option<u8> {
    rows.as_ref().is_some_and(|rows| rows.iter().any(|row| row.remote_region.is_some())).then_some(VSRO_LOCALE)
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
               session=excluded.session,guild=excluded.guild,at=NULL,received=NULL,observations=NULL,
               game_disconnected_at=CASE WHEN social_frames.installation=excluded.installation
                   AND social_frames.account IS excluded.account AND social_frames.session=excluded.session
                   THEN social_frames.game_disconnected_at END
             WHERE social_frames.installation!=excluded.installation OR social_frames.account IS NOT excluded.account
                OR social_frames.session!=excluded.session OR social_frames.guild IS NOT excluded.guild",
            params![character,installation,account,session,guild],
        )?;
    } else {
        db.execute("DELETE FROM social_frames WHERE character=?1", [character])?;
    }
    Ok(())
}

pub(crate) fn observe_game_disconnect(
    db: &Connection, character: i64, installation: i64, account: Option<i64>, session: &str, at: i64, event_key: &str,
) -> Result<bool> {
    Ok(db.execute(
        "UPDATE social_frames SET game_disconnected_at=?5 WHERE character=?1 AND installation=?2
         AND account IS ?3 AND session=?4 AND game_disconnected_at IS NULL
         AND NOT EXISTS (SELECT 1 FROM character_events WHERE character=?1 AND event_key=?6)",
        params![character, installation, account, session, at, event_key],
    )? != 0)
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
            AND session=?4 AND game_disconnected_at IS NULL AND (NOT ?5 OR guild IS NOT NULL)
            AND (?6 IS NULL OR EXISTS(SELECT 1 FROM sroster_character c WHERE c.id=?1 AND c.latest->>'game_locale'=?6))")?;
        if !scope.exists(params![character,installation,account,frame.game_session,frame.observations.has_guild_ranks(),
            party_region_locale(&frame.observations.party)])? {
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
    party_only: bool,
    #[serde(default)]
    taxi_only: bool,
    #[serde(default)]
    guild_only: bool,
    #[serde(default)]
    academy_only: bool,
    #[serde(default)]
    players_only: bool,
}

#[derive(Clone, Copy)]
enum SocialView<'a> {
    Full,
    Party(&'a Measurements),
    Taxi(&'a Measurements),
    Guild(&'a Measurements),
    Academy(&'a Measurements),
    Players(&'a Measurements),
}

pub async fn get(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap,
    Query(selection): Query<Selection>,
) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    let measurements = app.live_measurements.clone();
    app.db(move |db| {
        let tx = db.transaction()?;
        let mut views = [
            (selection.party_only, SocialView::Party(&measurements)),
            (selection.taxi_only, SocialView::Taxi(&measurements)),
            (selection.guild_only, SocialView::Guild(&measurements)),
            (selection.academy_only, SocialView::Academy(&measurements)),
            (selection.players_only, SocialView::Players(&measurements)),
        ].into_iter().filter_map(|(selected, view)| selected.then_some(view));
        let view = views.next().unwrap_or(SocialView::Full);
        if views.next().is_some() {
            return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid social observation selection."));
        }
        read_snapshot(&tx, viewer, id, view).map(Json)
    }).await
}

pub(crate) fn snapshot(db: &Connection, viewer: i64, id: i64) -> Result<Value> {
    read_snapshot(db, viewer, id, SocialView::Full)
}

pub(crate) fn party_snapshot(db: &Connection, measurements: &Measurements, viewer: i64, id: i64) -> Result<Value> {
    read_snapshot(db, viewer, id, SocialView::Party(measurements))
}

pub(crate) fn taxi_snapshot(db: &Connection, measurements: &Measurements, viewer: i64, id: i64) -> Result<Value> {
    read_snapshot(db, viewer, id, SocialView::Taxi(measurements))
}

pub(crate) fn guild_snapshot(db: &Connection, measurements: &Measurements, viewer: i64, id: i64) -> Result<Value> {
    read_snapshot(db, viewer, id, SocialView::Guild(measurements))
}

pub(crate) fn academy_snapshot(db: &Connection, measurements: &Measurements, viewer: i64, id: i64) -> Result<Value> {
    read_snapshot(db, viewer, id, SocialView::Academy(measurements))
}

pub(crate) fn players_snapshot(db: &Connection, measurements: &Measurements, viewer: i64, id: i64) -> Result<Value> {
    read_snapshot(db, viewer, id, SocialView::Players(measurements))
}

fn read_snapshot(db: &Connection, viewer: i64, id: i64, view: SocialView<'_>) -> Result<Value> {
    let columns = match view {
        SocialView::Party(_) => "json_extract(f.observations,'$.party')",
        SocialView::Taxi(_) => "json_extract(f.observations,'$.taxi')",
        SocialView::Guild(_) => "CASE WHEN f.observations IS NOT NULL THEN json_object(
            'guild',json_extract(f.observations,'$.guild'),'guild_union',json_extract(f.observations,'$.guild_union'),
            'game_locale',json_extract(f.observations,'$.game_locale')) END",
        SocialView::Academy(_) => "CASE WHEN f.observations IS NOT NULL THEN json_object(
            'academy',json_extract(f.observations,'$.academy'),'academy_notice',json_extract(f.observations,'$.academy_notice'),
            'game_locale',json_extract(f.observations,'$.game_locale')) END",
        SocialView::Players(_) => "json_extract(f.observations,'$.players')",
        SocialView::Full => "f.observations",
    };
    let (at, fresh, raw, session_available, received_at, now, guild):
        (Option<i64>, bool, Option<String>, bool, Option<i64>, i64, Option<String>) = db.query_row(
        &format!("SELECT f.at,coalesce(f.received>=unixepoch()-{ONLINE_SECONDS}
            AND unixepoch(c.received_at)>=unixepoch()-{ONLINE_SECONDS},0),{columns},
            f.game_disconnected_at IS NULL
                AND EXISTS(SELECT 1 FROM sroster_installation i WHERE i.id=c.installation_id AND i.revoked_at IS NULL),
            f.received,unixepoch(),f.guild
         FROM sroster_character c LEFT JOIN social_frames f ON f.character=c.id
            AND f.installation=c.installation_id AND f.account IS c.account_id
         WHERE c.id=?2 AND {VISIBLE}"),
        params![viewer,id], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?)),
    )?;
    let fresh = fresh && session_available;
    if let SocialView::Party(measurements) = view {
        if let Some((observed_at, received_at, rows)) = measurements.current_party_members(db, id)? {
            return Ok(json!({"at":observed_at,"received_at":received_at,"now":now,"fresh":true,
                "party_live":true,"observations":{"party":rows}}));
        }
        let rows = raw.map(|value| serde_json::from_str::<Vec<PartyMember>>(&value)).transpose()
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Social observations unavailable."))?;
        let observations = at.map(|_| json!({"party":rows}));
        return Ok(json!({"at":at,"received_at":received_at,"now":now,"fresh":fresh,"observations":observations}));
    }
    if let SocialView::Taxi(measurements) = view {
        if let Some((observed_at, received_at, sample)) = measurements.current_taxi(db, id)? {
            return Ok(json!({"at":observed_at,"received_at":received_at,"now":now,"fresh":true,
                "taxi_live":true,"observations":{"taxi":sample.rows}}));
        }
        let rows = raw.filter(|_| session_available).map(|value| serde_json::from_str::<Vec<TaxiPassenger>>(&value)).transpose()
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Social observations unavailable."))?;
        let observations = at.map(|_| json!({"taxi":rows}));
        return Ok(json!({"at":at,"received_at":received_at,"now":now,"fresh":fresh,"observations":observations}));
    }
    if let SocialView::Guild(measurements) = view {
        if let Some((observed_at, received_at, sample)) = measurements.current_guild(db, id)? {
            let matching = sample.name == guild;
            let observations = sample.bind(guild.as_deref()).observations
                .map(|observations| project_guild_frame(observations, guild.as_deref()));
            return Ok(json!({"at":observed_at,"received_at":received_at,"now":now,"fresh":matching,
                "guild_live":true,"guild_name":guild.filter(|_| matching),"observations":observations}));
        }
        let observations = raw.map(|value| serde_json::from_str::<GuildObservations>(&value)).transpose()
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Social observations unavailable."))?
            .map(|observations| project_guild_frame(observations, guild.as_deref()));
        return Ok(json!({"at":at,"received_at":received_at,"now":now,"fresh":fresh,
            "guild_name":guild,"observations":observations}));
    }
    if let SocialView::Academy(measurements) = view {
        if let Some((observed_at, received_at, sample)) = measurements.current_academy(db, id)? {
            return Ok(json!({"at":observed_at,"received_at":received_at,"now":now,"fresh":true,
                "academy_live":true,"observations":sample.project()}));
        }
        let observations = raw.map(|value| serde_json::from_str::<AcademyFrame>(&value)).transpose()
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Social observations unavailable."))?
            .map(AcademyFrame::project);
        return Ok(json!({"at":at,"received_at":received_at,"now":now,"fresh":fresh,"observations":observations}));
    }
    if let SocialView::Players(measurements) = view {
        if let Some((observed_at, received_at, sample)) = measurements.current_players(db, id)? {
            return Ok(json!({"at":observed_at,"received_at":received_at,"now":now,"fresh":true,
                "players_live":true,"observations":sample}));
        }
        let players = raw.filter(|_| session_available).map(|value| serde_json::from_str::<Players>(&value)).transpose()
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Social observations unavailable."))?;
        let observations = at.map(|_| PlayersFrame { players });
        return Ok(json!({"at":at,"received_at":received_at,"now":now,"fresh":fresh,"observations":observations}));
    }
    let mut observations = raw.map(|value| serde_json::from_str::<Observations>(&value)).transpose()
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Social observations unavailable."))?;
    if let Some(frame) = observations.as_mut() {
        frame.derive_roles(guild.as_deref());
        if !session_available {
            frame.players = None;
            frame.taxi = None;
        }
    }
    Ok(json!({"at":at,"received_at":received_at,"now":now,"fresh":fresh,"observations":observations}))
}

fn project_guild_frame(mut frame: GuildObservations, guild: Option<&str>) -> GuildObservations {
    project_guild(&mut frame.guild, &frame.guild_union, frame.game_locale, guild);
    frame
}

#[cfg(test)]
mod tests;
