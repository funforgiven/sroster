use std::{collections::{BTreeMap, BTreeSet}, sync::LazyLock};

use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::{
    activity::{SkillGroup, combat_skill_choices, learned_cast_skills, party_buff_ranks},
    auth,
    db::{ApiError, App, Result},
    roster::VISIBLE,
    telemetry::{ReportTarget, hex_revision, installation_hash, profile_name},
};

pub(crate) mod conditions;
pub(crate) mod area_map;
pub(crate) mod flowers;
pub(crate) mod lure;
pub(crate) mod restore;
pub(crate) mod standalone;
pub(crate) mod training;

#[derive(Serialize, Deserialize)]
struct Field {
    section: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    group: Option<String>,
    key: String,
    label: String,
    unit: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    skill_group: Option<crate::activity::SkillGroup>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    max: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    choices: Vec<Choice>,
    #[serde(default, skip_serializing_if = "is_false")]
    whole_number: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    bulk_toggle: bool,
}

#[derive(Serialize, Deserialize)]
struct Choice {
    value: String,
    label: String,
    #[serde(default, skip_serializing_if = "is_false")]
    read_only: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    skill_level: Option<u8>,
}

fn is_false(value: &bool) -> bool {
    !*value
}

const PARTY_DISTRIBUTION: &str = "party.distribution";
const BOTH_SHARED: &str = "exp_share_items_share";
const VSRO_LOCALE: i64 = 22;

static PROTECTION: LazyLock<Vec<Field>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("protection-fields.json"))
        .expect("valid protection field catalog")
});
static ATTACK: LazyLock<Vec<Field>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("attack-fields.json")).expect("valid attack field catalog")
});
static TOWN: LazyLock<Vec<Field>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("town-fields.json")).expect("valid town field catalog")
});
static PICK_FILTER: LazyLock<Vec<Field>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("pick-filter-fields.json")).expect("valid pick filter field catalog")
});
static PARTY: LazyLock<Vec<Field>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("party-fields.json")).expect("valid party field catalog")
});
static TRAINING: LazyLock<Vec<Field>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("training-fields.json")).expect("valid training field catalog")
});
static TRACE: LazyLock<Vec<Field>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("trace-fields.json")).expect("valid trace field catalog")
});
static AUTO_CONFIGURE: LazyLock<Vec<Field>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("auto-configure-fields.json")).expect("valid auto configure field catalog")
});
static BOT_NOTIFICATIONS: LazyLock<Vec<Field>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("bot-notification-fields.json")).expect("valid bot notification field catalog")
});
static PET: LazyLock<Vec<Field>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("pet-fields.json")).expect("valid pet field catalog")
});
static QUEST_OPTIONS: LazyLock<Vec<Field>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("quest-option-fields.json")).expect("valid quest options catalog")
});
static TRADE_OPTIONS: LazyLock<Vec<Field>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("trade-option-fields.json")).expect("valid trade options catalog")
});
static STALL_OPTIONS: LazyLock<Vec<Field>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("stall-option-fields.json")).expect("valid stall options catalog")
});
static EXCHANGE: LazyLock<Vec<Field>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("exchange-fields.json")).expect("valid exchange settings catalog")
});
static ACADEMY: LazyLock<Vec<Field>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("academy-fields.json")).expect("valid academy settings catalog")
});
static GUILD: LazyLock<Vec<Field>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("guild-fields.json")).expect("valid guild settings catalog")
});
const LURE_SKILL: &str = "lure.CastSkillName";
const IMBUE_SKILL: &str = "skills.Imbue";
const BAD_STATUS_SKILL: &str = "skills.Bad Status";
const LURE_MEMBERS: &str = "lure.StopLurePartyMembersNotNearList";
const NEARBY_BUFF_MEMBERS: &str = "skills.StartStopPartyBuffList";
const PARTY_BUFFS: &str = "skills.Party Buffs";
const CAST_SKILL_FIELDS: [(&str, Option<SkillGroup>); 3] =
    [(LURE_SKILL, None), (IMBUE_SKILL, Some(SkillGroup::Imbue)), (BAD_STATUS_SKILL, None)];

struct AttackMembership {
    players: bool,
    skills: bool,
    lure: bool,
    nearby_buffs: bool,
}

impl AttackMembership {
    fn read(row: &rusqlite::Row<'_>, start: usize) -> rusqlite::Result<Self> {
        Ok(Self {
            players: row.get(start)?,
            skills: row.get(start + 1)?,
            lure: row.get(start + 2)?,
            nearby_buffs: row.get(start + 3)?,
        })
    }
}

#[derive(Clone, Copy, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Panel {
    Protection,
    Attack,
    Town,
    PickFilter,
    Party,
    Training,
    Trace,
    AutoConfigure,
    BotNotifications,
    Pet,
    QuestOptions,
    TradeOptions,
    StallOptions,
    Exchange,
    Academy,
    Guild,
}

impl Panel {
    fn fields(self) -> &'static [Field] {
        match self {
            Self::Protection => &PROTECTION,
            Self::Attack => &ATTACK,
            Self::Town => &TOWN,
            Self::PickFilter => &PICK_FILTER,
            Self::Party => &PARTY,
            Self::Training => &TRAINING,
            Self::Trace => &TRACE,
            Self::AutoConfigure => &AUTO_CONFIGURE,
            Self::BotNotifications => &BOT_NOTIFICATIONS,
            Self::Pet => &PET,
            Self::QuestOptions => &QUEST_OPTIONS,
            Self::TradeOptions => &TRADE_OPTIONS,
            Self::StallOptions => &STALL_OPTIONS,
            Self::Exchange => &EXCHANGE,
            Self::Academy => &ACADEMY,
            Self::Guild => &GUILD,
        }
    }

    fn field(self, key: &str) -> Option<&'static Field> {
        self.fields().iter().find(|field| field.key == key)
    }

    fn storage(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Protection => ("protection_frames", "protection_edit_revision", "protection_edit_keys"),
            Self::Attack => ("attack_frames", "attack_edit_revision", "attack_edit_keys"),
            Self::Town => ("town_frames", "town_edit_revision", "town_edit_keys"),
            Self::PickFilter => ("pick_filter_frames", "pick_filter_edit_revision", "pick_filter_edit_keys"),
            Self::Party => ("party_settings_frames", "party_edit_revision", "party_edit_keys"),
            Self::Training => ("training_frames", "training_edit_revision", "training_edit_keys"),
            Self::Trace => ("trace_settings_frames", "trace_edit_revision", "trace_edit_keys"),
            Self::AutoConfigure => ("auto_configure_frames", "auto_configure_edit_revision", "auto_configure_edit_keys"),
            Self::BotNotifications => ("bot_notification_frames", "bot_notifications_edit_revision", "bot_notifications_edit_keys"),
            Self::Pet => ("pet_settings_frames", "pet_edit_revision", "pet_edit_keys"),
            Self::QuestOptions => ("quest_option_frames", "quest_options_edit_revision", "quest_options_edit_keys"),
            Self::TradeOptions => ("trade_option_frames", "trade_options_edit_revision", "trade_options_edit_keys"),
            Self::StallOptions => ("stall_option_frames", "stall_options_edit_revision", "stall_options_edit_keys"),
            Self::Exchange => ("exchange_settings_frames", "exchange_edit_revision", "exchange_edit_keys"),
            Self::Academy => ("academy_settings_frames", "academy_edit_revision", "academy_edit_keys"),
            Self::Guild => ("guild_settings_frames", "guild_edit_revision", "guild_edit_keys"),
        }
    }

    pub(crate) fn for_action(action: &str) -> Option<Self> {
        match action {
            "set_protection" => Some(Self::Protection),
            "set_attack" => Some(Self::Attack),
            "set_town" => Some(Self::Town),
            "set_pick_filter" => Some(Self::PickFilter),
            "set_party" => Some(Self::Party),
            "set_training" => Some(Self::Training),
            "set_trace" => Some(Self::Trace),
            "set_auto_configure" => Some(Self::AutoConfigure),
            "set_bot_notifications" => Some(Self::BotNotifications),
            "set_pet" => Some(Self::Pet),
            "set_quest_options" => Some(Self::QuestOptions),
            "set_trade_options" => Some(Self::TradeOptions),
            "set_stall_options" => Some(Self::StallOptions),
            "set_exchange" => Some(Self::Exchange),
            "set_academy" => Some(Self::Academy),
            "set_guild" => Some(Self::Guild),
            _ => None,
        }
    }

    pub(crate) fn for_export(section: &str) -> Option<Self> {
        match section {
            "protection" => Some(Self::Protection),
            "attack" => Some(Self::Attack),
            "town" => Some(Self::Town),
            "pick_filter" => Some(Self::PickFilter),
            "party_settings" => Some(Self::Party),
            "training_settings" => Some(Self::Training),
            "trace_settings" => Some(Self::Trace),
            "auto_configure" => Some(Self::AutoConfigure),
            "bot_notifications" => Some(Self::BotNotifications),
            "pet_settings" => Some(Self::Pet),
            "quest_options" => Some(Self::QuestOptions),
            "trade_options" => Some(Self::TradeOptions),
            "stall_options" => Some(Self::StallOptions),
            "exchange" => Some(Self::Exchange),
            "academy" => Some(Self::Academy),
            "guild_settings" => Some(Self::Guild),
            _ => None,
        }
    }

    pub(crate) fn advertise(self, input: &Map<String, Value>, out: &mut Map<String, Value>) {
        let (_, revision_key, keys_key) = self.storage();
        if out.get("profile").and_then(Value::as_str).is_some_and(profile_name)
            && let Some(revision) = input.get(revision_key).and_then(Value::as_str).filter(|v| hex_revision(v))
            && let Some(keys) = input.get(keys_key).and_then(Value::as_array)
                .filter(|keys| keys.len() <= self.fields().len().max(128))
        {
            let keys: BTreeSet<_> = keys.iter().filter_map(Value::as_str)
                .filter(|key| self.field(key).is_some()).collect();
            if !keys.is_empty() {
                if matches!(self, Self::Party) && keys.contains(PARTY_DISTRIBUTION)
                    && out.get("game_locale").and_then(Value::as_i64) == Some(VSRO_LOCALE)
                    && input.get("party_distribution_edit").and_then(Value::as_bool) == Some(true)
                {
                    out.insert("party_distribution_edit".into(), json!(true));
                }
                out.insert(revision_key.into(), json!(revision));
                out.insert(keys_key.into(), json!(keys));
                if let Some(key) = crate::commands::matching_password::revision_key(self)
                    && let Some(revision) = input.get(key).and_then(Value::as_str).filter(|v| hex_revision(v))
                {
                    out.insert(key.into(), json!(revision));
                }
            }
        }
    }
}

#[derive(Deserialize)]
pub struct Frame {
    #[serde(flatten)]
    target: ReportTarget,
    profile: String,
    values: Option<Map<String, Value>>,
    revision: Option<String>,
    party_distribution: Option<String>,
    areas: Option<Vec<training::SavedArea>>,
    area_revision: Option<String>,
    local_scripts: Option<Vec<training::LocalScript>>,
    saved_area_scripts: Option<Vec<training::SavedAreaScript>>,
    conditions: Option<Vec<conditions::Rule>>,
    condition_revision: Option<String>,
    standalone: Option<standalone::Frame>,
    standalone_builder: Option<standalone::Builder>,
    flowers: Option<flowers::State>,
    flower_revision: Option<String>,
    flower_choices: Option<Vec<flowers::Choice>>,
    lure_script: Option<lure::ScriptFrame>,
}

pub(crate) fn valid(panel: Panel, key: &str, value: &Value) -> bool {
    panel.field(key).is_some_and(|field| valid_value(field, value))
}

fn valid_name_list(value: &Value) -> bool {
    value.as_array().is_some_and(|names| names.len() <= 48 && names.iter().all(|name| {
        name.as_str().is_some_and(|name| crate::telemetry::label(name, 120))
    }))
}

fn valid_value(field: &Field, value: &Value) -> bool {
    match field.unit.as_str() {
        "toggle" => value.is_boolean(),
        "choice" => value.as_str().is_some_and(|value| field.choices.iter().any(|choice| choice.value == value)),
        "clock" => value.as_str().is_some_and(|value| {
            value.len() == 5 && chrono::NaiveTime::parse_from_str(value, "%H:%M")
                .is_ok_and(|time| time.format("%H:%M").to_string() == value)
        }),
        "player_name" | "skill_name" => value.as_str().is_some_and(|name| name.is_empty() || crate::telemetry::label(name, 120)),
        "text" => value.as_str().zip(field.max).is_some_and(|(text, max)| {
            text.is_empty() || (crate::telemetry::label(text, max as usize) && text.encode_utf16().count() <= max as usize)
        }),
        "percent" => value.as_f64().is_some_and(|p| (0.0..=100.0).contains(&p)),
        "distance" => value.as_f64().zip(field.max).is_some_and(|(n, max)| n >= 0.0 && n <= max as f64),
        "ordered_names" | "invite_rules" | "player_names" => valid_name_list(value),
        "party_buffs" => value.as_object().is_some_and(|rows| {
            rows.len() <= 64 && rows.iter().all(|(key, names)| crate::telemetry::label(key, 120) && valid_name_list(names))
        }),
        "ms" => value
            .as_u64()
            .is_some_and(|n| n <= field.max.unwrap_or(600000)),
        "level" => value.as_u64().zip(field.max).is_some_and(|(n, max)| (1..=max).contains(&n)),
        "count" | "minutes" | "seconds" | "integer_percent" => value
            .as_u64()
            .zip(field.max)
            .is_some_and(|(v, max)| v <= max),
        _ => false,
    }
}

fn exact_party_name(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

fn editable_value(field: &Field, value: &Value) -> bool {
    valid_value(field, value) && (!field.whole_number || value.as_u64().is_some()) && match field.unit.as_str() {
        "choice" => value.as_str().is_some_and(|value| {
            field.choices.iter().any(|choice| choice.value == value && !choice.read_only)
        }),
        "player_name" => value.as_str().is_some_and(|name| name.is_empty() || exact_party_name(name)),
        "party_buffs" => value.as_object().is_some_and(|rows| !rows.is_empty()),
        _ => true,
    }
}

fn qualified_party_distribution(value: &Value) -> bool {
    Panel::Party.field(PARTY_DISTRIBUTION).is_some_and(|field| editable_value(field, value))
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    profile: String,
    expected_revision: String,
    changes: Map<String, Value>,
}

pub(crate) fn edit_parameters(panel: Panel, value: Value) -> Result<Value> {
    let invalid = || ApiError(StatusCode::BAD_REQUEST, "Invalid saved settings or revision.");
    let edit: Edit = serde_json::from_value(value).map_err(|_| invalid())?;
    if !profile_name(&edit.profile)
        || !hex_revision(&edit.expected_revision)
        || edit.changes.is_empty()
        || edit.changes.iter().any(|(key, value)| {
            !panel.field(key).is_some_and(|field| editable_value(field, value))
        })
        || (matches!(panel, Panel::Attack) && serde_json::to_vec(&edit).map_err(|_| invalid())?.len() > 60_000)
    {
        return Err(invalid());
    }
    Ok(json!(edit))
}

pub(crate) fn edit_enabled(panel: Panel, parameters: &Value, report: &Value) -> bool {
    let (_, revision_key, keys_key) = panel.storage();
    let profile = parameters["profile"].as_str();
    let revision = parameters["expected_revision"].as_str();
    profile.is_some()
        && profile == report["profile"].as_str()
        && revision.is_some()
        && revision == report[revision_key].as_str()
        && parameters["changes"]
            .as_object()
            .zip(report[keys_key].as_array())
            .is_some_and(|(changes, keys)| {
                changes.keys().all(|key| keys.iter().any(|item| item.as_str() == Some(key.as_str())))
                    && (!matches!(panel, Panel::Party) || !changes.contains_key(PARTY_DISTRIBUTION)
                        || report["party_distribution_edit"] == true)
            })
}

fn sorted_names(value: &Value) -> Option<Vec<&str>> {
    let mut names: Vec<_> = value.as_array()?.iter().map(Value::as_str).collect::<Option<_>>()?;
    names.sort_unstable();
    Some(names)
}

fn list_counts(value: &Value) -> Option<BTreeMap<&str, usize>> {
    let mut counts = BTreeMap::new();
    for entry in value.as_array()? {
        *counts.entry(entry.as_str()?).or_insert(0) += 1;
    }
    Some(counts)
}

fn membership_edit(previous: &Value, value: &Value, admits: impl Fn(&str) -> bool) -> bool {
    list_counts(previous).zip(list_counts(value)).is_some_and(|(previous, desired)| {
        desired.into_iter().all(|(entry, count)| {
            if let Some(saved) = previous.get(entry) {
                return count <= *saved;
            }
            count == 1 && admits(entry)
        })
    })
}

fn member_list_edit(previous: &Value, value: &Value, unit: &str) -> bool {
    membership_edit(previous, value, |entry| {
        let name = if unit == "invite_rules" {
            entry.strip_prefix('^').and_then(|rest| rest.strip_suffix('$'))
        } else { Some(entry) };
        name.is_some_and(exact_party_name)
    })
}

fn party_buff_edit(previous: &Value, value: &Value) -> bool {
    previous.as_object().zip(value.as_object()).is_some_and(|(previous, changed)| {
        changed.iter().all(|(skill, names)| {
            previous.get(skill).is_some_and(|old| membership_edit(old, names, exact_party_name))
        })
    })
}

pub(crate) fn matches_saved_frame(db: &Connection, action: &str, character: i64, parameters: &Value) -> Result<bool> {
    if standalone::is_edit(action, parameters) {
        return standalone::Edit::parse(parameters.clone())?.matches_saved(db, character);
    }
    if action == training::EDIT_ACTION {
        return training::matches_saved_edit(db, character, parameters);
    }
    if action == conditions::EDIT_ACTION {
        return conditions::matches_saved_edit(db, character, parameters);
    }
    if action == flowers::EDIT_ACTION {
        return flowers::matches_saved_edit(db, character, parameters);
    }
    let Some(panel) = Panel::for_action(action).filter(|panel| !matches!(*panel, Panel::Protection)) else {
        return Ok(true);
    };
    let (table, _, _) = panel.storage();
    let frame = db.query_row(
        &format!("SELECT f.settings,coalesce(json_extract(c.latest,'$.attack_player_list_edit'),0),
             coalesce(json_extract(c.latest,'$.attack_skill_list_edit'),0),
             coalesce(json_extract(c.latest,'$.attack_lure_member_edit'),0),
             coalesce(json_extract(c.latest,'$.attack_nearby_buff_member_edit'),0)
         FROM {table} f JOIN sroster_character c ON c.id=f.character
         AND c.installation_id=f.installation AND c.account_id IS f.account
         WHERE c.id=?1 AND f.revision=?2 AND f.profile=?3"),
        params![character, parameters["expected_revision"].as_str(), parameters["profile"].as_str()],
        |row| Ok((row.get::<_, Option<String>>(0)?, AttackMembership::read(row, 1)?)),
    ).optional()?;
    let (Some((Some(settings), membership)), Some(changes)) = (frame, parameters["changes"].as_object()) else {
        return Ok(false);
    };
    let settings: Map<String, Value> = serde_json::from_str(&settings).map_err(|_| {
        ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Saved profile settings unavailable.")
    })?;
    if matches!(panel, Panel::Attack) && let Some(profile) = parameters["profile"].as_str() {
        for (key, group) in CAST_SKILL_FIELDS {
            if let Some(skill) = changes.get(key).filter(|value| settings.get(key) != Some(*value))
                .and_then(Value::as_str).filter(|value| !value.is_empty())
                && !learned_cast_skills(db, character, profile, group)?.is_some_and(|names| names.contains_key(skill))
            {
                return Ok(false);
            }
        }
    }
    let password = match panel {
        Panel::Party => Some(("party.Require Password", "party.password_status")),
        Panel::Academy => Some(("academy.Matching Require Password", "academy.password_status")),
        _ => None,
    };
    if password.is_some_and(|(switch, status)| changes.get(switch).and_then(Value::as_bool) == Some(true)
        && settings.get(status).and_then(Value::as_str) != Some("configured"))
    {
        return Ok(false);
    }
    if matches!(panel, Panel::Academy) && [
        ("academy.Join By Name", "academy.Matching Player Name"),
        ("academy.Join By Title", "academy.Matching Join Title"),
    ].into_iter().any(|(switch, target)| {
        (changes.contains_key(switch) || changes.contains_key(target))
            && changes.get(switch).or_else(|| settings.get(switch)).and_then(Value::as_bool) == Some(true)
            && !changes.get(target).or_else(|| settings.get(target)).and_then(Value::as_str)
                .is_some_and(|value| !value.trim().is_empty())
    }) {
        return Ok(false);
    }
    let matching_levels = ["party.matchingStartLvl", "party.matchingEndLvl"];
    if matches!(panel, Panel::Party) && matching_levels.iter().any(|key| changes.contains_key(*key)) {
        let [lower, upper] = matching_levels.map(|key| {
            changes.get(key).or_else(|| settings.get(key)).and_then(Value::as_u64)
        });
        if !lower.zip(upper).is_some_and(|(lower, upper)| lower <= upper) {
            return Ok(false);
        }
    }
    let skill_options = if matches!(panel, Panel::Attack) && membership.skills
        && changes.keys().any(|key| panel.field(key).is_some_and(|field| field.skill_group.is_some()))
    {
        combat_skill_choices(db, character, parameters["profile"].as_str().unwrap_or_default())?
            .map(|choices| choices.options).unwrap_or_default()
    } else { Vec::new() };
    Ok(changes.iter().any(|(key, value)| {
        if key == PARTY_BUFFS {
            return value.as_object().is_some_and(|rows| rows.iter().any(|(skill, names)| {
                settings.get(key).and_then(|previous| previous.get(skill)) != Some(names)
            }));
        }
        settings.get(key) != Some(value)
    })
        && changes.iter().all(|(key, value)| settings.get(key).zip(panel.field(key)).is_some_and(|(previous, field)| {
            if field.key == PARTY_DISTRIBUTION {
                return qualified_party_distribution(previous);
            }
            match editing_unit(panel, field, &membership) {
                "ordered_names" => sorted_names(previous).zip(sorted_names(value))
                    .is_some_and(|(previous, value)| previous == value),
                "invite_rules" | "player_names" => member_list_edit(previous, value, &field.unit),
                "party_buffs" => party_buff_edit(previous, value),
                "skill_names" => field.skill_group.is_some_and(|group| membership_edit(previous, value, |name| {
                    skill_options.iter().any(|option| option.name == name && option.allows(group))
                })),
                _ => true,
            }
        })))
}

fn editing_unit<'a>(panel: Panel, field: &'a Field, membership: &AttackMembership) -> &'a str {
    let player_membership = match field.key.as_str() {
        LURE_MEMBERS => membership.lure,
        NEARBY_BUFF_MEMBERS => membership.nearby_buffs,
        _ => membership.players,
    };
    if matches!(panel, Panel::Attack) && field.unit == "player_names" && !player_membership {
        "ordered_names"
    } else if matches!(panel, Panel::Attack) && membership.skills && field.skill_group.is_some() {
        "skill_names"
    } else {
        &field.unit
    }
}

fn cast_skill_choices(skills: BTreeMap<String, Option<u8>>, saved: &str) -> Vec<Choice> {
    let mut choices = vec![Choice { value: String::new(), label: "None".into(), read_only: false, skill_level: None }];
    if !saved.is_empty() && !skills.contains_key(saved) {
        choices.push(Choice { value: saved.into(), label: format!("{} (saved)", saved.trim()), read_only: true, skill_level: None });
    }
    choices.extend(skills.into_iter().map(|(name, level)| Choice {
        label: level.map_or_else(|| name.trim().to_owned(), |level| format!("{} Lv {level}", name.trim())),
        skill_level: level,
        value: name, read_only: false,
    }));
    choices
}

async fn ingest(panel: Panel, app: App, headers: HeaderMap, mut frame: Frame) -> Result<StatusCode> {
    let hash = installation_hash(&headers)?;
    let (table, revision_key, keys_key) = panel.storage();
    let upgraded_party = frame.party_distribution.is_some();
    if let Some(choice) = frame.party_distribution.take() {
        let invalid = || ApiError(StatusCode::BAD_REQUEST, "Unknown or invalid saved setting.");
        let legacy = if choice == BOTH_SHARED { BOTH_SHARED } else { "unrecognized" };
        let value = Value::String(choice);
        if !matches!(panel, Panel::Party) || !qualified_party_distribution(&value) {
            return Err(invalid());
        }
        let previous = frame.values.as_mut().and_then(|values| values.get_mut(PARTY_DISTRIBUTION))
            .filter(|previous| previous.as_str() == Some(legacy)).ok_or_else(invalid)?;
        *previous = value;
    }
    if let Some(builder) = frame.standalone_builder.take()
        && !frame.standalone.as_mut().is_some_and(|rules| rules.set_builder(builder))
    {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Unknown or invalid saved setting."));
    }
    if frame
        .values
        .as_ref()
        .is_some_and(|entries| entries.iter().any(|(k, v)| !valid(panel, k, v)
            || (k == PARTY_DISTRIBUTION && !upgraded_party && !matches!(v.as_str(), Some(BOTH_SHARED | "unrecognized")))))
        || frame.revision.as_deref().is_some_and(|revision| {
            !hex_revision(revision) || frame.values.as_ref().is_none_or(Map::is_empty)
        })
        || frame.areas.as_ref().is_some_and(|areas| !matches!(panel, Panel::Training) || !training::valid(areas))
        || frame.area_revision.as_deref().is_some_and(|revision| {
            !matches!(panel, Panel::Training) || !hex_revision(revision) || frame.areas.is_none()
        })
        || frame.local_scripts.as_deref().is_some_and(|scripts| {
            !matches!(panel, Panel::Training) || frame.area_revision.is_none() || !training::valid_local_scripts(scripts)
        })
        || frame.saved_area_scripts.as_deref().is_some_and(|scripts| {
            !matches!(panel, Panel::Training) || frame.area_revision.is_none()
                || !frame.areas.as_deref().is_some_and(|areas| {
                    training::valid_saved_area_scripts(scripts, areas, frame.local_scripts.as_deref().unwrap_or_default())
                })
        })
        || frame.conditions.as_deref().is_some_and(|rules| {
            !matches!(panel, Panel::Training) || !frame.areas.as_deref().is_some_and(|areas| conditions::valid(rules, areas))
        })
        || frame.condition_revision.as_deref().is_some_and(|revision| {
            !matches!(panel, Panel::Training) || !hex_revision(revision) || frame.conditions.is_none()
        })
        || frame.standalone.as_ref().is_some_and(|rules| !matches!(panel, Panel::Training) || !rules.valid())
        || frame.flowers.as_ref().is_some_and(|state| !matches!(panel, Panel::Training) || !state.valid())
        || frame.flower_revision.as_deref().is_some_and(|revision| {
            !matches!(panel, Panel::Training) || !hex_revision(revision) || frame.flowers.is_none()
        })
        || frame.flower_choices.as_ref().is_some_and(|choices| {
            !matches!(panel, Panel::Training) || frame.flowers.is_none() || !flowers::valid_choices(choices)
        })
        || frame.lure_script.as_ref().is_some_and(|script| !matches!(panel, Panel::Attack) || !script.valid())
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Unknown or invalid saved setting.",
        ));
    }
    let character = app.db(move|db|{
        let tx=db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (character,installation,account)=frame.target.resolve(&tx,&hash)?;
        let (profile,revision,keys,locale):(Option<String>,Option<String>,Option<String>,Option<i64>)=tx.query_row(
            &format!("SELECT json_extract(latest,'$.profile'),json_extract(latest,'$.{revision_key}'),
            json_extract(latest,'$.{keys_key}'),json_extract(latest,'$.game_locale') FROM sroster_character WHERE id=?1"),
            [character],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?)))?;
        if profile.as_deref()!=Some(frame.profile.as_str()){return Err(ApiError(StatusCode::CONFLICT,"The active profile has changed."));}
        if upgraded_party && locale != Some(VSRO_LOCALE) {
            return Err(ApiError(StatusCode::CONFLICT,"Saved party type does not match the latest game locale."));
        }
        if frame.revision.is_some() {
            let keys = keys.and_then(|value| serde_json::from_str::<BTreeSet<String>>(&value).ok());
            if frame.revision != revision || !keys.zip(frame.values.as_ref()).is_some_and(|(keys, values)| {
                keys.len() == values.len() && values.keys().all(|key| keys.contains(key))
            }) {
                return Err(ApiError(StatusCode::CONFLICT,"Saved settings do not match the latest publisher revision."));
            }
        }
        tx.execute(&format!("INSERT INTO {table}(character,installation,account,profile,at,settings,revision) VALUES(?1,?2,?3,?4,?5,?6,?7)
            ON CONFLICT(character) DO UPDATE SET installation=excluded.installation,account=excluded.account,
                profile=excluded.profile,at=excluded.at,settings=excluded.settings,revision=excluded.revision"),
            params![character,installation,account,frame.profile,frame.target.at,frame.values.map(|o|Value::Object(o).to_string()),frame.revision])?;
        if matches!(panel, Panel::Attack) {
            lure::write(&tx, character, frame.lure_script)?;
        }
        if matches!(panel, Panel::Training) {
            if let Some(expected) = frame.area_revision.as_ref() {
                let advertised: bool = tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM sroster_character WHERE id=?1 AND
                        (?2=json_extract(latest,'$.saved_training_script_revision') OR
                         (NOT ?3 AND ?2=json_extract(latest,'$.training_area_edit_revision'))))",
                    params![character, expected, frame.local_scripts.is_some() || frame.saved_area_scripts.is_some()], |r| r.get(0),
                )?;
                if !advertised {
                    return Err(ApiError(StatusCode::CONFLICT,"Saved training data does not match the latest publisher revision."));
                }
            }
            for (path, revision) in [
                ("$.training_conditions_edit_revision", frame.condition_revision.as_deref()),
                ("$.training_flowers_edit_revision", frame.flower_revision.as_deref()),
                ("$.standalone_conditions_revision", frame.standalone.as_ref().and_then(standalone::Frame::revision)),
            ] {
                if let Some(expected) = revision {
                    let advertised: Option<String> = tx.query_row(
                        "SELECT json_extract(latest,?2) FROM sroster_character WHERE id=?1",
                        params![character,path], |r| r.get(0),
                    )?;
                    if advertised.as_deref() != Some(expected) {
                        return Err(ApiError(StatusCode::CONFLICT,"Saved training data does not match the latest publisher revision."));
                    }
                }
            }
            let areas = frame.areas.map(|areas| json!(areas).to_string());
            let conditions = frame.conditions.map(|rules| json!(rules).to_string());
            let standalone = frame.standalone.map(|rules| json!(rules).to_string());
            let flowers = frame.flowers.map(|state| json!(state.with_choices(frame.flower_choices)).to_string());
            tx.execute("UPDATE training_frames SET areas=?1,area_revision=?2,conditions=?3,condition_revision=?4,
                flowers=?5,flower_revision=?6,standalone=?7 WHERE character=?8",
                params![areas, frame.area_revision, conditions, frame.condition_revision, flowers, frame.flower_revision,
                    standalone, character])?;
            if frame.local_scripts.is_some() || frame.saved_area_scripts.is_some() {
                let local = json!(frame.local_scripts.unwrap_or_default()).to_string();
                let native = frame.saved_area_scripts.map(|scripts| json!(scripts).to_string());
                tx.execute("INSERT INTO training_script_catalogs(character,choices,saved_area_choices) VALUES(?1,?2,?3)
                    ON CONFLICT(character) DO UPDATE SET choices=excluded.choices,saved_area_choices=excluded.saved_area_choices",
                    params![character,local,native])?;
            } else {
                tx.execute("DELETE FROM training_script_catalogs WHERE character=?1", [character])?;
            }
        }
        tx.commit()?;Ok(character)
    }).await?;
    let _ = app.view_changes.send(crate::live::Change::ProfileSettings(character, panel));
    if matches!(panel, Panel::Training) {
        let _ = app.view_changes.send(crate::live::Change::TrainingAreas(character));
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn get(panel: Panel, app: App, id: i64, headers: HeaderMap) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    app.db(move |db| {
        let tx = db.transaction()?;
        snapshot(&tx, panel, viewer, id).map(Json)
    }).await
}

pub(crate) fn snapshot(db: &Connection, panel: Panel, viewer: i64, id: i64) -> Result<Value> {
    let (table, revision_key, _) = panel.storage();
    let training = matches!(panel, Panel::Training);
    let areas_column = if training { "p.areas" } else { "NULL" };
    let area_revision_column = if training {
        "CASE WHEN p.area_revision IN (json_extract(c.latest,'$.training_area_edit_revision'),
            json_extract(c.latest,'$.saved_training_script_revision')) THEN p.area_revision END"
    } else { "NULL" };
    let condition_columns = if training {
        "p.conditions, CASE WHEN p.condition_revision=json_extract(c.latest,'$.training_conditions_edit_revision') THEN p.condition_revision END"
    } else { "NULL, NULL" };
    let flower_columns = if training {
        "p.flowers, CASE WHEN p.flower_revision=json_extract(c.latest,'$.training_flowers_edit_revision') THEN p.flower_revision END"
    } else { "NULL, NULL" };
    let password_column = crate::commands::matching_password::revision_key(panel)
        .map(|key| format!("CASE WHEN p.revision=json_extract(c.latest,'$.{revision_key}')
            THEN json_extract(c.latest,'$.{key}') END"))
        .unwrap_or_else(|| "NULL".into());
    let sql=format!("SELECT json_extract(c.latest,'$.profile'),p.at,p.settings,
        CASE WHEN p.revision=json_extract(c.latest,'$.{revision_key}') THEN p.revision END,
        {areas_column},{area_revision_column},{condition_columns},{flower_columns},coalesce(json_extract(c.latest,'$.attack_player_list_edit'),0),
        coalesce(json_extract(c.latest,'$.attack_skill_list_edit'),0),
        coalesce(json_extract(c.latest,'$.attack_lure_member_edit'),0),
        coalesce(json_extract(c.latest,'$.attack_nearby_buff_member_edit'),0),{password_column},
        coalesce(json_extract(c.latest,'$.party_distribution_edit'),0),c.latest->>'game_locale'
        FROM sroster_character c LEFT JOIN {table} p
        ON p.character=c.id AND p.installation=c.installation_id AND p.account IS c.account_id AND p.profile=json_extract(c.latest,'$.profile')
        WHERE {VISIBLE} AND c.id=?2");
    let (profile,at,settings,revision,areas,area_revision,conditions,condition_revision,flowers,flower_revision,
         membership,password_revision,party_distribution_edit,game_locale):
        (Option<String>,Option<i64>,Option<String>,Option<String>,Option<String>,Option<String>,
         Option<String>,Option<String>,Option<String>,Option<String>,AttackMembership,Option<String>,bool,Option<i64>)=
        db.query_row(&sql,params![viewer,id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,
            r.get(4)?,r.get(5)?,r.get(6)?,r.get(7)?,r.get(8)?,r.get(9)?,AttackMembership::read(r,10)?,r.get(14)?,r.get(15)?,r.get(16)?)))?;
    let values:Option<Value>=settings.map(|raw|serde_json::from_str(&raw)).transpose().map_err(|_|ApiError(StatusCode::INTERNAL_SERVER_ERROR,"Profile settings unavailable."))?;
    let mut skills = BTreeMap::new();
    if matches!(panel, Panel::Attack) && let Some((profile, values)) = profile.as_deref().zip(values.as_ref()) {
        for (key, group) in CAST_SKILL_FIELDS {
            if let Some(saved) = values[key].as_str() {
                let names = learned_cast_skills(db, id, profile, group)?;
                skills.insert(key, (names.is_some(), cast_skill_choices(names.unwrap_or_default(), saved)));
            }
        }
    }
    let party_distribution_edit = party_distribution_edit && revision.is_some()
        && values.as_ref().and_then(|values| values.get(PARTY_DISTRIBUTION)).is_some_and(qualified_party_distribution);
    let fields = panel.fields().iter().map(|field| {
        let mut value = json!(field);
        value["unit"] = json!(editing_unit(panel, field, &membership));
        if let Some((available, choices)) = skills.get(field.key.as_str()) {
            value["choices"] = json!(choices);
            value["choices_available"] = json!(available);
        }
        if field.key == PARTY_DISTRIBUTION && !party_distribution_edit
            && let Some(choices) = value["choices"].as_array_mut()
        {
            for choice in choices {
                choice["read_only"] = json!(true);
            }
        }
        value
    }).collect::<Vec<_>>();
    let mut result=json!({"profile":profile,"at":at,"values":values,"revision":revision,"fields":fields});
    if matches!(panel, Panel::Attack) {
        result["lure_script"] = json!(lure::read(db, viewer, id)?);
    }
    if matches!(panel, Panel::Attack)
        && let Some((profile, saved)) = profile.as_deref().zip(values.as_ref().and_then(|values| values[PARTY_BUFFS].as_object()))
    {
        result["party_buff_ranks"] = json!(party_buff_ranks(db, id, profile, saved)?);
    }
    if matches!(panel, Panel::Attack) && membership.skills && let Some(profile) = profile.as_deref() {
        let choices = combat_skill_choices(db, id, profile)?;
        result["skill_options"] = json!(choices.as_ref().map(|skills| skills.options.as_slice()).unwrap_or_default());
        result["skill_options_available"] = json!(choices.is_some());
        result["skill_groups_available"] = json!(choices.is_some_and(|skills| skills.groups_available));
        result["search_locale"] = json!(crate::native_labels::search_locale(game_locale));
    }
    if let Some(password_revision) = password_revision {
        result["matching_password_revision"] = json!(password_revision);
    }
    if training {
        let areas=areas.map(|raw|serde_json::from_str::<Value>(&raw)).transpose()
            .map_err(|_|ApiError(StatusCode::INTERNAL_SERVER_ERROR,"Saved training areas unavailable."))?;
        result["areas"]=json!(areas);
        result["area_revision"]=json!(area_revision);
        let (configured, native) = training::script_choices(db,viewer,id)?;
        result["local_scripts"]=json!(configured);
        result["saved_area_scripts"]=json!(native);
        let conditions=conditions.map(|raw|serde_json::from_str::<Value>(&raw)).transpose()
            .map_err(|_|ApiError(StatusCode::INTERNAL_SERVER_ERROR,"Saved training conditions unavailable."))?;
        result["condition_types"] = if condition_revision.is_some() && conditions.is_some() {
            conditions::editable_types()
        } else {
            json!([])
        };
        result["conditions"]=json!(conditions);
        result["condition_revision"]=json!(condition_revision);
        if let Some(rules) = standalone::read_for_viewer(db, viewer, id)? {
            result["standalone"] = json!(rules);
        }
        let state=flowers.map(|raw|serde_json::from_str::<flowers::State>(&raw)).transpose()
            .map_err(|_|ApiError(StatusCode::INTERNAL_SERVER_ERROR,"Saved flower configuration unavailable."))?;
        if let Some(state) = state {
            let (state, choices, source) = state.read();
            result["flowers"] = json!(state);
            result["flower_choices"] = choices;
            result["flower_choice_source"] = json!(source);
        } else {
            result["flowers"] = Value::Null;
            result["flower_choices"] = json!([]);
            result["flower_choice_source"] = Value::Null;
        }
        result["flower_revision"]=json!(flower_revision);
    }
    Ok(result)
}

pub async fn protection(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap) -> Result<Json<Value>> {
    get(Panel::Protection, app, id, headers).await
}

pub async fn attack(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap) -> Result<Json<Value>> {
    get(Panel::Attack, app, id, headers).await
}

pub async fn town(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap) -> Result<Json<Value>> {
    get(Panel::Town, app, id, headers).await
}

pub async fn pick_filter(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap) -> Result<Json<Value>> {
    get(Panel::PickFilter, app, id, headers).await
}

pub async fn party(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap) -> Result<Json<Value>> {
    get(Panel::Party, app, id, headers).await
}

pub async fn training_settings(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap) -> Result<Json<Value>> {
    get(Panel::Training, app, id, headers).await
}

pub async fn trace(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap) -> Result<Json<Value>> {
    get(Panel::Trace, app, id, headers).await
}

pub async fn auto_configure(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap) -> Result<Json<Value>> {
    get(Panel::AutoConfigure, app, id, headers).await
}

pub async fn bot_notifications(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap) -> Result<Json<Value>> {
    get(Panel::BotNotifications, app, id, headers).await
}

pub async fn pet(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap) -> Result<Json<Value>> {
    get(Panel::Pet, app, id, headers).await
}

pub async fn quest_options(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap) -> Result<Json<Value>> {
    get(Panel::QuestOptions, app, id, headers).await
}

pub async fn trade_options(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap) -> Result<Json<Value>> {
    get(Panel::TradeOptions, app, id, headers).await
}

pub async fn stall_options(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap) -> Result<Json<Value>> {
    get(Panel::StallOptions, app, id, headers).await
}

pub async fn exchange(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap) -> Result<Json<Value>> {
    get(Panel::Exchange, app, id, headers).await
}

pub async fn academy(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap) -> Result<Json<Value>> {
    get(Panel::Academy, app, id, headers).await
}

pub async fn guild(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap) -> Result<Json<Value>> {
    get(Panel::Guild, app, id, headers).await
}

pub async fn ingest_protection(State(app): State<App>, headers: HeaderMap, Json(frame): Json<Frame>) -> Result<StatusCode> {
    ingest(Panel::Protection, app, headers, frame).await
}

pub async fn ingest_attack(State(app): State<App>, headers: HeaderMap, Json(frame): Json<Frame>) -> Result<StatusCode> {
    ingest(Panel::Attack, app, headers, frame).await
}

pub async fn ingest_town(State(app): State<App>, headers: HeaderMap, Json(frame): Json<Frame>) -> Result<StatusCode> {
    ingest(Panel::Town, app, headers, frame).await
}

pub async fn ingest_pick_filter(State(app): State<App>, headers: HeaderMap, Json(frame): Json<Frame>) -> Result<StatusCode> {
    ingest(Panel::PickFilter, app, headers, frame).await
}

pub async fn ingest_party(State(app): State<App>, headers: HeaderMap, Json(frame): Json<Frame>) -> Result<StatusCode> {
    ingest(Panel::Party, app, headers, frame).await
}

pub async fn ingest_training(State(app): State<App>, headers: HeaderMap, Json(frame): Json<Frame>) -> Result<StatusCode> {
    ingest(Panel::Training, app, headers, frame).await
}

pub async fn ingest_trace(State(app): State<App>, headers: HeaderMap, Json(frame): Json<Frame>) -> Result<StatusCode> {
    ingest(Panel::Trace, app, headers, frame).await
}

pub async fn ingest_auto_configure(State(app): State<App>, headers: HeaderMap, Json(frame): Json<Frame>) -> Result<StatusCode> {
    ingest(Panel::AutoConfigure, app, headers, frame).await
}

pub async fn ingest_bot_notifications(State(app): State<App>, headers: HeaderMap, Json(frame): Json<Frame>) -> Result<StatusCode> {
    ingest(Panel::BotNotifications, app, headers, frame).await
}

pub async fn ingest_pet(State(app): State<App>, headers: HeaderMap, Json(frame): Json<Frame>) -> Result<StatusCode> {
    ingest(Panel::Pet, app, headers, frame).await
}

pub async fn ingest_quest_options(State(app): State<App>, headers: HeaderMap, Json(frame): Json<Frame>) -> Result<StatusCode> {
    ingest(Panel::QuestOptions, app, headers, frame).await
}

pub async fn ingest_trade_options(State(app): State<App>, headers: HeaderMap, Json(frame): Json<Frame>) -> Result<StatusCode> {
    ingest(Panel::TradeOptions, app, headers, frame).await
}

pub async fn ingest_stall_options(State(app): State<App>, headers: HeaderMap, Json(frame): Json<Frame>) -> Result<StatusCode> {
    ingest(Panel::StallOptions, app, headers, frame).await
}

pub async fn ingest_exchange(State(app): State<App>, headers: HeaderMap, Json(frame): Json<Frame>) -> Result<StatusCode> {
    ingest(Panel::Exchange, app, headers, frame).await
}

pub async fn ingest_academy(State(app): State<App>, headers: HeaderMap, Json(frame): Json<Frame>) -> Result<StatusCode> {
    ingest(Panel::Academy, app, headers, frame).await
}

pub async fn ingest_guild(State(app): State<App>, headers: HeaderMap, Json(frame): Json<Frame>) -> Result<StatusCode> {
    ingest(Panel::Guild, app, headers, frame).await
}

#[cfg(test)]
mod tests;
