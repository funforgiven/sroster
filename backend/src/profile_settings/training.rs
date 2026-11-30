use std::collections::BTreeSet;

use axum::http::StatusCode;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    commands::PLAY,
    db::{ApiError, Result},
    telemetry::{hex_revision, label, profile_name},
};

pub(crate) const EDIT_ACTION: &str = "edit_training_area";

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LocalScript {
    id: String,
    label: String,
}

pub(super) fn valid_local_scripts(scripts: &[LocalScript]) -> bool {
    let mut ids = BTreeSet::new();
    scripts.len() <= 64 && scripts.iter().all(|script| {
        hex_revision(&script.id) && ids.insert(script.id.as_str())
            && label(&script.label, 120) && script.label.trim() == script.label
    })
}

pub(super) fn local_scripts(db: &Connection, viewer: i64, character: i64) -> Result<Option<Value>> {
    let raw: Option<String> = db.query_row(&format!(
        "SELECT s.choices FROM training_script_catalogs s
         JOIN training_frames f ON f.character=s.character
         JOIN sroster_character c ON c.id=f.character AND c.installation_id=f.installation AND c.account_id IS f.account
         JOIN sroster_installation i ON i.id=f.installation AND i.revoked_at IS NULL
         WHERE c.id=?2 AND {PLAY} AND f.profile=json_extract(c.latest,'$.profile')
           AND f.area_revision=json_extract(c.latest,'$.saved_training_script_revision')
           AND unixepoch(c.received_at)>=unixepoch()-90"),
        params![viewer, character], |row| row.get(0),
    ).optional()?;
    raw.map(|raw| serde_json::from_str(&raw)).transpose().map_err(|_| {
        ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Local training scripts unavailable.")
    })
}

pub(crate) fn has_local_script(db: &Connection, character: i64, id: &str) -> Result<bool> {
    Ok(db.prepare("SELECT 1 FROM training_script_catalogs s, json_each(s.choices) choice
        WHERE s.character=?1 AND json_extract(choice.value,'$.id')=?2")?.exists(params![character, id])?)
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SavedArea {
    pub(super) name: String,
    enabled: bool,
    pub(super) region: Option<u16>,
    pub(super) x: Option<f64>,
    pub(super) y: Option<f64>,
    z: Option<f64>,
    pub(super) radius: Option<f64>,
    pub(super) pick_radius: Option<f64>,
    has_script: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) radius_based: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    management: Option<Management>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Management {
    linked_conditions: u16,
    unresolved_reference: bool,
}

pub(super) fn valid(areas: &[SavedArea]) -> bool {
    if areas.len() > 128 {
        return false;
    }
    let mut names = BTreeSet::new();
    areas.iter().all(|area| {
        label(&area.name, 120)
            && names.insert(area.name.as_str())
            && [area.x, area.y, area.z].into_iter().flatten().all(|n| n.abs() <= 1e6)
            && [area.radius, area.pick_radius].into_iter().flatten().all(|n| (0.0..=1e16).contains(&n))
            && area.management.as_ref().is_none_or(|state| state.linked_conditions <= 128)
    })
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Position {
    region: u16,
    x: f64,
    y: f64,
    z: f64,
}

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Operation {
    Create,
    Update,
    Rename,
    Delete,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Changes {
    operation: Operation,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    position: Option<Position>,
    #[serde(skip_serializing_if = "Option::is_none")]
    radius: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pick_radius: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    new_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    remove_linked_conditions: Option<bool>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Edit {
    profile: String,
    expected_revision: String,
    changes: Changes,
}

impl Edit {
    pub(crate) fn parse(value: Value) -> Result<Self> {
        let invalid = || ApiError(StatusCode::BAD_REQUEST, "Invalid saved training area edit.");
        let edit: Self = serde_json::from_value(value).map_err(|_| invalid())?;
        let changes = &edit.changes;
        if !profile_name(&edit.profile)
            || !hex_revision(&edit.expected_revision)
            || !label(&changes.name, 120)
            || changes.position.as_ref().is_some_and(|position| {
                position.region == 0 || [position.x, position.y, position.z].iter().any(|n| n.abs() > 1e6)
            })
            || changes.radius.is_some_and(|n| n <= 0.0 || n > 1e16)
            || changes.pick_radius.is_some_and(|n| !(0.0..=1e16).contains(&n))
        {
            return Err(invalid());
        }
        let count = [changes.position.is_some(), changes.radius.is_some(), changes.pick_radius.is_some()]
            .into_iter().filter(|present| *present).count();
        let ordinary = changes.new_name.is_none() && changes.remove_linked_conditions.is_none();
        let valid = match changes.operation {
            Operation::Create => ordinary && count == 3 && changes.name.trim() == changes.name,
            Operation::Update => ordinary && count > 0,
            Operation::Rename => count == 0 && changes.remove_linked_conditions.is_none()
                && changes.new_name.as_ref().is_some_and(|name| {
                    name != &changes.name && label(name, 120) && name.trim() == name.as_str()
                }),
            Operation::Delete => count == 0 && changes.new_name.is_none(),
        };
        if valid {
            Ok(edit)
        } else {
            Err(invalid())
        }
    }

    pub(crate) fn matches(&self, report: &Value) -> bool {
        report["profile"].as_str() == Some(self.profile.as_str())
            && report["training_area_edit_revision"].as_str() == Some(self.expected_revision.as_str())
            && (self.changes.operation != Operation::Delete
                || report["camp"].as_str() != Some(self.changes.name.as_str()))
    }

    fn could_change(&self, areas: &[SavedArea]) -> bool {
        let changes = &self.changes;
        let area = areas.iter().find(|area| area.name == changes.name);
        let management = area.and_then(|area| area.management.as_ref())
            .filter(|state| !state.unresolved_reference);
        match changes.operation {
            Operation::Create => {
                let name = changes.name.to_lowercase();
                areas.len() < 128 && !areas.iter().any(|area| area.name.to_lowercase() == name)
            }
            Operation::Update => area.is_some_and(|area| {
                area.radius_based == Some(true) && (
                    changes.position.as_ref().is_some_and(|position| {
                        (area.region, area.x, area.y, area.z)
                            != (Some(position.region), Some(position.x), Some(position.y), Some(position.z))
                    })
                    || changes.radius.is_some_and(|n| area.radius != Some(n))
                    || changes.pick_radius.is_some_and(|n| area.pick_radius != Some(n))
                )
            }),
            Operation::Rename => management.is_some() && changes.new_name.as_ref().is_some_and(|name| {
                let folded = name.to_lowercase();
                areas.iter().all(|other| other.name == changes.name || other.name.to_lowercase() != folded)
            }),
            Operation::Delete => areas.len() > 1 && area.is_some_and(|area| !area.enabled)
                && management.is_some_and(|state| {
                    state.linked_conditions == 0 || changes.remove_linked_conditions == Some(true)
                }),
        }
    }
}

pub(super) fn matches_saved_edit(db: &Connection, character: i64, parameters: &Value) -> Result<bool> {
    let edit = Edit::parse(parameters.clone())?;
    Ok(saved_areas(db, character, &edit.profile, &edit.expected_revision)?
        .is_some_and(|areas| edit.could_change(&areas)))
}

pub(crate) fn has_script_target(db: &Connection, character: i64, profile: &str, revision: &str, name: &str, clear: bool) -> Result<bool> {
    Ok(saved_areas(db, character, profile, revision)?.is_some_and(|areas| areas.iter().any(|area| {
        area.name == name && area.has_script.is_some_and(|assigned| !clear || assigned)
    })))
}

fn saved_areas(db: &Connection, character: i64, profile: &str, revision: &str) -> Result<Option<Vec<SavedArea>>> {
    let saved: Option<String> = db.query_row(
        "SELECT f.areas FROM training_frames f JOIN sroster_character c ON c.id=f.character
         AND c.installation_id=f.installation AND c.account_id IS f.account
         WHERE c.id=?1 AND f.area_revision=?2 AND f.profile=?3",
        params![character, revision, profile],
        |row| row.get::<_, Option<String>>(0),
    ).optional()?.flatten();
    saved.map(|raw| serde_json::from_str(&raw)).transpose().map_err(|_| {
        ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Saved training areas unavailable.")
    })
}

pub(crate) fn parameters(value: Value) -> Result<Value> {
    Ok(json!(Edit::parse(value)?))
}
