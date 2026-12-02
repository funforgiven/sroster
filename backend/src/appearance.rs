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
    live::Change,
    locale::Locale,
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

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Theme {
    Light,
    Dark,
    #[default]
    System,
}

impl Theme {
    fn as_str(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::System => "system",
        }
    }

    fn from_db(value: &str) -> Self {
        match value {
            "light" => Self::Light,
            "dark" => Self::Dark,
            _ => Self::System,
        }
    }
}

#[derive(Default, Serialize)]
pub struct Preferences {
    revision: i64,
    character_page: CharacterPage,
    icon_style: IconStyle,
    theme: Theme,
    #[serde(skip_serializing_if = "Option::is_none")]
    locale: Option<Locale>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    alchemy_show_all_items: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppearanceUpdate {
    revision: i64,
    character_page: Option<CharacterPage>,
    icon_style: Option<IconStyle>,
    theme: Option<Theme>,
    locale: Option<Locale>,
    alchemy_show_all_items: Option<bool>,
}

pub(crate) fn snapshot(db: &Connection, viewer: i64) -> Result<Preferences> {
    Ok(db
        .query_row(
            "SELECT revision,character_page,icon_style,theme,locale,alchemy_show_all_items FROM appearance_preferences WHERE player=?1",
            [viewer],
            |row| {
                let page: String = row.get(1)?;
                let icon_style: String = row.get(2)?;
                let theme: String = row.get(3)?;
                Ok(Preferences {
                    revision: row.get(0)?,
                    character_page: if page == "simple" {
                        CharacterPage::Simple
                    } else {
                        CharacterPage::Full
                    },
                    icon_style: IconStyle::from_db(&icon_style),
                    theme: Theme::from_db(&theme),
                    locale: row.get::<_, Option<String>>(4)?.as_deref().and_then(Locale::parse),
                    alchemy_show_all_items: row.get(5)?,
                })
            },
        )
        .optional()?
        .unwrap_or_default())
}

pub async fn get(State(app): State<App>, headers: HeaderMap) -> Result<Json<Preferences>> {
    let viewer = auth::user(&app, &headers).await?.id;
    Ok(Json(app.db(move |db| snapshot(db, viewer)).await?))
}

pub async fn save(
    State(app): State<App>,
    headers: HeaderMap,
    Json(value): Json<AppearanceUpdate>,
) -> Result<Json<Preferences>> {
    let viewer = auth::writer(&app, &headers).await?.id;
    if value.character_page.is_none() && value.icon_style.is_none() && value.theme.is_none() && value.locale.is_none()
        && value.alchemy_show_all_items.is_none()
    {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Choose an appearance setting to update."));
    }
    let saved = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let current = snapshot(&tx, viewer)?;
        if current.revision != value.revision {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "Appearance changed in another session. Reload your preferences.",
            ));
        }
        let next = Preferences {
            revision: current.revision + 1,
            character_page: value.character_page.unwrap_or(current.character_page),
            icon_style: value.icon_style.unwrap_or(current.icon_style),
            theme: value.theme.unwrap_or(current.theme),
            locale: value.locale.or(current.locale),
            alchemy_show_all_items: value.alchemy_show_all_items.unwrap_or(current.alchemy_show_all_items),
        };
        let page = match next.character_page {
            CharacterPage::Full => "full",
            CharacterPage::Simple => "simple",
        };
        tx.execute(
            "INSERT INTO appearance_preferences(player,revision,character_page,icon_style,theme,locale,alchemy_show_all_items)
             VALUES(?1,?2,?3,?4,?5,?6,?7)
             ON CONFLICT(player) DO UPDATE SET revision=excluded.revision,
             character_page=excluded.character_page,icon_style=excluded.icon_style,theme=excluded.theme,locale=excluded.locale,
             alchemy_show_all_items=excluded.alchemy_show_all_items",
            params![viewer, next.revision, page, next.icon_style.as_str(), next.theme.as_str(), next.locale.map(Locale::tag),
                next.alchemy_show_all_items],
        )?;
        tx.commit()?;
        Ok(next)
    }).await?;
    let _ = app.view_changes.send(Change::Appearance(viewer));
    Ok(Json(saved))
}

#[cfg(test)]
mod tests;
