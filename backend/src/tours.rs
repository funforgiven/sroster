use std::collections::BTreeSet;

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

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
enum Tour {
    Roster,
    Character,
    WorldMap,
    History,
    Schedules,
    Notes,
    Items,
    Market,
    Overlay,
    Layouts,
    Alerts,
    Notifications,
    Installations,
    Account,
    Sharing,
}

#[derive(Default, Serialize)]
pub struct Progress {
    generation: i64,
    completed: BTreeSet<Tour>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Completion {
    generation: i64,
    tour: Tour,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reset {
    generation: i64,
}

fn load(db: &Connection, player: i64) -> Result<Progress> {
    let found = db.query_row(
        "SELECT generation,completed FROM tour_preferences WHERE player=?1",
        [player],
        |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
    ).optional()?;
    let Some((generation, completed)) = found else {
        return Ok(Progress::default());
    };
    let completed = serde_json::from_str(&completed).map_err(|_| {
        ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Tour progress unavailable.")
    })?;
    Ok(Progress { generation, completed })
}

pub async fn get(State(app): State<App>, headers: HeaderMap) -> Result<Json<Progress>> {
    let player = auth::user(&app, &headers).await?.id;
    Ok(Json(app.db(move |db| load(db, player)).await?))
}

async fn change(app: App, headers: HeaderMap, generation: i64, tour: Option<Tour>) -> Result<Json<Progress>> {
    let player = auth::writer(&app, &headers).await?.id;
    Ok(Json(app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut progress = load(&tx, player)?;
        if progress.generation != generation {
            return Err(ApiError(StatusCode::CONFLICT, "The tours were reset in another session."));
        }
        if let Some(tour) = tour {
            if !progress.completed.insert(tour) {
                return Ok(progress);
            }
        } else {
            progress.generation += 1;
            progress.completed.clear();
        }
        let completed = serde_json::to_string(&progress.completed).map_err(|_| {
            ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Tour progress unavailable.")
        })?;
        tx.execute(
            "INSERT INTO tour_preferences(player,generation,completed) VALUES(?1,?2,?3)
             ON CONFLICT(player) DO UPDATE SET generation=excluded.generation,completed=excluded.completed",
            params![player, progress.generation, completed],
        )?;
        tx.commit()?;
        Ok(progress)
    }).await?))
}

pub async fn complete(
    State(app): State<App>,
    headers: HeaderMap,
    Json(update): Json<Completion>,
) -> Result<Json<Progress>> {
    change(app, headers, update.generation, Some(update.tour)).await
}

pub async fn reset(
    State(app): State<App>,
    headers: HeaderMap,
    Json(update): Json<Reset>,
) -> Result<Json<Progress>> {
    change(app, headers, update.generation, None).await
}

#[cfg(test)]
mod tests;
