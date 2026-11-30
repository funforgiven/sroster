use std::collections::BTreeSet;

use axum::http::StatusCode;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    db::{ApiError, Result},
    telemetry::{hex_revision, profile_name},
};

pub(crate) const ACTION: &str = "restore_profile_backup";
const MAX_CHOICES: usize = 32;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Backup {
    id: String,
    profile: String,
    date: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    revision: String,
    choices: Vec<Backup>,
}

pub(crate) fn project(value: &Value) -> Option<Value> {
    let catalog: Catalog = serde_json::from_value(value.clone()).ok()?;
    let mut ids = BTreeSet::new();
    if !hex_revision(&catalog.revision)
        || catalog.choices.len() > MAX_CHOICES
        || !catalog.choices.iter().all(|backup| {
            hex_revision(&backup.id)
                && ids.insert(backup.id.as_str())
                && profile_name(&backup.profile)
                && backup.date.len() == 10
                && NaiveDate::parse_from_str(&backup.date, "%Y-%m-%d")
                    .is_ok_and(|date| date.format("%Y-%m-%d").to_string() == backup.date)
        })
    {
        return None;
    }
    Some(json!(catalog))
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Restore {
    profile: String,
    expected_revision: String,
    backup_id: String,
}

impl Restore {
    pub(crate) fn parse(value: Value) -> Result<Self> {
        let invalid = || ApiError(StatusCode::BAD_REQUEST, "Invalid backup choice or profile revision.");
        let restore: Self = serde_json::from_value(value).map_err(|_| invalid())?;
        if !profile_name(&restore.profile)
            || !hex_revision(&restore.expected_revision)
            || !hex_revision(&restore.backup_id)
        {
            return Err(invalid());
        }
        Ok(restore)
    }

    pub(crate) fn matches(&self, report: &Value) -> bool {
        let backups = &report["profile_backups"];
        report["profile"].as_str() == Some(self.profile.as_str())
            && backups["revision"].as_str() == Some(self.expected_revision.as_str())
            && backups["choices"].as_array().is_some_and(|choices| {
                choices.iter().any(|choice| choice["id"].as_str() == Some(self.backup_id.as_str()))
            })
    }
}

#[cfg(test)]
mod tests;
