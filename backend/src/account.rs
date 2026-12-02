pub mod characters;
pub mod deletion;
pub mod export;

use crate::{
    auth,
    db::{ApiError, App, Result},
};
use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, TransactionBehavior, params};
use serde::{Deserialize, Serialize};

#[derive(Serialize)]
pub struct Profile {
    nickname: String,
    display_name: String,
}

fn read(db: &Connection, player: i64) -> Result<Profile> {
    Ok(db.query_row(
        "SELECT coalesce(n.nickname,''),coalesce(n.nickname,p.display_name)
        FROM sroster_player p LEFT JOIN player_nicknames n ON n.player=p.id WHERE p.id=?1",
        [player],
        |r| {
            Ok(Profile {
                nickname: r.get(0)?,
                display_name: r.get(1)?,
            })
        },
    )?)
}

pub async fn profile(State(app): State<App>, headers: HeaderMap) -> Result<Json<Profile>> {
    let player = auth::user(&app, &headers).await?.id;
    Ok(Json(app.db(move |db| read(db, player)).await?))
}

#[derive(Deserialize)]
pub struct Rename {
    nickname: String,
    expected: String,
}

#[derive(Deserialize)]
pub struct ReplaceCode {
    expected: String,
}

pub async fn replace_friend_code(
    State(app): State<App>,
    headers: HeaderMap,
    Json(edit): Json<ReplaceCode>,
) -> Result<StatusCode> {
    let player = auth::writer(&app, &headers).await?.id;
    app.db(move |db| {
        let changed = db.execute(
            "UPDATE sroster_player SET friend_code=?1 WHERE id=?2 AND friend_code=?3",
            params![
                uuid::Uuid::new_v4().simple().to_string(),
                player,
                edit.expected
            ],
        )?;
        if changed == 0 {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "Your friend code already changed. Use the current code.",
            ));
        }
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

pub async fn rename(
    State(app): State<App>,
    headers: HeaderMap,
    Json(edit): Json<Rename>,
) -> Result<Json<Profile>> {
    let player = auth::writer(&app, &headers).await?.id;
    let name = edit.nickname.trim_matches(' ');
    if !name.is_empty()
        && (!(2..=24).contains(&name.chars().count())
            || !name
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '.' | '_' | '-')))
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Use 2–24 letters, digits, spaces, dots, underscores or hyphens.",
        ));
    }
    let name = name.to_owned();
    let (profile, changed) = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let current = read(&tx, player)?;
        if current.nickname == name {
            return Ok((current, false));
        }
        if current.nickname != edit.expected {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "Your nickname changed in another session.",
            ));
        }
        if name.is_empty() {
            tx.execute("DELETE FROM player_nicknames WHERE player=?1", [player])?;
        } else {
            tx.execute(
                "INSERT INTO player_nicknames(player,nickname) VALUES(?1,?2)
                ON CONFLICT(player) DO UPDATE SET nickname=excluded.nickname",
                params![player, name],
            )?;
        }
        let profile = read(&tx, player)?;
        tx.commit()?;
        Ok((profile, true))
    }).await?;
    if changed {
        let _ = app.view_changes.send(crate::live::Change::SharingNames);
    }
    Ok(Json(profile))
}

#[cfg(test)]
mod tests;
