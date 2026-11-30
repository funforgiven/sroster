use crate::{
    auth,
    db::{ApiError, App, Result},
};
use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
};
use chrono::{DateTime, Timelike, Utc};
use chrono_tz::Tz;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashSet;

const EXCEPTIONS: &[&str] = &["death", "game_disconnect", "gm", "gm_message", "attack", "unique", "reminder"];

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    revision: i64,
    enabled: bool,
    timezone: String,
    starts: u16,
    ends: u16,
    exceptions: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            revision: 0,
            enabled: false,
            timezone: "UTC".into(),
            starts: 22 * 60,
            ends: 7 * 60,
            exceptions: Vec::new(),
        }
    }
}

fn read(db: &Connection, player: i64) -> Result<Settings> {
    let row: Option<(i64, bool, String, u16, u16, String)> = db.query_row(
        "SELECT revision,enabled,timezone,starts,ends,exceptions FROM alert_quiet_hours WHERE player=?1",
        [player], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?)),
    ).optional()?;
    let Some((revision, enabled, timezone, starts, ends, raw)) = row else {
        return Ok(Settings::default());
    };
    let exceptions = serde_json::from_str(&raw).map_err(|_| settings_unavailable())?;
    Ok(Settings { revision, enabled, timezone, starts, ends, exceptions })
}

fn settings_unavailable() -> ApiError {
    ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Quiet hours unavailable.")
}

impl Settings {
    fn permits(&self, kind: &str, timestamp: i64) -> Result<bool> {
        if !self.enabled || self.exceptions.iter().any(|exception| exception == kind) {
            return Ok(true);
        }
        let timezone = self.timezone.parse::<Tz>().map_err(|_| settings_unavailable())?;
        let local = DateTime::<Utc>::from_timestamp(timestamp, 0)
            .ok_or_else(settings_unavailable)?.with_timezone(&timezone);
        let minute = (local.hour() * 60 + local.minute()) as u16;
        let quiet = if self.starts < self.ends {
            (self.starts..self.ends).contains(&minute)
        } else {
            minute >= self.starts || minute < self.ends
        };
        Ok(!quiet)
    }
}

pub(super) fn permits(db: &Connection, player: i64, kind: &str, timestamp: i64) -> Result<bool> {
    read(db, player)?.permits(kind, timestamp)
}

fn response(settings: Settings) -> Result<Json<Value>> {
    let quiet_now = !settings.permits("", Utc::now().timestamp())?;
    Ok(Json(json!({"settings":settings,"available_exceptions":EXCEPTIONS,"quiet_now":quiet_now})))
}

pub async fn get(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let player = auth::user(&app, &headers).await?.id;
    response(app.db(move |db| read(db, player)).await?)
}

pub async fn save(
    State(app): State<App>, headers: HeaderMap, Json(mut edit): Json<Settings>,
) -> Result<Json<Value>> {
    let player = auth::writer(&app, &headers).await?.id;
    let mut unique = HashSet::new();
    if edit.timezone.parse::<Tz>().is_err() || edit.starts >= 1440 || edit.ends >= 1440
        || (edit.enabled && edit.starts == edit.ends)
        || edit.exceptions.iter().any(|kind| !EXCEPTIONS.contains(&kind.as_str()) || !unique.insert(kind))
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Choose a time zone, distinct start and end times, and valid exceptions.",
        ));
    }
    let edit = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if read(&tx, player)?.revision != edit.revision {
            return Err(ApiError(StatusCode::CONFLICT, "Quiet hours changed in another browser."));
        }
        edit.revision += 1;
        tx.execute(
            "INSERT INTO alert_quiet_hours(player,revision,enabled,timezone,starts,ends,exceptions)
             VALUES(?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(player) DO UPDATE SET revision=excluded.revision,
             enabled=excluded.enabled,timezone=excluded.timezone,starts=excluded.starts,ends=excluded.ends,exceptions=excluded.exceptions",
            params![player,edit.revision,edit.enabled,edit.timezone,edit.starts,edit.ends,json!(edit.exceptions).to_string()],
        )?;
        tx.commit()?;
        Ok(edit)
    }).await?;
    response(edit)
}

#[cfg(test)]
mod tests;
