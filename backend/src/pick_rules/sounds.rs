use super::*;
use crate::profile_settings::training::{LocalScript, valid_local_scripts};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Catalog {
    profile: String,
    choices: Vec<LocalScript>,
}

impl Catalog {
    pub(super) fn valid(&self) -> bool {
        profile_name(&self.profile) && valid_local_scripts(&self.choices)
    }
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Edit {
    Assign { id: String },
    Clear {},
}

impl Edit {
    pub(super) fn valid(&self) -> bool {
        match self {
            Self::Assign { id } => hex_revision(id),
            Self::Clear {} => true,
        }
    }

    pub(super) fn known_choice(&self, choices: &[LocalScript]) -> bool {
        match self {
            Self::Assign { id } => choices.iter().any(|choice| choice.id == id.as_str()),
            Self::Clear {} => true,
        }
    }
}

pub(super) fn store(db: &Connection, character: i64, catalog: Option<Catalog>) -> Result<()> {
    let Some(catalog) = catalog else {
        db.execute("DELETE FROM pick_rule_sound_catalogs WHERE character=?1", [character])?;
        return Ok(());
    };
    let advertised = db.prepare("SELECT 1 FROM sroster_character WHERE id=?1
        AND json_extract(latest,'$.pick_rules_sound_edit')=1 AND json_extract(latest,'$.profile')=?2")?
        .exists(params![character, catalog.profile])?;
    if !advertised {
        return Err(ApiError(StatusCode::CONFLICT, "Pick Filter sound choices do not match the active profile."));
    }
    db.execute(
        "INSERT INTO pick_rule_sound_catalogs(character,profile,choices) VALUES(?1,?2,?3)
         ON CONFLICT(character) DO UPDATE SET profile=excluded.profile,choices=excluded.choices",
        params![character, catalog.profile, json!(catalog.choices).to_string()],
    )?;
    Ok(())
}

pub(super) fn raw_choices(db: &Connection, character: i64, profile: &str) -> Result<Option<String>> {
    Ok(db.query_row(
        "SELECT s.choices FROM pick_rule_sound_catalogs s JOIN pick_rule_frames f ON f.character=s.character
         JOIN sroster_character c ON c.id=f.character AND c.installation_id=f.installation AND c.account_id IS f.account
         WHERE c.id=?1 AND s.profile=?2 AND json_extract(c.latest,'$.profile')=?2
            AND json_extract(c.latest,'$.pick_rules_sound_edit')=1
            AND f.revision=json_extract(c.latest,'$.pick_rules_revision')",
        params![character, profile], |row| row.get(0),
    ).optional()?)
}

pub(super) fn choices(db: &Connection, character: i64, profile: &str) -> Result<Option<Vec<LocalScript>>> {
    let raw = raw_choices(db, character, profile)?;
    raw.as_deref().map(serde_json::from_str).transpose()
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Pick Filter sound choices unavailable."))
}
