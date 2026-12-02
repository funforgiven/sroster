use std::{collections::HashMap, sync::{Arc, Mutex}, time::{Duration, Instant}};

use axum::{Json, extract::{Path, State, rejection::JsonRejection}, http::{HeaderMap, StatusCode}};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use rand::RngCore;
use ring::hmac;
use rusqlite::{Connection, TransactionBehavior, params};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{auth, db::{ApiError, App, Result}, profile_settings::Panel, telemetry::{hex_revision, profile_name}};

const LIFETIME: Duration = Duration::from_secs(60);
const MAX_PENDING: usize = 256;

struct Pending {
    password: String,
    session: String,
    until: Instant,
}

pub(crate) struct Secrets {
    pending: Mutex<HashMap<String, Pending>>,
    proof_key: hmac::Key,
}

impl Secrets {
    pub(crate) fn new() -> Self {
        let mut key = [0u8; 32];
        rand::rngs::OsRng.fill_bytes(&mut key);
        Self { pending: Mutex::default(), proof_key: hmac::Key::new(hmac::HMAC_SHA256, &key) }
    }

    fn proof(&self, request: Uuid, password: &str) -> String {
        let mut context = hmac::Context::with_key(&self.proof_key);
        context.update(request.as_bytes());
        context.update(password.as_bytes());
        URL_SAFE_NO_PAD.encode(context.sign().as_ref())
    }

    fn insert(&self, command: String, entry: Pending) -> Result<()> {
        let mut pending = self.pending.lock().map_err(|_| unavailable())?;
        pending.retain(|_, item| item.until > Instant::now());
        if pending.len() >= MAX_PENDING {
            return Err(ApiError(StatusCode::TOO_MANY_REQUESTS, "Wait for pending matching password changes."));
        }
        pending.insert(command, entry);
        Ok(())
    }

    pub(super) fn discard(&self, command: &str) {
        if let Ok(mut pending) = self.pending.lock() { pending.remove(command); }
    }

    pub(super) fn take(&self, db: &Connection, command: &str, actor: i64) -> Result<Option<String>> {
        let pending = self.pending.lock().map_err(|_| unavailable())?.remove(command);
        let Some(entry) = pending.filter(|entry| entry.until > Instant::now()) else { return Ok(None); };
        let authorized: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM web_sessions s
            LEFT JOIN dashboard_pins p ON p.player=s.player LEFT JOIN dashboard_unlocks u ON u.session=s.digest
            WHERE s.digest=?1 AND s.player=?2 AND s.expires>unixepoch() AND (p.player IS NULL OR u.session IS NOT NULL))",
            params![entry.session,actor], |row| row.get(0))?;
        Ok(authorized.then_some(entry.password))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum MatchingPanel { Party, Academy }

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    panel: MatchingPanel,
    request_id: Uuid,
    profile: String,
    expected_revision: String,
    password: String,
}

fn invalid() -> ApiError { ApiError(StatusCode::BAD_REQUEST, "Invalid matching password change.") }
fn unavailable() -> ApiError { ApiError(StatusCode::SERVICE_UNAVAILABLE, "Matching password change unavailable.") }

pub(crate) fn revision_key(panel: Panel) -> Option<&'static str> {
    match panel {
        Panel::Party => Some("party_password_revision"),
        Panel::Academy => Some("academy_password_revision"),
        _ => None,
    }
}

pub(super) fn is_edit(parameters: &Value) -> bool {
    matches!(parameters["password_change"].as_str(), Some("replace" | "clear"))
}

pub(super) fn enabled(panel: Panel, parameters: &Value, latest: &Value) -> bool {
    revision_key(panel).is_some_and(|key| {
        latest[key].as_str().is_some_and(|revision| parameters["expected_revision"].as_str() == Some(revision))
            && latest["profile"].as_str().is_some_and(|profile| parameters["profile"].as_str() == Some(profile))
    })
}

pub(super) fn matches_frame(db: &Connection, action: &str, character: i64, parameters: &Value) -> Result<bool> {
    let (table, revision, status, switch) = match action {
        "set_party" => ("party_settings_frames", "$.party_edit_revision", "$.\"party.password_status\"", "$.\"party.Require Password\""),
        "set_academy" => ("academy_settings_frames", "$.academy_edit_revision", "$.\"academy.password_status\"", "$.\"academy.Matching Require Password\""),
        _ => return Ok(false),
    };
    let mut stmt = db.prepare(&format!("SELECT 1 FROM {table} f JOIN sroster_character c ON c.id=f.character
        AND c.installation_id=f.installation AND c.account_id IS f.account
        WHERE c.id=?1 AND f.profile=?2 AND f.revision=json_extract(c.latest,?6)
          AND json_extract(f.settings,?3) IN ('configured','missing')
          AND (?5!='clear' OR (json_extract(f.settings,?3)='configured' AND json_type(f.settings,?4)='false'))"))?;
    Ok(stmt.exists(params![character,parameters["profile"].as_str(),status,switch,parameters["password_change"].as_str(),revision])?)
}

pub async fn queue(State(app): State<App>, Path(character): Path<i64>, headers: HeaderMap,
    input: std::result::Result<Json<Edit>, JsonRejection>,
) -> Result<(StatusCode, Json<Value>)> {
    let user = auth::writer(&app, &headers).await?;
    let Json(edit) = input.map_err(|_| invalid())?;
    if edit.request_id.get_version_num() != 4 || !profile_name(&edit.profile) || !hex_revision(&edit.expected_revision)
        || edit.password.encode_utf16().count() > 64 || edit.password.chars().any(char::is_control)
        || (!edit.password.is_empty() && edit.password.trim().is_empty())
    {
        return Err(invalid());
    }
    let action = match edit.panel { MatchingPanel::Party => "set_party", MatchingPanel::Academy => "set_academy" };
    let secrets = Arc::clone(&app.matching_passwords);
    let measurements = Arc::clone(&app.live_measurements);
    let runtime = tokio::runtime::Handle::current();
    let id = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let prior = tx.prepare("SELECT 1 FROM gameplay_commands WHERE actor=?1 AND request_id=?2")?
            .exists(params![user.id,edit.request_id.to_string()])?;
        let parameters = json!({"profile":edit.profile,"expected_revision":edit.expected_revision,
            "password_change":if edit.password.is_empty() { "clear" } else { "replace" },
            "password_proof":secrets.proof(edit.request_id, &edit.password)});
        let id = super::enqueue(&tx, &measurements, user.id, character, action, edit.request_id, &parameters)?;
        if prior { tx.commit()?; return Ok(id); }
        let until = Instant::now() + LIFETIME;
        secrets.insert(id.clone(), Pending { password: edit.password, session: user.session_digest().to_owned(), until })?;
        if let Err(error) = tx.commit() {
            secrets.discard(&id);
            return Err(error.into());
        }
        let expired = id.clone();
        runtime.spawn(async move {
            tokio::time::sleep_until(until.into()).await;
            secrets.discard(&expired);
        });
        Ok(id)
    }).await?;
    super::notify_changed(&app, [character]);
    Ok((StatusCode::ACCEPTED, Json(json!({"id":id}))))
}

#[cfg(test)]
mod tests;
