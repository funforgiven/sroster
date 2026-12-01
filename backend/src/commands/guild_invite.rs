use crate::{
    db::{ApiError, Result},
    telemetry::{hex_revision, label, trace_player},
};
use axum::http::StatusCode;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashSet;

pub(crate) const ACTION: &str = "invite_guild_member";

#[derive(Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Choice {
    player: String,
    expected_revision: String,
}

impl Choice {
    fn valid(&self) -> bool {
        trace_player(&self.player) && hex_revision(&self.expected_revision)
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Review {
    guild: String,
    player: String,
    expected_revision: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    guild: String,
    choices: Vec<Choice>,
}

pub(crate) fn observation(raw: &Value, guild: Option<&str>, reporter: &str) -> Option<Value> {
    let frame = Observation::deserialize(raw).ok()?;
    let reporter = reporter.to_lowercase();
    let mut names = HashSet::new();
    (Some(frame.guild.as_str()) == guild && frame.choices.len() <= 128
        && frame.choices.iter().all(|choice| {
            let name = choice.player.to_lowercase();
            choice.valid() && name != reporter && names.insert(name)
        }))
        .then(|| json!(frame))
}

pub(super) fn parameters(raw: Value) -> Result<Value> {
    let invalid = || ApiError(StatusCode::BAD_REQUEST, "Review the guild, player and current invitation choice.");
    let review: Review = serde_json::from_value(raw).map_err(|_| invalid())?;
    if !label(&review.guild, 120) || !trace_player(&review.player) || !hex_revision(&review.expected_revision) {
        return Err(invalid());
    }
    Ok(json!(review))
}

pub(super) fn enabled(parameters: &Value, report: &Value) -> bool {
    let Ok(review) = Review::deserialize(parameters) else { return false; };
    let Ok(frame) = Observation::deserialize(&report["guild_invite"]) else { return false; };
    report["dead"] == false && report["guild_can_invite"] == true
        && report["guild"] == review.guild && frame.guild == review.guild
        && frame.choices.into_iter().any(|choice| {
            choice.player == review.player && choice.expected_revision == review.expected_revision
        })
}

pub(super) fn pending(db: &Connection, character: i64) -> Result<bool> {
    Ok(db.prepare("SELECT 1 FROM gameplay_commands g JOIN command_accounts a ON a.command=g.id
         JOIN sroster_character c ON c.id=g.target AND c.account_id IS a.account
         WHERE g.target=?1 AND g.action=?2 AND g.status IN ('queued','dispatched') AND g.expires>unixepoch()")?
        .exists(params![character, ACTION])?)
}

#[cfg(test)]
mod tests;
