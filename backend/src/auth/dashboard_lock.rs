use super::{User, csrf_user, writer};
use crate::db::{ApiError, App, Result};
use argon2::{
    Argon2,
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
};
use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
};
use rand::rngs::OsRng;
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use serde::Deserialize;
use tokio::sync::Semaphore;

// Keep memory-hard checks off the runtime and out of SQLite write transactions.
static HASH_SLOTS: Semaphore = Semaphore::const_new(2);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    pin: String,
}

fn throttled() -> ApiError {
    ApiError(
        StatusCode::TOO_MANY_REQUESTS,
        "Too many PIN attempts. Try again later.",
    )
}
fn missing() -> ApiError {
    ApiError(StatusCode::CONFLICT, "No dashboard PIN is configured.")
}
fn invalid() -> ApiError {
    ApiError(StatusCode::FORBIDDEN, "PIN verification failed.")
}
fn unavailable() -> ApiError {
    ApiError(
        StatusCode::INTERNAL_SERVER_ERROR,
        "PIN verification is unavailable.",
    )
}
fn validate(pin: &str) -> Result<()> {
    if !(4..=8).contains(&pin.len()) || !pin.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Use 4 to 8 digits."));
    }
    Ok(())
}

pub async fn setup(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<Input>,
) -> Result<StatusCode> {
    let user = writer(&app, &headers).await?;
    validate(&input.pin)?;
    let exists = || {
        ApiError(
            StatusCode::CONFLICT,
            "A dashboard PIN is already configured.",
        )
    };
    if user.pin_configured {
        return Err(exists());
    }
    let slot = HASH_SLOTS.try_acquire().map_err(|_| throttled())?;
    let hash = tokio::task::spawn_blocking(move || {
        let _slot = slot;
        Argon2::default()
            .hash_password(input.pin.as_bytes(), &SaltString::generate(&mut OsRng))
            .map(|p| p.to_string())
            .map_err(|_| unavailable())
    })
    .await
    .map_err(|_| unavailable())??;
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let changed = tx.execute(
            "INSERT INTO dashboard_pins(player,encoded) SELECT player,?2 FROM web_sessions
             WHERE digest=?1 AND expires>unixepoch() ON CONFLICT(player) DO NOTHING",
            params![user.session, hash],
        )?;
        if changed == 0 {
            return Err(exists());
        }
        // Existing, independent sessions keep their previous access. This one
        // locks now. Sessions created after setup require a PIN to write.
        tx.execute(
            "INSERT INTO dashboard_unlocks(session) SELECT digest FROM web_sessions
             WHERE player=?1 AND digest!=?2 AND expires>unixepoch()",
            params![user.id, user.session],
        )?;
        crate::commands::withdraw_browser_commands(&tx, user.session_digest())?;
        tx.commit()?;
        Ok(())
    })
    .await?;
    app.notify();
    Ok(StatusCode::NO_CONTENT)
}

pub async fn lock(State(app): State<App>, headers: HeaderMap) -> Result<StatusCode> {
    let user = csrf_user(&app, &headers).await?;
    if !user.pin_configured {
        return Err(missing());
    }
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "DELETE FROM dashboard_unlocks WHERE session=?1",
            [user.session_digest()],
        )?;
        crate::commands::withdraw_browser_commands(&tx, user.session_digest())?;
        tx.commit()?;
        Ok(())
    })
    .await?;
    app.notify();
    Ok(StatusCode::NO_CONTENT)
}

async fn verify(app: &App, user: User, pin: String, remove: bool) -> Result<()> {
    validate(&pin)?;
    let slot = HASH_SLOTS.try_acquire().map_err(|_| throttled())?;
    let player = user.id;
    // Reserve the attempt before hashing. The account-wide limit also covers
    // concurrent submissions and fresh OIDC sessions.
    let hash = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (hash, failures, waiting): (String, i64, bool) = tx.query_row(
            "SELECT encoded,failures,next_try>unixepoch() FROM dashboard_pins WHERE player=?1",
            [player],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        ).optional()?.ok_or_else(missing)?;
        if waiting {
            return Err(throttled());
        }
        let pause = if failures < 4 { 0 } else { 30 * 2_i64.pow((failures - 4).min(5) as u32) };
        tx.execute(
            "UPDATE dashboard_pins SET failures=min(failures+1,10),next_try=unixepoch()+?2 WHERE player=?1",
            params![player, pause],
        )?;
        tx.commit()?;
        Ok(hash)
    }).await?;
    let verified = tokio::task::spawn_blocking(move || -> Result<String> {
        let _slot = slot;
        let parsed = PasswordHash::new(&hash).map_err(|_| unavailable())?;
        Argon2::default()
            .verify_password(pin.as_bytes(), &parsed)
            .map_err(|_| invalid())?;
        Ok(hash)
    })
    .await
    .map_err(|_| unavailable())??;
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let valid: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM web_sessions s JOIN dashboard_pins p ON p.player=s.player
             WHERE s.digest=?1 AND s.player=?2 AND s.expires>unixepoch() AND p.encoded=?3)",
            params![user.session, player, verified],
            |r| r.get(0),
        )?;
        if !valid {
            return Err(invalid());
        }
        if remove {
            // Removing the account PIN must not silently unlock a screen that
            // another session was deliberately displaying in read-only mode.
            tx.execute(
                "DELETE FROM web_sessions WHERE player=?1 AND digest!=?2
                 AND NOT EXISTS (SELECT 1 FROM dashboard_unlocks u WHERE u.session=web_sessions.digest)",
                params![player, user.session],
            )?;
            tx.execute("DELETE FROM dashboard_unlocks WHERE session IN (SELECT digest FROM web_sessions WHERE player=?1)", [player])?;
            tx.execute("DELETE FROM dashboard_pins WHERE player=?1", [player])?;
        } else {
            tx.execute("INSERT OR IGNORE INTO dashboard_unlocks(session) VALUES(?1)", [user.session])?;
            tx.execute("UPDATE dashboard_pins SET failures=0,next_try=0 WHERE player=?1", [player])?;
        }
        tx.commit()?;
        Ok(())
    }).await?;
    app.notify();
    Ok(())
}

pub async fn unlock(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<Input>,
) -> Result<StatusCode> {
    let user = csrf_user(&app, &headers).await?;
    verify(&app, user, input.pin, false).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn remove(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<Input>,
) -> Result<StatusCode> {
    let user = writer(&app, &headers).await?;
    verify(&app, user, input.pin, true).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests;
