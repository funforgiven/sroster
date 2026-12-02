use std::collections::BTreeSet;

use axum::http::StatusCode;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    db::{ApiError, Result},
    roster::VISIBLE,
    telemetry::{hex_revision, label, profile_name},
};

pub(crate) const EDIT_ACTION: &str = "edit_training_flowers";
const SLOTS: usize = 5;
const ITEMS: [(&str, &str); 6] = [
    ("", "No flower"),
    ("ITEM_ETC_SUMMON_FLOWER_01", "Evil Scented Flower"),
    ("ITEM_ETC_SUMMON_FLOWER_02", "Illusion Flower"),
    ("ITEM_ETC_SUMMON_FLOWER_03", "Life Flower"),
    ("ITEM_ETC_SUMMON_FLOWER_04", "Energy Flower"),
    ("ITEM_ETC_SUMMON_FLOWER_05", "Whirling Snow Flower"),
];

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Choice {
    value: String,
    label: String,
}

pub(super) fn valid_choices(choices: &[Choice]) -> bool {
    let mut seen = BTreeSet::new();
    choices.len() < ITEMS.len() && choices.iter().all(|choice| {
        !choice.value.is_empty() && known_item(&choice.value) && seen.insert(choice.value.as_str())
            && choice.label.trim() == choice.label && label(&choice.label, 120)
    })
}

fn known_item(value: &str) -> bool {
    ITEMS.iter().any(|(code, _)| *code == value)
}

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Position {
    pub(crate) region: u16,
    pub(crate) x: f64,
    pub(crate) y: f64,
}

impl Position {
    fn valid(self) -> bool {
        self.region != 0 && self.x.abs() <= 1_000_000.0 && self.y.abs() <= 1_000_000.0
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Slot {
    enabled: bool,
    item: Option<String>,
    position: Option<Position>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct State {
    enabled: Option<bool>,
    slots: Option<[Option<Slot>; SLOTS]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    choices: Option<Vec<Choice>>,
}

impl State {
    pub(super) fn valid(&self) -> bool {
        self.choices.is_none() && (self.enabled.is_some() || self.slots.is_some()) && self.slots.as_ref().is_none_or(|slots| {
            slots.iter().flatten().all(|slot| {
                slot.item.as_deref().is_none_or(known_item) && slot.position.is_none_or(Position::valid)
            })
        })
    }

    pub(super) fn with_choices(mut self, mut choices: Option<Vec<Choice>>) -> Self {
        if let Some(choices) = choices.as_mut() {
            choices.sort_by(|left, right| left.value.cmp(&right.value));
        }
        self.choices = choices;
        self
    }

    pub(super) fn read(mut self) -> (Self, Value, &'static str) {
        let mut choices = vec![json!({"value":"","label":"No flower"})];
        let source = match self.choices.take() {
            None => {
                choices.extend(ITEMS.into_iter().skip(1).map(|(value, label)| json!({"value":value,"label":label})));
                "legacy"
            }
            Some(native) if native.is_empty() => "unavailable",
            Some(native) => {
                choices.extend(native.into_iter().map(|choice| json!(choice)));
                "native"
            }
        };
        (self, json!(choices), source)
    }
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Spot {
    Set { region: u16, x: f64, y: f64 },
    Clear {},
}

impl Spot {
    fn position(&self) -> Option<Position> {
        match *self {
            Self::Set { region, x, y } => Some(Position { region, x, y }),
            Self::Clear {} => None,
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct SlotEdit {
    slot: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    item: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    spot: Option<Spot>,
}

impl SlotEdit {
    fn valid(&self) -> bool {
        (1..=SLOTS).contains(&self.slot)
            && (self.enabled.is_some() || self.item.is_some() || self.spot.is_some())
            && self.item.as_deref().is_none_or(known_item)
            && self.spot.as_ref().and_then(Spot::position).is_none_or(Position::valid)
    }

    fn changes(&self, current: &Slot) -> bool {
        self.enabled.is_some_and(|value| value != current.enabled)
            || self.item.as_ref().is_some_and(|item| Some(item) != current.item.as_ref())
            || self.spot.as_ref().is_some_and(|spot| spot.position() != current.position)
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Changes {
    #[serde(skip_serializing_if = "Option::is_none")]
    enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    slots: Vec<SlotEdit>,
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
        let invalid = || ApiError(StatusCode::BAD_REQUEST, "Invalid flower configuration or revision.");
        let edit: Self = serde_json::from_value(value).map_err(|_| invalid())?;
        let mut seen = BTreeSet::new();
        if !profile_name(&edit.profile)
            || !hex_revision(&edit.expected_revision)
            || (edit.changes.enabled.is_none() && edit.changes.slots.is_empty())
            || edit.changes.slots.len() > SLOTS
            || !edit.changes.slots.iter().all(|slot| slot.valid() && seen.insert(slot.slot))
        {
            return Err(invalid());
        }
        Ok(edit)
    }

    pub(crate) fn matches(&self, report: &Value) -> bool {
        report["profile"].as_str() == Some(self.profile.as_str())
            && report["training_flowers_edit_revision"].as_str() == Some(self.expected_revision.as_str())
    }

    fn could_change(&self, state: &State) -> bool {
        if self.changes.enabled.is_some() && state.enabled.is_none() {
            return false;
        }
        let mut changed = self.changes.enabled.is_some() && self.changes.enabled != state.enabled;
        for edit in &self.changes.slots {
            let Some(slot) = state.slots.as_ref().and_then(|slots| slots[edit.slot - 1].as_ref()) else { return false };
            if edit.item.as_ref().is_some_and(|item| !item.is_empty() && slot.item.as_ref() != Some(item)
                && state.choices.as_ref().is_some_and(|choices| !choices.iter().any(|choice| &choice.value == item)))
            {
                return false;
            }
            changed |= edit.changes(slot);
        }
        changed
    }
}

pub(super) fn matches_saved_edit(db: &Connection, character: i64, parameters: &Value) -> Result<bool> {
    let edit = Edit::parse(parameters.clone())?;
    let raw: Option<String> = db.query_row(
        "SELECT f.flowers FROM training_frames f JOIN sroster_character c ON c.id=f.character
         AND c.installation_id=f.installation AND c.account_id IS f.account
         WHERE c.id=?1 AND f.flower_revision=?2 AND f.profile=?3",
        params![character, edit.expected_revision, edit.profile],
        |row| row.get::<_, Option<String>>(0),
    ).optional()?.flatten();
    let Some(raw) = raw else { return Ok(false) };
    let state: State = serde_json::from_str(&raw)
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Saved flower configuration unavailable."))?;
    Ok(edit.could_change(&state))
}

pub(crate) fn terrain_position(
    db: &Connection, viewer: i64, character: i64, profile: &str, slot: usize,
) -> Result<(String, Position)> {
    let unavailable = || ApiError(StatusCode::NOT_FOUND, "Flower spot unavailable.");
    if !profile_name(profile) || !(1..=SLOTS).contains(&slot) {
        return Err(unavailable());
    }
    let (server, raw): (String, String) = db.query_row(&format!(
        "SELECT c.server,f.flowers FROM sroster_character c
         JOIN sroster_installation i ON i.id=c.installation_id AND i.revoked_at IS NULL
         JOIN training_frames f ON f.character=c.id AND f.installation=i.id AND f.account IS c.account_id
             AND f.profile=json_extract(c.latest,'$.profile') AND f.profile=?3 AND f.flowers IS NOT NULL
         WHERE c.id=?2 AND {VISIBLE}"),
        params![viewer, character, profile], |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let state: State = serde_json::from_str(&raw)
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Saved flower configuration unavailable."))?;
    let position = state.slots.and_then(|slots| slots[slot - 1].as_ref().and_then(|slot| slot.position))
        .filter(|position| position.valid()).ok_or_else(unavailable)?;
    Ok((server, position))
}

#[cfg(test)]
mod tests;
