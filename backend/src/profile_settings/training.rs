use std::collections::BTreeSet;

use axum::http::StatusCode;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    db::{ApiError, Result},
    telemetry::{hex_revision, label, profile_name},
};

pub(crate) const EDIT_ACTION: &str = "edit_training_area";

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SavedArea {
    pub(super) name: String,
    enabled: bool,
    region: Option<u16>,
    x: Option<f64>,
    y: Option<f64>,
    z: Option<f64>,
    radius: Option<f64>,
    pick_radius: Option<f64>,
    has_script: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    radius_based: Option<bool>,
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
        match changes.operation {
            Operation::Create if count != 3 || changes.name.trim() != changes.name => Err(invalid()),
            Operation::Update if count == 0 => Err(invalid()),
            _ => Ok(edit),
        }
    }

    pub(crate) fn matches(&self, report: &Value) -> bool {
        report["profile"].as_str() == Some(self.profile.as_str())
            && report["training_area_edit_revision"].as_str() == Some(self.expected_revision.as_str())
    }

    fn could_change(&self, areas: &[SavedArea]) -> bool {
        let changes = &self.changes;
        match changes.operation {
            Operation::Create => {
                let name = changes.name.to_lowercase();
                areas.len() < 128 && !areas.iter().any(|area| area.name.to_lowercase() == name)
            }
            Operation::Update => areas.iter().find(|area| area.name == changes.name).is_some_and(|area| {
                area.radius_based == Some(true) && (
                    changes.position.as_ref().is_some_and(|position| {
                        (area.region, area.x, area.y, area.z)
                            != (Some(position.region), Some(position.x), Some(position.y), Some(position.z))
                    })
                    || changes.radius.is_some_and(|n| area.radius != Some(n))
                    || changes.pick_radius.is_some_and(|n| area.pick_radius != Some(n))
                )
            }),
        }
    }
}

pub(super) fn matches_saved_edit(db: &Connection, character: i64, parameters: &Value) -> Result<bool> {
    let edit = Edit::parse(parameters.clone())?;
    let saved: Option<String> = db.query_row(
        "SELECT f.areas FROM training_frames f JOIN sroster_character c ON c.id=f.character
         AND c.installation_id=f.installation AND c.account_id IS f.account
         WHERE c.id=?1 AND f.area_revision=?2 AND f.profile=?3",
        params![character, edit.expected_revision, edit.profile],
        |row| row.get::<_, Option<String>>(0),
    ).optional()?.flatten();
    let Some(saved) = saved else {
        return Ok(false);
    };
    let areas: Vec<SavedArea> = serde_json::from_str(&saved).map_err(|_| {
        ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Saved training areas unavailable.")
    })?;
    Ok(edit.could_change(&areas))
}

pub(crate) fn parameters(value: Value) -> Result<Value> {
    Ok(json!(Edit::parse(value)?))
}
