use axum::{Json, extract::State, http::{HeaderMap, StatusCode}};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};

use crate::{auth, db::{ApiError, App, Result}};

const DAYS: [u8; 3] = [1, 3, 7];
const STYLES: [Style; 2] = [Style::Color, Style::Pulsing];

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Style {
    Color,
    Pulsing,
}

impl Style {
    fn label(self) -> &'static str {
        match self {
            Self::Color => "color",
            Self::Pulsing => "pulsing",
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    revision: i64,
    days: u8,
    style: Style,
}

#[derive(Serialize)]
pub struct Options {
    settings: Settings,
    days: [u8; 3],
    styles: [Style; 2],
}

fn options(settings: Settings) -> Options {
    Options { settings, days: DAYS, styles: STYLES }
}

fn load(db: &Connection, player: i64) -> Result<Settings> {
    let saved = db.query_row(
        "SELECT revision,days,style FROM expiry_warning_preferences WHERE player=?1",
        [player],
        |row| {
            let style: String = row.get(2)?;
            Ok(Settings { revision: row.get(0)?, days: row.get(1)?,
                style: if style == "pulsing" { Style::Pulsing } else { Style::Color } })
        },
    ).optional()?;
    Ok(saved.unwrap_or(Settings { revision: 0, days: DAYS[0], style: Style::Color }))
}

pub async fn get(State(app): State<App>, headers: HeaderMap) -> Result<Json<Options>> {
    let player = auth::user(&app, &headers).await?.id;
    Ok(Json(app.db(move |db| snapshot(db, player)).await?))
}

pub(crate) fn snapshot(db: &Connection, player: i64) -> Result<Options> {
    load(db, player).map(options)
}

pub async fn save(
    State(app): State<App>, headers: HeaderMap, Json(mut settings): Json<Settings>,
) -> Result<Json<Options>> {
    let player = auth::writer(&app, &headers).await?.id;
    if !DAYS.contains(&settings.days) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Choose a warning of 1, 3 or 7 days."));
    }
    let saved = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if load(&tx, player)?.revision != settings.revision {
            return Err(ApiError(StatusCode::CONFLICT, "Expiry warnings changed in another session."));
        }
        settings.revision += 1;
        tx.execute(
            "INSERT INTO expiry_warning_preferences(player,revision,days,style) VALUES(?1,?2,?3,?4)
             ON CONFLICT(player) DO UPDATE SET revision=excluded.revision,days=excluded.days,style=excluded.style",
            params![player, settings.revision, settings.days, settings.style.label()],
        )?;
        tx.commit()?;
        Ok(settings)
    }).await?;
    let _ = app.view_changes.send(crate::live::Change::ExpiryWarningPreferences(player));
    Ok(Json(options(saved)))
}

#[cfg(test)]
mod tests;
