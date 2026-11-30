use axum::{Json, extract::State, http::HeaderMap};
use serde::Serialize;

use crate::{auth, db::{App, Result}};

#[derive(Serialize)]
pub struct NextSteps {
    dismissed: bool,
}

pub async fn get(State(app): State<App>, headers: HeaderMap) -> Result<Json<NextSteps>> {
    let player = auth::user(&app, &headers).await?.id;
    let dismissed = app.db(move |db| {
        Ok(db.query_row(
            "SELECT EXISTS(SELECT 1 FROM roster_next_steps_dismissals WHERE player=?1)",
            [player],
            |row| row.get(0),
        )?)
    }).await?;
    Ok(Json(NextSteps { dismissed }))
}

pub async fn dismiss(State(app): State<App>, headers: HeaderMap) -> Result<Json<NextSteps>> {
    let player = auth::writer(&app, &headers).await?.id;
    app.db(move |db| {
        db.execute(
            "INSERT INTO roster_next_steps_dismissals(player,dismissed_at) VALUES(?1,unixepoch())
             ON CONFLICT(player) DO NOTHING",
            [player],
        )?;
        Ok(())
    }).await?;
    Ok(Json(NextSteps { dismissed: true }))
}

#[cfg(test)]
mod tests;
