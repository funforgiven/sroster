use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};

use crate::{auth, db::{ApiError, App, Result}};

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum CharacterPage {
    #[default]
    Full,
    Simple,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Preferences {
    revision: i64,
    character_page: CharacterPage,
}

fn load(db: &Connection, viewer: i64) -> Result<Preferences> {
    let saved = db.query_row(
        "SELECT revision,character_page FROM appearance_preferences WHERE player=?1",
        [viewer],
        |r| Ok((r.get(0)?,r.get::<_,String>(1)?)),
    ).optional()?;
    Ok(saved.map_or_else(Preferences::default, |(revision, page)| Preferences {
        revision,
        character_page: if page == "simple" { CharacterPage::Simple } else { CharacterPage::Full },
    }))
}

pub async fn get(State(app): State<App>, headers: HeaderMap) -> Result<Json<Preferences>> {
    let viewer = auth::user(&app, &headers).await?.id;
    Ok(Json(app.db(move |db| load(db, viewer)).await?))
}

pub async fn save(State(app): State<App>, headers: HeaderMap, Json(mut value): Json<Preferences>) -> Result<Json<Preferences>> {
    let viewer = auth::writer(&app, &headers).await?.id;
    let saved = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if load(&tx, viewer)?.revision != value.revision {
            return Err(ApiError(StatusCode::CONFLICT, "Appearance changed in another session. Reload your preferences."));
        }
        value.revision += 1;
        let page = match value.character_page {
            CharacterPage::Full => "full",
            CharacterPage::Simple => "simple",
        };
        tx.execute(
            "INSERT INTO appearance_preferences(player,revision,character_page) VALUES(?1,?2,?3)
             ON CONFLICT(player) DO UPDATE SET revision=excluded.revision,character_page=excluded.character_page",
            params![viewer, value.revision, page],
        )?;
        tx.commit()?;
        Ok(value)
    }).await?;
    Ok(Json(saved))
}

#[cfg(test)]
mod tests;
