use std::collections::{BTreeMap, HashSet};
use std::num::NonZeroU32;

use axum::{Json, extract::{Path, Query, State}, http::{HeaderMap, StatusCode}};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    auth,
    commands::mastery::AutoMastery,
    db::{ApiError, App, Result},
    live_measurements::{MAX_AGE, Measurements, TownShopsReading},
    roster::{GAME_DISCONNECTED_AT, INSTALLATION_ACTIVE, ONLINE_SECONDS, VISIBLE},
    telemetry::label,
};

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct QuestNpc {
    model: NonZeroU32,
    name: Option<String>,
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct QuestObjective {
    id: u32,
    code: Option<String>,
    notice: Option<String>,
    progress: Option<u32>,
    completed: Option<bool>,
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Quest {
    pub(crate) id: NonZeroU32,
    name: String,
    pub(crate) code: Option<String>,
    npcs: Vec<QuestNpc>,
    objectives_completed: Option<bool>,
    completed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    objectives: Option<Vec<QuestObjective>>,
}

#[derive(Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct QuestFrame {
    rows: Option<Vec<Quest>>,
}

impl QuestFrame {
    pub(crate) fn valid(&self) -> bool {
        valid_quests(self.rows.as_deref())
    }
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum PetKind { Attack, Wolf, Horse, Transport, Pick, Fellow, Unknown }

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct Pet {
    kind: PetKind,
    name: Option<String>,
    code: Option<String>,
    model: Option<NonZeroU32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    model_name: Option<String>,
    hp: Option<u32>,
    hp_max: Option<NonZeroU32>,
    level: Option<u8>,
    mounted: Option<bool>,
}

#[derive(Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct PetFrame {
    rows: Option<Vec<Pet>>,
}

impl PetFrame {
    pub(crate) fn valid(&self) -> bool {
        valid_pets(self.rows.as_deref())
    }

    pub(crate) fn attach_model_names(&mut self, value: Option<&Value>) {
        if let Some(rows) = self.rows.as_mut() {
            attach_pet_model_names(rows, value);
        }
    }

    pub(crate) fn job_transport_present(&self) -> Option<bool> {
        self.rows.as_deref().and_then(transport_present)
    }
}

fn valid_pets(rows: Option<&[Pet]>) -> bool {
    rows.is_none_or(|rows| rows.len() <= 16 && rows.iter().all(|pet| {
        // Publisher rows carry the instance observations. Model labels are attached separately.
        optional_label(&pet.name) && optional_label(&pet.code) && pet.model_name.is_none() && pet.level != Some(0)
            && pet.hp.zip(pet.hp_max).is_none_or(|(hp, max)| hp <= max.get())
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PetModelName {
    model: NonZeroU32,
    code: String,
    name: String,
}

fn attach_pet_model_names(pets: &mut [Pet], value: Option<&Value>) {
    let Some(names) = value.filter(|value| value.as_array().is_some_and(|rows| rows.len() <= 16))
        .and_then(|value| serde_json::from_value::<Vec<PetModelName>>(value.clone()).ok()) else { return; };
    let mut labels = BTreeMap::new();
    for row in &names {
        if !label(&row.code, 120) || !label(&row.name, 120) || row.name == row.code
            || labels.insert((row.model, row.code.as_str()), row.name.as_str()).is_some() {
            return;
        }
    }
    for pet in pets {
        pet.model_name = pet.model.zip(pet.code.as_deref())
            .and_then(|key| labels.get(&key).map(|name| (*name).to_owned()));
    }
}

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    quests: Option<Vec<Quest>>,
    pets: Option<Vec<Pet>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mastery: Option<Mastery>,
    #[serde(skip_serializing_if = "Option::is_none")]
    town_shops: Option<TownShops>,
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TownShops {
    shops: Vec<NpcShop>,
    limited: bool,
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct NpcShop {
    model: NonZeroU32,
    name: String,
    items: Vec<NpcGood>,
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct NpcGood {
    page: u16,
    slot: u16,
    model: NonZeroU32,
    name: String,
}

#[derive(Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct TownShopsFrame {
    pub(crate) rows: Option<TownShops>,
}

impl TownShopsFrame {
    pub(crate) fn valid(&self, has_position: bool) -> bool {
        self.rows.as_ref().is_none_or(|rows| has_position && rows.valid())
    }
}

impl TownShops {
    fn valid(&self) -> bool {
        let mut models = HashSet::new();
        self.shops.len() <= 8
            && self.shops.iter().map(|shop| shop.items.len()).sum::<usize>() <= 96
            && self.shops.iter().all(|shop| {
                let mut positions = HashSet::new();
                models.insert(shop.model) && label(&shop.name, 120) && !shop.items.is_empty()
                    && shop.items.iter().all(|item| {
                        positions.insert((item.page, item.slot)) && label(&item.name, 120)
                    })
            })
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Discipline {
    id: NonZeroU32,
    name: String,
    level: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    category: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct LearnedSkill {
    id: NonZeroU32,
    name: String,
    mastery: Option<NonZeroU32>,
    level: Option<u8>,
    active: Option<bool>,
    can_cast: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    book: Option<NonZeroU32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    skill_groups: Vec<SkillGroup>,
    #[serde(skip_serializing_if = "Option::is_none")]
    party_buff_key: Option<String>,
}

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SkillGroup { Attack, Buff, Healing, Resurrect, Imbue }

#[derive(Serialize)]
pub(crate) struct SkillOption {
    pub name: String,
    level: Option<u8>,
    groups: std::collections::BTreeSet<SkillGroup>,
    normal_only: bool,
}

impl SkillOption {
    pub fn allows(&self, group: SkillGroup) -> bool {
        if self.normal_only || matches!(group, SkillGroup::Resurrect | SkillGroup::Imbue) {
            self.groups.contains(&group)
        } else { true }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct SkillBook {
    id: NonZeroU32,
    mastery: NonZeroU32,
    series: Option<u16>,
    name: String,
    required_level: u8,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Mastery {
    profile: Option<String>,
    disciplines: Option<Vec<Discipline>>,
    skills: Option<Vec<LearnedSkill>>,
    #[serde(default, skip_serializing_if = "is_false")]
    skill_groups_available: bool,
    catalog: Option<Vec<SkillBook>>,
    auto: Option<AutoMastery>,
    edit_revision: Option<String>,
}

fn is_false(value: &bool) -> bool {
    !*value
}

impl Mastery {
    fn valid(&self) -> bool {
        let mut disciplines = HashSet::new();
        let mut learned = HashSet::new();
        let mut books = HashSet::new();
        self.profile.as_deref().is_none_or(crate::telemetry::profile_name)
            && self.disciplines.as_ref().is_none_or(|rows| rows.len() <= 32 && rows.iter().all(|row| {
                disciplines.insert(row.id) && label(&row.name, 120) && optional_label(&row.category)
            }))
            && self.skills.as_ref().is_none_or(|rows| rows.len() <= 512 && rows.iter().all(|row| {
                learned.insert(row.id) && label(&row.name, 120) && (row.book.is_none() || row.mastery.is_some())
                    && row.skill_groups.len() <= 5
                    && (row.skill_groups.is_empty() || row.mastery.is_some()
                        || row.id.get() == 1 && row.skill_groups == [SkillGroup::Attack])
                    && row.party_buff_key.as_deref().is_none_or(|key| row.mastery.is_some() && label(key, 120))
            }))
            && (!self.skill_groups_available || self.skills.is_some())
            && self.catalog.as_ref().is_none_or(|rows| rows.len() <= 768 && rows.iter().all(|row| {
                books.insert((row.mastery, row.id)) && label(&row.name, 120) && row.required_level > 0
            }))
            && self.auto.as_ref().is_none_or(|value| value.valid(false))
            && self.edit_revision.as_deref().is_none_or(|value| {
                self.profile.is_some() && self.auto.is_some() && crate::telemetry::hex_revision(value)
            })
    }
}

fn optional_label(value: &Option<String>) -> bool {
    value.as_deref().is_none_or(|name| label(name, 120))
}

fn valid_quests(rows: Option<&[Quest]>) -> bool {
    let mut quests = HashSet::new();
    rows.is_none_or(|rows| rows.len() <= 128 && rows.iter().all(|quest| {
        let mut npcs = HashSet::new();
        quests.insert(quest.id) && label(&quest.name, 200) && optional_label(&quest.code)
            && quest.npcs.len() <= 16 && quest.npcs.iter().all(|npc| {
                npcs.insert(npc.model) && optional_label(&npc.name)
            })
            && quest.objectives.as_ref().is_none_or(|rows| {
                let mut keys = HashSet::new();
                rows.len() <= 16 && rows.iter().all(|objective| {
                    keys.insert((objective.id, objective.code.as_deref())) && optional_label(&objective.code)
                        && objective.notice.as_deref().is_none_or(|notice| label(notice, 300))
                })
            })
    }))
}

impl Observation {
    fn valid(&self) -> bool {
        valid_quests(self.quests.as_deref()) && valid_pets(self.pets.as_deref())
            && self.mastery.as_ref().is_none_or(Mastery::valid)
            && self.town_shops.as_ref().is_none_or(TownShops::valid)
    }
}

// Activity describes the same game as the accepted character report. Clearing
// it on omission also covers older publishers and a change of native account.
pub(crate) fn save(db: &Connection, character: i64, at: i64, value: Option<&Value>, model_names: Option<&Value>) -> Result<()> {
    let snapshot = value.and_then(|raw| serde_json::from_value::<Observation>(raw.clone()).ok());
    if let Some(mut snapshot) = snapshot.filter(Observation::valid) {
        if let Some(pets) = snapshot.pets.as_mut() {
            attach_pet_model_names(pets, model_names);
        }
        // Objective counters belong to the leased native read and expire with it.
        for quest in snapshot.quests.iter_mut().flatten() {
            quest.objectives = None;
        }
        db.execute(
            "INSERT INTO activity_frames(character,at,observations) VALUES(?1,?2,?3)
             ON CONFLICT(character) DO UPDATE SET at=excluded.at,observations=excluded.observations",
            params![character, at, json!(snapshot).to_string()],
        )?;
    } else {
        db.execute("DELETE FROM activity_frames WHERE character=?1", [character])?;
    }
    Ok(())
}

fn current_activity(db: &Connection, character: i64) -> Result<Option<Observation>> {
    let raw: Option<String> = db.query_row("SELECT f.observations FROM activity_frames f JOIN sroster_character c
        ON c.id=f.character AND c.reported_at=f.at WHERE c.id=?1", [character], |row| row.get(0)).optional()?;
    raw.as_deref().map(serde_json::from_str::<Observation>).transpose()
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Character activity unavailable."))
}

// Callers must authorize this character in the same database snapshot.
pub(crate) fn active_quests(db: &Connection, measurements: &Measurements, character: i64) -> Result<Option<Vec<Quest>>> {
    if let Some((_, frame)) = measurements.current_quests(db, character)? {
        return Ok(frame.rows);
    }
    Ok(current_activity(db, character)?.and_then(|frame| frame.quests))
}

fn current_mastery(db: &Connection, character: i64) -> Result<Option<Mastery>> {
    Ok(current_activity(db, character)?.and_then(|frame| frame.mastery))
}

pub(crate) fn job_transport_present(db: &Connection, character: i64) -> Result<Option<bool>> {
    Ok(current_activity(db, character)?.and_then(|frame| frame.pets.as_deref().and_then(transport_present)))
}

fn transport_present(pets: &[Pet]) -> Option<bool> {
    pet_kind_present(pets, &[PetKind::Transport])
}

fn pet_kind_present(pets: &[Pet], kinds: &[PetKind]) -> Option<bool> {
    if pets.iter().any(|pet| kinds.contains(&pet.kind)) {
        Some(true)
    } else if pets.iter().any(|pet| matches!(pet.kind, PetKind::Unknown)) {
        None
    } else {
        Some(false)
    }
}

#[derive(Serialize)]
struct PetPresence {
    attack: Option<bool>,
    transport: Option<bool>,
    pickup: Option<bool>,
    fellow: Option<bool>,
    unknown: Option<bool>,
}

impl PetPresence {
    fn observed(pets: Option<&[Pet]>) -> Self {
        let present = |kinds: &[PetKind]| pets.and_then(|pets| pet_kind_present(pets, kinds));
        Self {
            attack: present(&[PetKind::Attack, PetKind::Wolf]),
            transport: present(&[PetKind::Horse, PetKind::Transport]),
            pickup: present(&[PetKind::Pick]),
            fellow: present(&[PetKind::Fellow]),
            unknown: present(&[PetKind::Unknown]),
        }
    }
}

pub(crate) fn learned_cast_skills(db: &Connection, character: i64, profile: &str, group: Option<SkillGroup>)
    -> Result<Option<BTreeMap<String, Option<u8>>>>
{
    let mut skills = BTreeMap::new();
    let Some(observed) = current_mastery(db, character)?.filter(|frame| {
        frame.profile.as_deref() == Some(profile) && (group.is_none() || frame.skill_groups_available)
    }).and_then(|frame| frame.skills) else {
        return Ok(None);
    };
    for skill in observed.into_iter().filter(|skill| {
        skill.mastery.is_some() && group.is_none_or(|group| skill.skill_groups.contains(&group))
    }) {
        skills.entry(skill.name).and_modify(|level| *level = std::cmp::max(*level, skill.level)).or_insert(skill.level);
    }
    Ok(Some(skills))
}

pub(crate) struct CombatSkillChoices {
    pub options: Vec<SkillOption>,
    pub groups_available: bool,
}

pub(crate) fn combat_skill_choices(db: &Connection, character: i64, profile: &str) -> Result<Option<CombatSkillChoices>> {
    let Some(frame) = current_mastery(db, character)?.filter(|frame| frame.profile.as_deref() == Some(profile)) else {
        return Ok(None);
    };
    let Some(observed) = frame.skills else { return Ok(None) };
    let mut options = BTreeMap::new();
    for row in observed {
        if row.mastery.is_none() && row.skill_groups != [SkillGroup::Attack] {
            continue;
        }
        let option = options.entry(row.name.clone()).or_insert_with(|| SkillOption {
            name: row.name, level: row.level, groups: Default::default(), normal_only: row.mastery.is_none(),
        });
        option.level = std::cmp::max(option.level, row.level);
        option.groups.extend(row.skill_groups);
        option.normal_only &= row.mastery.is_none();
    }
    Ok(Some(CombatSkillChoices { options: options.into_values().collect(), groups_available: frame.skill_groups_available }))
}

#[derive(Serialize)]
pub(crate) struct PartyBuffRank {
    id: NonZeroU32,
    name: String,
    level: Option<u8>,
}

pub(crate) fn party_buff_ranks(db: &Connection, character: i64, profile: &str, saved: &serde_json::Map<String, Value>)
    -> Result<Option<BTreeMap<String, Vec<PartyBuffRank>>>>
{
    let Some(skills) = current_mastery(db, character)?.filter(|frame| frame.profile.as_deref() == Some(profile))
        .and_then(|frame| frame.skills) else {
        return Ok(None);
    };
    let mut ranks = BTreeMap::<String, Vec<PartyBuffRank>>::new();
    for skill in skills.into_iter().filter(|skill| skill.mastery.is_some()) {
        let key = skill.party_buff_key.as_deref().filter(|key| saved.contains_key(*key)).unwrap_or(skill.name.trim());
        if saved.contains_key(key) {
            ranks.entry(key.to_owned()).or_default().push(PartyBuffRank {
                id: skill.id, name: skill.name, level: skill.level,
            });
        }
    }
    Ok(Some(ranks))
}

pub(crate) fn matches_mastery_edit(db: &Connection, character: i64, profile: &str, revision: &str,
    desired: &AutoMastery,
) -> Result<bool> {
    let Some(snapshot) = current_mastery(db, character)? else { return Ok(false) };
    let Some(current) = snapshot.auto else { return Ok(false) };
    if snapshot.profile.as_deref() != Some(profile) || snapshot.edit_revision.as_deref() != Some(revision) || &current == desired {
        return Ok(false);
    }
    let known_masteries: HashSet<&str> = current.masteries.iter().map(String::as_str)
        .chain(snapshot.disciplines.iter().flatten().map(|row| row.name.as_str())).collect();
    let known_skills: HashSet<&str> = current.skills.iter().map(String::as_str)
        .chain(snapshot.skills.iter().flatten().map(|row| row.name.as_str()))
        .chain(snapshot.catalog.iter().flatten().map(|row| row.name.as_str())).collect();
    Ok(desired.masteries.iter().all(|name| known_masteries.contains(name.as_str()))
        && desired.skills.iter().all(|name| known_skills.contains(name.as_str())))
}

#[derive(Deserialize)]
pub struct Selection {
    #[serde(default)]
    pets_only: bool,
    #[serde(default)]
    quests_only: bool,
    #[serde(default)]
    mastery_only: bool,
    #[serde(default)]
    town_shops_only: bool,
}

#[derive(Clone, Copy)]
pub(crate) enum Focus {
    All,
    Pets,
    Quests,
    Mastery,
    TownShops,
}

pub async fn get(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap,
    Query(selection): Query<Selection>,
) -> Result<Json<Value>> {
    let user = auth::user(&app, &headers).await?;
    let focus = match (selection.pets_only, selection.quests_only, selection.mastery_only, selection.town_shops_only) {
        (true, false, false, false) => Focus::Pets,
        (false, true, false, false) => Focus::Quests,
        (false, false, true, false) => Focus::Mastery,
        (false, false, false, true) => Focus::TownShops,
        (false, false, false, false) => Focus::All,
        _ => return Err(ApiError(StatusCode::BAD_REQUEST, "Choose one character activity view.")),
    };
    let measurements = app.live_measurements.clone();
    app.db(move |db| {
        let tx = db.transaction()?;
        snapshot(&tx, &measurements, user.id, id, focus).map(Json)
    }).await
}

pub(crate) fn snapshot(db: &Connection, measurements: &Measurements, viewer: i64, id: i64, focus: Focus) -> Result<Value> {
    let pets_only = matches!(focus, Focus::Pets);
    let quests_only = matches!(focus, Focus::Quests);
    let mastery_only = matches!(focus, Focus::Mastery);
    let town_shops_only = matches!(focus, Focus::TownShops);
    let (mut at, received_at, raw, live_shops, publisher_connected, game_locale):
        (Option<i64>, Option<i64>, Option<String>, bool, bool, Option<i64>) = db.query_row(
        &format!("SELECT f.at,unixepoch(c.received_at),
            CASE WHEN ?3 AND f.at IS NOT NULL THEN json_object('quests',NULL,'pets',json_extract(f.observations,'$.pets'))
                 WHEN ?4 AND f.at IS NOT NULL THEN json_object('quests',json_extract(f.observations,'$.quests'),'pets',NULL)
                 WHEN ?5 AND f.at IS NOT NULL THEN json_object('quests',NULL,'pets',NULL,'mastery',json_extract(f.observations,'$.mastery'))
                 WHEN ?6 AND f.at IS NOT NULL THEN json_object('quests',NULL,'pets',NULL,'town_shops',json_extract(f.observations,'$.town_shops'))
                ELSE f.observations END, coalesce(c.latest->>'town_shops_live'=1,0),
                {INSTALLATION_ACTIVE} AND {GAME_DISCONNECTED_AT} IS NULL,c.latest->>'game_locale'
         FROM sroster_character c LEFT JOIN activity_frames f ON f.character=c.id AND f.at=c.reported_at
         WHERE c.id=?2 AND {VISIBLE}"), params![viewer, id, pets_only, quests_only, mastery_only, town_shops_only],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?)),
    )?;
    let report_age = received_at.map(|at| chrono::Utc::now().timestamp().saturating_sub(at));
    let report_fresh = at.is_some() && report_age.is_some_and(|age| age <= ONLINE_SECONDS);
    let mut fresh = report_fresh && publisher_connected;
    let mut observations = raw.map(|raw| serde_json::from_str::<Observation>(&raw)).transpose()
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Character activity unavailable."))?;
    let mut pets_live = false;
    let mut quests_live = false;
    if matches!(focus, Focus::All | Focus::Pets) && let Some((observed_at, pets)) = measurements.current_pets(db, id)? {
        observations.get_or_insert_with(Observation::default).pets = pets.rows;
        pets_live = true;
        if pets_only {
            at = Some(observed_at);
            fresh = true;
        }
    }
    if matches!(focus, Focus::All | Focus::Quests) && let Some((observed_at, quests)) = measurements.current_quests(db, id)? {
        observations.get_or_insert_with(Observation::default).quests = quests.rows;
        quests_live = true;
        if quests_only {
            at = Some(observed_at);
            fresh = true;
        }
    }
    let mut town_shops_live = false;
    if town_shops_only || (live_shops && matches!(focus, Focus::All)) {
        let reading = if live_shops { measurements.town_shops(db, id)? } else { TownShopsReading::Pending };
        let use_full_report = report_fresh && publisher_connected
            && (!live_shops || report_age.is_some_and(|age| age <= MAX_AGE.as_secs() as i64));
        match reading {
            TownShopsReading::Observed { at: observed_at, stock } => {
                observations.get_or_insert_with(Observation::default).town_shops = stock;
                town_shops_live = true;
                if town_shops_only {
                    at = Some(observed_at);
                    fresh = true;
                }
            }
            TownShopsReading::Pending if use_full_report => {}
            _ => {
                if let Some(observations) = observations.as_mut() {
                    observations.town_shops = None;
                }
                if town_shops_only {
                    at = None;
                    fresh = false;
                    observations = None;
                }
            }
        }
    }
    let has_searchable_labels = observations.as_ref()
        .is_some_and(|reading| reading.quests.is_some() || reading.mastery.is_some() || reading.town_shops.is_some());
    let pet_presence = matches!(focus, Focus::All | Focus::Pets)
        .then(|| PetPresence::observed(observations.as_ref().and_then(|reading| reading.pets.as_deref())));
    let mut data = json!({"at":at,"fresh":fresh,"observations":observations});
    if let Some(presence) = pet_presence {
        data["pet_presence"] = json!(presence);
    }
    if has_searchable_labels {
        data["search_locale"] = json!(crate::native_labels::search_locale(game_locale));
    }
    if pets_live {
        data["pets_live"] = json!(true);
    }
    if quests_live {
        data["quests_live"] = json!(true);
    }
    if town_shops_live {
        data["town_shops_live"] = json!(true);
    }
    Ok(data)
}

#[cfg(test)]
mod tests;
