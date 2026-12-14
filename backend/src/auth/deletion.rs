use super::{
    Prompt, User, authorization_url, client, cookie, digest, issuer, random, read_cookie,
    unauthenticated, user, writer,
};
use crate::db::{ApiError, App, Result};
use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Redirect, Response},
};
use openidconnect::PkceCodeChallenge;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde_json::{Value, json};

const VERIFY_PATH: &str = "/api/account/delete";
const PROOF_COOKIE: &str = "sroster_delete_proof";
const PROOF_LIFETIME: u32 = 300;
const ATTEMPT_LIFETIME: u32 = 600;

pub(crate) fn live_unlocked(db: &Connection, session: &str) -> Result<(i64, String, String)> {
    let (id, issuer, subject, locked): (i64, String, String, bool) = db.query_row(
        "SELECT p.id,p.issuer,p.subject,pin.player IS NOT NULL AND u.session IS NULL
         FROM web_sessions s JOIN sroster_player p ON p.id=s.player
         LEFT JOIN dashboard_pins pin ON pin.player=p.id
         LEFT JOIN dashboard_unlocks u ON u.session=s.digest
         WHERE s.digest=?1 AND s.expires>unixepoch()",
        [session],
        |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?)),
    ).optional()?.ok_or_else(unauthenticated)?;
    if locked {
        return Err(ApiError(StatusCode::LOCKED, "Unlock your dashboard first."));
    }
    Ok((id, issuer, subject))
}

pub async fn start(State(app): State<App>, headers: HeaderMap) -> Result<Response> {
    let viewer = writer(&app, &headers).await?;
    let (client, _) = client(&app).await?;
    let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
    let (url, state, nonce) = authorization_url(&client, challenge, Prompt::Reauthenticate);
    let binding = random();
    let hash = digest(&binding);
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        live_unlocked(&tx, &viewer.session)?;
        tx.execute(
            "DELETE FROM oidc_deletion_attempts WHERE expires<=unixepoch() OR session=?1",
            [&viewer.session],
        )?;
        tx.execute(
            "DELETE FROM account_deletion_proofs WHERE expires<=unixepoch() OR session=?1",
            [&viewer.session],
        )?;
        tx.execute(
            "INSERT INTO oidc_deletion_attempts(digest,state,nonce,verifier,session,started,expires)
             VALUES(?1,?2,?3,?4,?5,unixepoch(),unixepoch()+?6)",
            params![hash,state.secret(),nonce.secret(),verifier.secret(),viewer.session,ATTEMPT_LIFETIME],
        )?;
        tx.commit()?;
        Ok(())
    }).await?;
    let mut response = Json(json!({"authorization_url":url.as_str()})).into_response();
    response.headers_mut().append(
        header::SET_COOKIE,
        cookie(&app, "sroster_login", &binding, ATTEMPT_LIFETIME, "/auth"),
    );
    Ok(response)
}

pub(super) fn consume_attempt(
    db: &Connection,
    hash: &str,
    state: &str,
) -> Result<Option<(String, String, String, i64)>> {
    Ok(db.query_row(
        "DELETE FROM oidc_deletion_attempts WHERE digest=?1 AND state=?2 AND expires>unixepoch()
         RETURNING nonce,verifier,session,started",
        params![hash,state],
        |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?)),
    ).optional()?)
}

fn fresh(authentication_time: Option<i64>, started: i64, now: i64) -> bool {
    const CLOCK_SKEW: i64 = 15;
    authentication_time.is_some_and(|time| {
        (started - CLOCK_SKEW..=now + CLOCK_SKEW).contains(&time)
            && time >= now - i64::from(ATTEMPT_LIFETIME)
    })
}

pub(super) fn verification_failed(app: &App) -> Response {
    let mut response = Redirect::to("/account?delete_verification=failed").into_response();
    response.headers_mut().append(
        header::SET_COOKIE,
        cookie(app, "sroster_login", "", 0, "/auth"),
    );
    response
}

pub(super) async fn finish_verification(
    app: &App,
    headers: &HeaderMap,
    session: String,
    started: i64,
    subject: String,
    authentication_time: Option<i64>,
) -> Result<Response> {
    let browser = read_cookie(headers, "sroster_session").map(|token| digest(&token));
    if browser.as_deref() != Some(session.as_str())
        || !fresh(authentication_time, started, chrono::Utc::now().timestamp())
    {
        return Ok(verification_failed(app));
    }
    let token = random();
    let hash = digest(&token);
    let current_issuer = issuer();
    let verified = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        match live_unlocked(&tx, &session) {
            Ok((_, stored_issuer, candidate)) if stored_issuer == current_issuer && candidate == subject => {}
            Ok(_) | Err(ApiError(StatusCode::UNAUTHORIZED | StatusCode::LOCKED, _)) => return Ok(false),
            Err(error) => return Err(error),
        }
        tx.execute(
            "INSERT INTO account_deletion_proofs(session,digest,expires) VALUES(?1,?2,unixepoch()+?3)
             ON CONFLICT(session) DO UPDATE SET digest=excluded.digest,expires=excluded.expires",
            params![session, hash, PROOF_LIFETIME],
        )?;
        tx.commit()?;
        Ok(true)
    }).await?;
    if !verified {
        return Ok(verification_failed(app));
    }
    let mut response = Redirect::to("/account").into_response();
    response.headers_mut().append(header::SET_COOKIE, cookie(app, "sroster_login", "", 0, "/auth"));
    response.headers_mut().append(
        header::SET_COOKIE,
        cookie(app, PROOF_COOKIE, &token, PROOF_LIFETIME, VERIFY_PATH),
    );
    Ok(response)
}

pub(crate) fn proof_digest(headers: &HeaderMap) -> Option<String> {
    read_cookie(headers, PROOF_COOKIE).map(|token| digest(&token))
}

fn verified_until(db: &Connection, viewer: &User, proof: &str) -> Result<Option<i64>> {
    Ok(db.query_row(
        "SELECT expires FROM account_deletion_proofs WHERE session=?1 AND digest=?2 AND expires>unixepoch()",
        params![viewer.session, proof], |r| r.get(0),
    ).optional()?)
}

pub async fn status(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let viewer = user(&app, &headers).await?;
    let expires = match proof_digest(&headers) {
        Some(proof) if !viewer.locked => app.db(move |db| verified_until(db, &viewer, &proof)).await?,
        _ => None,
    };
    Ok(Json(json!({"verified_until":expires})))
}

pub(crate) fn require_proof(db: &Connection, viewer: &User, proof: Option<&str>) -> Result<()> {
    let (id, _, _) = live_unlocked(db, &viewer.session)?;
    if id != viewer.id {
        return Err(unauthenticated());
    }
    if let Some(proof) = proof
        && verified_until(db, viewer, proof)?.is_some()
    {
        return Ok(());
    }
    Err(ApiError(StatusCode::PRECONDITION_REQUIRED, "Verify your identity with Pocket ID first."))
}

pub(crate) fn deleted(app: &App) -> Response {
    let mut response = StatusCode::NO_CONTENT.into_response();
    response.headers_mut().append(header::SET_COOKIE, cookie(app, "sroster_session", "", 0, "/"));
    response.headers_mut().append(header::SET_COOKIE, cookie(app, PROOF_COOKIE, "", 0, VERIFY_PATH));
    crate::alerts::push::forget_browser(app,response.headers_mut());
    response
}

#[cfg(test)]
mod tests;
