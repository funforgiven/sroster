use axum::http::StatusCode;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{db::{ApiError, Result}, telemetry::{hex_revision, label, profile_name}};

pub(super) const REVISION: &str = "standalone_conditions_revision";
const RULE_LIMIT: usize = 128;
const STEP_LIMIT: usize = 32;

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Comparison {
    AtOrAfter,
    AtOrBefore,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Predicate {
    Weekday { day: u8 },
    Time { clock: String, comparison: Comparison },
    NotBotting,
    NotTracing,
    ItemCount { item: String, count: u32 },
    Unsupported,
}

#[derive(Deserialize, Serialize)]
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
}

impl Frame {
    pub(super) fn revision(&self) -> Option<&str> {
        self.revision.as_deref()
    }

    pub(super) fn valid(&self) -> bool {
        self.revision().is_none_or(hex_revision) && self.rules.len() <= RULE_LIMIT
            && self.rules.iter().all(|rule| rule.predicates.len() <= STEP_LIMIT && rule.actions.len() <= STEP_LIMIT
                && rule.predicates.iter().all(|predicate| match predicate {
                    Predicate::Weekday { day } => *day < 7,
                    Predicate::Time { clock, .. } => clock.len() == 5
                        && chrono::NaiveTime::parse_from_str(clock, "%H:%M").is_ok_and(|time|
                            time.format("%H:%M").to_string() == clock.as_str()),
                    Predicate::ItemCount { item, .. } => label(item, 120),
                    _ => true,
                }))
    }
}

pub(super) fn read(db: &Connection, character: i64) -> Result<Option<Frame>> {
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
        }
        Ok(frame)
    }).transpose()
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Operation {
    Disable,
    Remove,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Change {
    operation: Operation,
    index: usize,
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

impl Edit {
    pub(crate) fn parse(value: Value) -> Result<Self> {
        let invalid = || ApiError(StatusCode::BAD_REQUEST, "Invalid saved settings or revision.");
        let edit: Self = serde_json::from_value(value).map_err(|_| invalid())?;
        if !profile_name(&edit.profile) || !hex_revision(&edit.expected_revision) || edit.standalone_change.index >= RULE_LIMIT {
            return Err(invalid());
        }
        Ok(edit)
    }

    pub(crate) fn matches_report(&self, report: &Value) -> bool {
        report["profile"] == self.profile.as_str() && report[REVISION] == self.expected_revision.as_str()
    }

    pub(crate) fn matches_saved(&self, db: &Connection, character: i64) -> Result<bool> {
        let Some(frame) = read(db, character)? else { return Ok(false) };
        let enabled = frame.rules.get(self.standalone_change.index).and_then(|rule| rule.enabled);
        Ok(frame.revision() == Some(self.expected_revision.as_str()) && match self.standalone_change.operation {
            Operation::Disable => enabled == Some(true),
            Operation::Remove => enabled.is_some(),
        })
    }
}
