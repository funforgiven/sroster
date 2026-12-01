use axum::http::StatusCode;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{db::{ApiError, Result}, sharing::permissions, telemetry::hex_revision};

use super::training::{LocalScript, valid_local_scripts};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ScriptFrame {
    assigned: bool,
    revision: Option<String>,
    local_scripts: Option<Vec<LocalScript>>,
}

impl ScriptFrame {
    pub(super) fn valid(&self) -> bool {
        self.revision.as_deref().is_none_or(hex_revision)
            && self.revision.is_some() == self.local_scripts.is_some()
            && self.local_scripts.as_deref().is_none_or(valid_local_scripts)
    }
}

pub(super) fn write(db: &Connection, character: i64, script: Option<ScriptFrame>) -> Result<()> {
    let Some(script) = script else {
        db.execute("DELETE FROM lure_script_frames WHERE character=?1", [character])?;
        return Ok(());
    };
    if let Some(revision) = &script.revision
        && !db.prepare("SELECT 1 FROM sroster_character WHERE id=?1 AND json_extract(latest,'$.lure_script_revision')=?2")?
            .exists(params![character, revision])?
    {
        return Err(ApiError(StatusCode::CONFLICT, "Lure script settings do not match the latest publisher revision."));
    }
    db.execute(
        "INSERT INTO lure_script_frames(character,assigned,revision,choices) VALUES(?1,?2,?3,?4)
         ON CONFLICT(character) DO UPDATE SET assigned=excluded.assigned,revision=excluded.revision,choices=excluded.choices",
        params![character, script.assigned, script.revision, script.local_scripts.map(|rows| json!(rows).to_string())],
    )?;
    Ok(())
}

pub(super) fn read(db: &Connection, viewer: i64, character: i64) -> Result<Option<Value>> {
    let row = db.query_row(&format!(
        "SELECT s.assigned,s.revision,s.choices,COALESCE({edit_scope} AND
             s.revision=json_extract(c.latest,'$.lure_script_revision') AND unixepoch(c.received_at)>=unixepoch()-90
             AND EXISTS(SELECT 1 FROM sroster_installation i WHERE i.id=f.installation AND i.revoked_at IS NULL),0)
         FROM lure_script_frames s JOIN attack_frames f ON f.character=s.character
         JOIN sroster_character c ON c.id=f.character AND c.installation_id=f.installation AND c.account_id IS f.account
         WHERE c.id=?2 AND f.profile=json_extract(c.latest,'$.profile')",
        edit_scope=permissions::write_scope(&[permissions::ATTACK])),
        params![viewer, character],
        |r| Ok((r.get::<_, bool>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, bool>(3)?)),
    ).optional()?;
    let Some((assigned, revision, choices, editable)) = row else { return Ok(None); };
    let local_scripts = if editable {
        choices.as_deref().map(serde_json::from_str::<Value>).transpose().map_err(|_| {
            ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Local lure scripts unavailable.")
        })?
    } else { None };
    Ok(Some(json!({"assigned":assigned,"revision":revision.filter(|_| editable),"local_scripts":local_scripts})))
}

pub(crate) fn matches_script(db: &Connection, character: i64, profile: &str, revision: &str, local: Option<&str>) -> Result<bool> {
    Ok(db.prepare(
        "SELECT 1 FROM lure_script_frames s JOIN attack_frames f ON f.character=s.character
         JOIN sroster_character c ON c.id=f.character AND c.installation_id=f.installation AND c.account_id IS f.account
         WHERE c.id=?1 AND f.profile=?2 AND s.revision=?3 AND
         CASE WHEN ?4 IS NULL THEN s.assigned ELSE
           EXISTS(SELECT 1 FROM json_each(s.choices) WHERE json_extract(value,'$.id')=?4) END",
    )?.exists(params![character, profile, revision, local])?)
}
