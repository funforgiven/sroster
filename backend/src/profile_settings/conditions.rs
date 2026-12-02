use axum::http::StatusCode;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    db::{ApiError, Result},
    telemetry::{hex_revision, label, profile_name},
};

use super::training::SavedArea;

pub(crate) const EDIT_ACTION: &str = "edit_training_condition";
const MAX_RULES: usize = 128;
const FIRST_LEVEL: u8 = 1;

pub(super) fn editable_types() -> Value {
    json!([{"kind":"level","min":FIRST_LEVEL,"max":u8::MAX,"default":FIRST_LEVEL}])
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Rule {
    Level { area: String, level: u8 },
    Unsupported {},
}

impl Rule {
    fn is_level(&self) -> bool {
        matches!(self, Self::Level { .. })
    }
}

pub(super) fn valid(rules: &[Rule], areas: &[SavedArea]) -> bool {
    rules.len() <= MAX_RULES && rules.iter().all(|rule| match rule {
        Rule::Level { area, level } => *level >= FIRST_LEVEL && has_area(areas, area),
        Rule::Unsupported {} => true,
    })
}

fn has_area(areas: &[SavedArea], name: &str) -> bool {
    areas.iter().any(|area| area.name == name)
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
enum Change {
    Add { area: String, level: u8 },
    Replace { index: usize, area: String, level: u8 },
    Remove { index: usize },
    Clear {},
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Edit {
    profile: String,
    expected_revision: String,
    changes: Change,
}

impl Edit {
    pub(crate) fn parse(value: Value) -> Result<Self> {
        let invalid = || ApiError(StatusCode::BAD_REQUEST, "Invalid training condition edit.");
        let edit: Self = serde_json::from_value(value).map_err(|_| invalid())?;
        let valid_target = |area: &str, level: u8| level >= FIRST_LEVEL && label(area, 120);
        let valid_change = match &edit.changes {
            Change::Add { area, level } => valid_target(area, *level),
            Change::Replace { index, area, level } => *index < MAX_RULES && valid_target(area, *level),
            Change::Remove { index } => *index < MAX_RULES,
            Change::Clear {} => true,
        };
        if !profile_name(&edit.profile) || !hex_revision(&edit.expected_revision) || !valid_change {
            return Err(invalid());
        }
        Ok(edit)
    }

    pub(crate) fn matches(&self, report: &Value) -> bool {
        report["profile"].as_str() == Some(self.profile.as_str())
            && report["training_conditions_edit_revision"].as_str() == Some(self.expected_revision.as_str())
    }

    fn could_change(&self, rules: &[Rule], areas: &[SavedArea]) -> bool {
        let available = |area: &str, level| {
            has_area(areas, area) && !rules.iter().any(|rule| {
                matches!(rule, Rule::Level { area: other, level: old } if other == area && *old == level)
            })
        };
        match &self.changes {
            Change::Add { area, level } => rules.len() < MAX_RULES && available(area, *level),
            Change::Replace { index, area, level } => rules.get(*index).is_some_and(Rule::is_level)
                && available(area, *level),
            Change::Remove { index } => rules.get(*index).is_some_and(Rule::is_level),
            Change::Clear {} => !rules.is_empty() && rules.iter().all(Rule::is_level),
        }
    }
}

pub(crate) fn parameters(value: Value) -> Result<Value> {
    Ok(json!(Edit::parse(value)?))
}

pub(super) fn matches_saved_edit(db: &Connection, character: i64, parameters: &Value) -> Result<bool> {
    let edit = Edit::parse(parameters.clone())?;
    let row = db.query_row(
        "SELECT f.conditions,f.areas FROM training_frames f JOIN sroster_character c ON c.id=f.character
         AND c.installation_id=f.installation AND c.account_id IS f.account
         WHERE c.id=?1 AND f.condition_revision=?2 AND f.profile=?3",
        params![character, edit.expected_revision, edit.profile],
        |row| Ok((row.get::<_, Option<String>>(0)?, row.get::<_, Option<String>>(1)?)),
    ).optional()?;
    let Some((Some(rules), Some(areas))) = row else { return Ok(false) };
    let unavailable = |_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Saved training conditions unavailable.");
    let rules: Vec<Rule> = serde_json::from_str(&rules).map_err(unavailable)?;
    let areas: Vec<SavedArea> = serde_json::from_str(&areas).map_err(unavailable)?;
    Ok(edit.could_change(&rules, &areas))
}
