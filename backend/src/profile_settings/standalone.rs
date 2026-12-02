use axum::http::StatusCode;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{db::{ApiError, Result}, sharing::permissions, telemetry::{hex_revision, label, profile_name}};

use super::training::{LocalScript, valid_local_scripts};

pub(super) const REVISION: &str = "standalone_conditions_revision";
const RULE_LIMIT: usize = 128;
const STEP_LIMIT: usize = 32;

#[derive(Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Comparison {
    AtOrAfter,
    AtOrBefore,
}

#[derive(Deserialize, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Predicate {
    Weekday { day: u8 },
    Time { clock: String, comparison: Comparison },
    NotBotting,
    NotTracing,
    JobSuitNotEquipped,
    ItemCount { item: String, count: u32 },
    Unsupported,
}

#[derive(Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Action {
    Script,
    LocalPython,
    DisableAll,
    Unsupported,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    enabled: Option<bool>,
    predicates: Vec<Predicate>,
    actions: Vec<Action>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Frame {
    revision: Option<String>,
    rules: Vec<Rule>,
    #[serde(skip_serializing_if = "Option::is_none")]
    builder: Option<Builder>,
}

impl Predicate {
    fn valid(&self) -> bool {
        match self {
            Self::Weekday { day } => *day < 7,
            Self::Time { clock, .. } => clock.len() == 5
                && chrono::NaiveTime::parse_from_str(clock, "%H:%M").is_ok_and(|time|
                    time.format("%H:%M").to_string() == clock.as_str()),
            Self::ItemCount { item, .. } => label(item, 120),
            _ => true,
        }
    }

    fn authorable(&self) -> bool {
        !matches!(self, Self::Unsupported) && self.valid()
    }
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum DraftAction {
    Script { script_id: String },
    LocalPython { function_id: String },
    DisableAll,
}

impl DraftAction {
    fn local_id(&self) -> Option<&str> {
        match self {
            Self::Script { script_id } => Some(script_id),
            Self::LocalPython { function_id } => Some(function_id),
            Self::DisableAll => None,
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Draft {
    predicates: Vec<Predicate>,
    actions: Vec<DraftAction>,
}

impl Draft {
    fn local_ids(&self) -> impl Iterator<Item = &str> {
        self.actions.iter().filter_map(DraftAction::local_id)
    }

    fn valid(&self) -> bool {
        (1..=STEP_LIMIT).contains(&self.predicates.len()) && (1..=STEP_LIMIT).contains(&self.actions.len())
            && self.predicates.iter().all(Predicate::authorable) && self.local_ids().all(hex_revision)
    }

    fn matches_rule(&self, rule: &Rule) -> bool {
        rule.enabled.is_some() && self.predicates == rule.predicates && self.actions.len() == rule.actions.len()
            && self.actions.iter().zip(&rule.actions).all(|pair| matches!(pair,
                (DraftAction::Script { .. }, Action::Script) | (DraftAction::LocalPython { .. }, Action::LocalPython)
                    | (DraftAction::DisableAll, Action::DisableAll)))
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ItemCountOptions {
    suggestions: Option<Vec<String>>,
}

impl ItemCountOptions {
    fn valid(&self) -> bool {
        self.suggestions.as_ref().is_none_or(|names| {
            names.len() <= 512 && names.iter().enumerate().all(|(index, name)|
                label(name, 120) && !names[..index].contains(name))
        })
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Builder {
    scripts: Vec<LocalScript>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    functions: Vec<LocalScript>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    job_suit_predicate: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    item_count: Option<ItemCountOptions>,
    editable_rules: Vec<Option<Draft>>,
}

impl Builder {
    fn accepts(&self, rule: &Draft) -> bool {
        rule.valid()
            && (self.job_suit_predicate || !rule.predicates.contains(&Predicate::JobSuitNotEquipped))
            && (self.item_count.is_some() || !rule.predicates.iter().any(|step| matches!(step, Predicate::ItemCount { .. })))
            && rule.actions.iter().all(|action| match action {
                DraftAction::Script { script_id } => self.scripts.iter().any(|choice| &choice.id == script_id),
                DraftAction::LocalPython { function_id } => self.functions.iter().any(|choice| &choice.id == function_id),
                DraftAction::DisableAll => true,
            })
    }
}

impl Frame {
    pub(super) fn revision(&self) -> Option<&str> {
        self.revision.as_deref()
    }

    pub(super) fn set_builder(&mut self, builder: Builder) -> bool {
        if self.builder.is_some() {
            return false;
        }
        self.builder = Some(builder);
        true
    }

    pub(super) fn valid(&self) -> bool {
        self.revision().is_none_or(hex_revision) && self.rules.len() <= RULE_LIMIT
            && self.rules.iter().all(|rule| rule.predicates.len() <= STEP_LIMIT && rule.actions.len() <= STEP_LIMIT
                && rule.predicates.iter().all(Predicate::valid))
            && self.builder.as_ref().is_none_or(|builder| self.revision.is_some()
                && builder.item_count.as_ref().is_none_or(ItemCountOptions::valid)
                && valid_local_scripts(&builder.scripts) && valid_local_scripts(&builder.functions)
                && builder.functions.iter().all(|function| builder.scripts.iter().all(|script| script.id != function.id))
                && builder.editable_rules.len() == self.rules.len()
                && builder.editable_rules.iter().zip(&self.rules).all(|(draft, rule)|
                    draft.as_ref().is_none_or(|draft| builder.accepts(draft) && draft.matches_rule(rule))))
    }
}

fn read(db: &Connection, character: i64) -> Result<Option<Frame>> {
    let stored: Option<(String, Option<String>)> = db.query_row(
        "SELECT f.standalone, json_extract(c.latest,?2) FROM training_frames f JOIN sroster_character c ON c.id=f.character
         WHERE f.character=?1 AND f.installation=c.installation_id AND f.account IS c.account_id
           AND f.profile=c.latest->>'profile' AND f.standalone IS NOT NULL",
        params![character, format!("$.{REVISION}")], |row| Ok((row.get(0)?, row.get(1)?)),
    ).optional()?;
    stored.map(|(raw, reported)| {
        let mut frame: Frame = serde_json::from_str(&raw).map_err(|_|
            ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Saved conditions unavailable."))?;
        if frame.revision != reported {
            frame.revision = None;
            frame.builder = None;
        }
        Ok(frame)
    }).transpose()
}

pub(super) fn read_for_viewer(db: &Connection, viewer: i64, character: i64) -> Result<Option<Frame>> {
    let Some(mut frame) = read(db, character)? else { return Ok(None) };
    if frame.builder.is_some() {
        let conditions = permissions::write_scope(&[permissions::CONDITIONS]);
        let run = permissions::write_scope(&[permissions::RUN_BOT]);
        let (can_edit, can_run): (bool, bool) = db.query_row(&format!(
            "SELECT {conditions},{run} FROM sroster_character c WHERE c.id=?2"),
            params![viewer, character], |row| Ok((row.get(0)?, row.get(1)?)))?;
        if !can_edit {
            frame.builder = None;
        } else if !can_run && let Some(builder) = frame.builder.as_mut() {
            builder.scripts.clear();
            builder.functions.clear();
            for draft in &mut builder.editable_rules {
                if draft.as_ref().is_some_and(|draft| draft.local_ids().next().is_some()) {
                    *draft = None;
                }
            }
        }
    }
    Ok(Some(frame))
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
enum Change {
    Add { rule: Draft },
    Replace { index: usize, previous_script_ids: Vec<String>, rule: Draft },
    Enable { index: usize, script_ids: Vec<String> },
    Disable { index: usize },
    Remove { index: usize },
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Edit {
    profile: String,
    expected_revision: String,
    standalone_change: Change,
}

pub(crate) fn is_edit(action: &str, value: &Value) -> bool {
    action == "set_training" && value.get("standalone_change").is_some()
}

pub(crate) fn writes_local_action(parameters: &Value) -> bool {
    Edit::parse(parameters.clone()).is_ok_and(|edit| match edit.standalone_change {
        Change::Add { rule } => rule.local_ids().next().is_some(),
        Change::Replace { rule, previous_script_ids, .. } => !previous_script_ids.is_empty() || rule.local_ids().next().is_some(),
        Change::Enable { script_ids, .. } => !script_ids.is_empty(),
        _ => false,
    })
}

impl Edit {
    pub(crate) fn parse(value: Value) -> Result<Self> {
        let invalid = || ApiError(StatusCode::BAD_REQUEST, "Invalid saved settings or revision.");
        let edit: Self = serde_json::from_value(value).map_err(|_| invalid())?;
        let valid_ids = |ids: &[String]| ids.len() <= STEP_LIMIT && ids.iter().all(|id| hex_revision(id));
        let valid_change = match &edit.standalone_change {
            Change::Add { rule } => rule.valid(),
            Change::Replace { index, previous_script_ids, rule } => *index < RULE_LIMIT && rule.valid() && valid_ids(previous_script_ids),
            Change::Enable { index, script_ids } => *index < RULE_LIMIT && valid_ids(script_ids),
            Change::Disable { index } | Change::Remove { index } => *index < RULE_LIMIT,
        };
        if !profile_name(&edit.profile) || !hex_revision(&edit.expected_revision) || !valid_change {
            return Err(invalid());
        }
        Ok(edit)
    }

    pub(crate) fn matches_report(&self, report: &Value) -> bool {
        report["profile"] == self.profile.as_str() && report[REVISION] == self.expected_revision.as_str()
    }

    pub(crate) fn matches_saved(&self, db: &Connection, character: i64) -> Result<bool> {
        let Some(frame) = read(db, character)? else { return Ok(false) };
        let enabled = |index: usize| frame.rules.get(index).and_then(|rule| rule.enabled);
        let current_rule = |builder: &Builder, index: usize, expected: &[String]| {
            builder.editable_rules.get(index).and_then(Option::as_ref).is_some_and(|draft|
                draft.local_ids().eq(expected.iter().map(String::as_str)))
        };
        Ok(frame.revision() == Some(self.expected_revision.as_str()) && match &self.standalone_change {
            Change::Disable { index } => enabled(*index) == Some(true),
            Change::Remove { index } => enabled(*index).is_some(),
            Change::Add { rule } => frame.rules.len() < RULE_LIMIT && frame.builder.as_ref().is_some_and(|b| b.accepts(rule)),
            Change::Replace { index, previous_script_ids, rule } => enabled(*index) == Some(false) && frame.builder.as_ref().is_some_and(|b|
                current_rule(b, *index, previous_script_ids) && b.accepts(rule)),
            Change::Enable { index, script_ids } => enabled(*index) == Some(false) && frame.builder.as_ref().is_some_and(|b|
                current_rule(b, *index, script_ids)),
        })
    }
}
