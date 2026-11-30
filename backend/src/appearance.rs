use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};

use crate::{
    auth,
    db::{ApiError, App, Result},
};

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum CharacterPage {
    #[default]
    Full,
    Simple,
}

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum IconStyle {
    #[default]
    Standard,
    SoftColor,
    ColorBadge,
}

impl IconStyle {
    fn as_str(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::SoftColor => "soft_color",
            Self::ColorBadge => "color_badge",
        }
    }

    fn from_db(value: &str) -> Self {
        match value {
            "soft_color" => Self::SoftColor,
            "color_badge" => Self::ColorBadge,
            _ => Self::Standard,
        }
    }
}

#[derive(Default, Serialize)]
pub struct Preferences {
    revision: i64,
    character_page: CharacterPage,
    icon_style: IconStyle,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppearanceUpdate {
    revision: i64,
    character_page: CharacterPage,
    icon_style: Option<IconStyle>,
}

fn load(db: &Connection, viewer: i64) -> Result<Preferences> {
    Ok(db
        .query_row(
            "SELECT revision,character_page,icon_style FROM appearance_preferences WHERE player=?1",
            [viewer],
            |row| {
                let page: String = row.get(1)?;
                let icon_style: String = row.get(2)?;
                Ok(Preferences {
                    revision: row.get(0)?,
                    character_page: if page == "simple" {
                        CharacterPage::Simple
                    } else {
                        CharacterPage::Full
                    },
                    icon_style: IconStyle::from_db(&icon_style),
                })
            },
        )
        .optional()?
        .unwrap_or_default())
}

pub async fn get(State(app): State<App>, headers: HeaderMap) -> Result<Json<Preferences>> {
    let viewer = auth::user(&app, &headers).await?.id;
    Ok(Json(app.db(move |db| load(db, viewer)).await?))
}

pub async fn save(
    State(app): State<App>,
    headers: HeaderMap,
    Json(value): Json<AppearanceUpdate>,
) -> Result<Json<Preferences>> {
    let viewer = auth::writer(&app, &headers).await?.id;
    let saved = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let current = load(&tx, viewer)?;
        if current.revision != value.revision {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "Appearance changed in another session. Reload your preferences.",
            ));
        }
        let next = Preferences {
            revision: current.revision + 1,
            character_page: value.character_page,
            icon_style: value.icon_style.unwrap_or(current.icon_style),
        };
        let page = match next.character_page {
            CharacterPage::Full => "full",
            CharacterPage::Simple => "simple",
        };
        tx.execute(
            "INSERT INTO appearance_preferences(player,revision,character_page,icon_style) VALUES(?1,?2,?3,?4)
             ON CONFLICT(player) DO UPDATE SET revision=excluded.revision,
             character_page=excluded.character_page,icon_style=excluded.icon_style",
            params![viewer, next.revision, page, next.icon_style.as_str()],
        )?;
        tx.commit()?;
        Ok(next)
    }).await?;
    Ok(Json(saved))
}

#[cfg(test)]
mod tests;
