use crate::{
    db::{ApiError, Result},
    telemetry::{hex_revision, label},
};
use axum::http::StatusCode;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::num::NonZeroU32;

pub(crate) const ACTION: &str = "donate_guild_gp";

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Review {
    guild: String,
    expected_revision: String,
    skill_points: NonZeroU32,
}

impl Review {
    fn valid(&self) -> bool {
        label(&self.guild, 120) && hex_revision(&self.expected_revision)
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    guild: String,
    revision: String,
    available_sp: NonZeroU32,
}

pub(crate) fn observation(raw: &Value, guild: Option<&str>) -> Option<Value> {
    let read = Observation::deserialize(raw).ok()?;
    (Some(read.guild.as_str()) == guild && hex_revision(&read.revision)).then(|| json!(read))
}

pub(super) fn parameters(raw: Value) -> Result<Value> {
    let invalid = || ApiError(StatusCode::BAD_REQUEST, "Review the guild, observation and SP amount.");
    let donation: Review = serde_json::from_value(raw).map_err(|_| invalid())?;
    if !donation.valid() {
        return Err(invalid());
    }
    Ok(json!(donation))
}

pub(super) fn enabled(parameters: &Value, report: &Value) -> bool {
    let Ok(donation) = Review::deserialize(parameters) else { return false; };
    let Ok(frame) = Observation::deserialize(&report["guild_donation"]) else { return false; };
    report["dead"] == false && report["guild"] == donation.guild && donation.guild == frame.guild
        && donation.expected_revision == frame.revision && donation.skill_points <= frame.available_sp
}

pub(super) fn already_used(db: &Connection, character: i64, parameters: &Value) -> Result<bool> {
    // Dispatch is the point where Sroster can no longer tell if the game
    // spent the SP. Keep that review consumed unless the game rejected it.
    Ok(db.prepare("SELECT 1 FROM gameplay_commands g JOIN command_accounts a ON a.command=g.id
        JOIN sroster_character c ON c.id=g.target AND c.account_id IS a.account
        WHERE g.target=?1 AND g.action=?2
          AND ((g.status IN ('queued','dispatched') AND g.expires>unixepoch())
            OR (g.status IN ('dispatched','done') AND json_extract(g.parameters,'$.expected_revision')=?3))")?
        .exists(params![character, ACTION, parameters["expected_revision"].as_str()])?)
}

#[cfg(test)]
mod tests;
