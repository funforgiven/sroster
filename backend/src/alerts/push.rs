mod queue;
mod subscription;
mod wire;
mod worker;
#[cfg(test)]
mod tests;

use super::credentials::Vault;
use crate::{
    auth,
    db::{ApiError, App, Result},
};
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use chrono::Utc;
use openidconnect::reqwest;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::{sync::Arc, time::Duration};
use subscription::Subscription;
use uuid::Uuid;
use wire::Vapid;

pub(super) use queue::enqueue_event;
pub(crate) use queue::prune;
pub(crate) use worker::run;

const MAX_DEVICES: i64 = 16;
const BROWSER_COOKIE: &str = "sroster_push_browser";
const BROWSER_TTL: u32 = 400 * 86400;

pub(crate) struct Push {
    vault: Vault,
    vapid: Vapid,
    http: reqwest::Client,
}

impl Push {
    fn new(key: &str, vapid: &str, subject: String) -> anyhow::Result<Self> {
        Ok(Self {
            vault: Vault::load(key)?,
            vapid: Vapid::load(vapid, subject)?,
            http: reqwest::Client::builder()
                .https_only(true)
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .retry(reqwest::retry::never())
                .timeout(Duration::from_secs(8))
                .build()
                .map_err(|_| anyhow::anyhow!("Could not start the Web Push HTTP client."))?,
        })
    }
}

pub(crate) fn configured() -> anyhow::Result<Option<Arc<Push>>> {
    let vapid = match std::env::var("SROSTER_PUSH_VAPID_KEY") {
        Ok(key) => key,
        Err(std::env::VarError::NotPresent) => return Ok(None),
        Err(_) => anyhow::bail!("SROSTER_PUSH_VAPID_KEY is invalid."),
    };
    let key = std::env::var("SROSTER_ALERT_KEY").map_err(|_| anyhow::anyhow!("Web Push needs SROSTER_ALERT_KEY."))?;
    let subject = std::env::var("SROSTER_PUSH_SUBJECT").map_err(|_| anyhow::anyhow!("Web Push needs SROSTER_PUSH_SUBJECT."))?;
    Ok(Some(Arc::new(Push::new(&key,&vapid,subject)?)))
}

fn unavailable() -> ApiError {
    ApiError(StatusCode::SERVICE_UNAVAILABLE, "Browser push is unavailable.")
}

fn missing_device() -> ApiError {
    ApiError(StatusCode::NOT_FOUND, "Push device unavailable.")
}

fn foreign_subscription() -> ApiError {
    ApiError(StatusCode::CONFLICT, "This browser subscription is enrolled to a different account.")
}

fn require_session(db: &Connection, viewer: &auth::User, write: bool) -> Result<()> {
    let current = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM web_sessions s WHERE s.digest=?1 AND s.player=?2 AND s.expires>unixepoch()
         AND (NOT ?3 OR NOT EXISTS(SELECT 1 FROM dashboard_pins WHERE player=?2)
             OR EXISTS(SELECT 1 FROM dashboard_unlocks WHERE session=s.digest)))",
        params![viewer.session_digest(), viewer.id, write], |row| row.get::<_, bool>(0),
    )?;
    if current { Ok(()) } else { Err(auth::unauthenticated()) }
}

#[derive(Serialize)]
struct Receipt {
    state: String,
    created: i64,
}

#[derive(Serialize)]
struct Device {
    id: String,
    name: String,
    created: i64,
    expires: Option<i64>,
    current: bool,
    needs_enrollment: bool,
    last_test: Option<Receipt>,
}

#[derive(Serialize)]
pub struct Settings {
    public_key: Option<String>,
    devices: Vec<Device>,
}

fn settings(db: &Connection, player: i64, browser: Option<&str>, key: Option<String>) -> Result<Settings> {
    let mut query = db.prepare(
        "SELECT id,name,created,expires,browser_digest IS ?2,vapid_public
         FROM push_devices WHERE player=?1 ORDER BY created DESC,id",
    )?;
    let devices = query.query_map(params![player,browser], |row| {
        Ok((row.get::<_,String>(0)?,row.get::<_,String>(1)?,row.get::<_,i64>(2)?,
            row.get::<_,Option<i64>>(3)?,row.get::<_,bool>(4)?,row.get::<_,String>(5)?))
    })?.map(|row| {
        let (id,name,created,expires,current,public) = row?;
        let last_test = db.query_row(
            "SELECT state,created FROM push_alert_deliveries WHERE device=?1 AND kind='test' ORDER BY id DESC LIMIT 1",
            [&id], |r|Ok(Receipt { state:r.get(0)?,created:r.get(1)? }),
        ).optional()?;
        let needs_enrollment = expires.is_some_and(|expiry| expiry<=Utc::now().timestamp())
            || key.as_ref().is_some_and(|key| key!=&public);
        Ok(Device { id,name,created,expires,current,needs_enrollment,last_test })
    }).collect::<rusqlite::Result<_>>()?;
    Ok(Settings { public_key:key, devices })
}

fn public(app: &App) -> Option<String> {
    app.push.as_ref().map(|push|push.vapid.public().to_owned())
}

pub(crate) fn browser_digest(headers: &HeaderMap) -> Option<String> {
    auth::read_cookie(headers, BROWSER_COOKIE).map(|value|auth::digest(&value))
}

pub(crate) fn forget_browser(app: &App, headers: &mut HeaderMap) {
    headers.append(header::SET_COOKIE, auth::cookie(app, BROWSER_COOKIE, "", 0, "/"));
}

pub async fn devices(State(app): State<App>, headers: HeaderMap) -> Result<Json<Settings>> {
    let viewer = auth::user(&app,&headers).await?;
    let key = public(&app);
    let browser = browser_digest(&headers);
    Ok(Json(app.db(move |db| {
        let tx = db.transaction()?;
        require_session(&tx, &viewer, false)?;
        settings(&tx, viewer.id, browser.as_deref(), key)
    }).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Enrollment {
    name: String,
    public_key: String,
    subscription: Subscription,
}

fn scope(player: i64, id: &str) -> Vec<u8> {
    [b"sroster-push\0".as_slice(), &player.to_be_bytes(), id.as_bytes()].concat()
}

pub async fn register(
    State(app): State<App>, headers: HeaderMap, Json(mut input): Json<Enrollment>,
) -> Result<Response> {
    let viewer = auth::writer(&app,&headers).await?;
    let push = app.push.clone().ok_or_else(unavailable)?;
    if input.public_key != push.vapid.public() {
        return Err(ApiError(StatusCode::CONFLICT, "The push key changed. Reload and enroll this browser again."));
    }
    let name = input.name.trim().to_owned();
    if !crate::telemetry::label(&name,80) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Use a device name of 1–80 characters."));
    }
    let endpoint = input.subscription.validate()?;
    input.subscription.endpoint = endpoint.as_str().to_owned();
    let expiry = input.subscription.expiration_time.map(|ms|ms/1000);
    let now = Utc::now().timestamp();
    if expiry.is_some_and(|at| at<=now) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "This push subscription has expired."));
    }
    let old_browser = browser_digest(&headers);
    let cookie = auth::random();
    let current_browser = auth::digest(&cookie);
    let info = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        require_session(&tx, &viewer, true)?;
        let player = viewer.id;
        let digest = auth::digest(endpoint.as_str());
        let prior: Option<(String,i64)> = tx.query_row(
            "SELECT id,player FROM push_devices WHERE endpoint_digest=?1",
            [&digest], |r|Ok((r.get(0)?,r.get(1)?)),
        ).optional()?;
        if prior.as_ref().is_some_and(|(_,owner)| *owner!=player) {
            return Err(foreign_subscription());
        }
        let id = prior.as_ref().map_or_else(||Uuid::new_v4().to_string(),|(id,_)|id.clone());
        tx.execute(
            "DELETE FROM push_devices WHERE player=?1 AND browser_digest=?2 AND id!=?3",
            params![player,old_browser,id],
        )?;
        if prior.is_none() && tx.query_row(
            "SELECT count(*) FROM push_devices WHERE player=?1",[player],|r|r.get::<_,i64>(0),
        )? >= MAX_DEVICES {
            return Err(ApiError(StatusCode::CONFLICT, "Remove an old push device before adding another."));
        }
        let plaintext = serde_json::to_vec(&input.subscription).map_err(|_|unavailable())?;
        let sealed = push.vault.seal(&scope(player,&id),&plaintext)?;
        tx.execute(
            "INSERT INTO push_devices(id,player,endpoint_digest,browser_digest,session,subscription,vapid_public,name,created,expires)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)
             ON CONFLICT(id) DO UPDATE SET browser_digest=excluded.browser_digest,session=excluded.session,subscription=excluded.subscription,
               vapid_public=excluded.vapid_public,name=excluded.name,expires=excluded.expires,paused_until=0",
            params![id,player,digest,current_browser,viewer.session_digest(),sealed,input.public_key,name,now,expiry],
        )?;
        let info = settings(&tx,player,Some(&current_browser),Some(input.public_key))?;
        tx.commit()?;
        Ok(info)
    }).await?;
    let mut response = Json(info).into_response();
    response.headers_mut().append(header::SET_COOKIE,auth::cookie(&app,BROWSER_COOKIE,&cookie,BROWSER_TTL,"/"));
    Ok(response)
}

pub async fn remove(
    State(app): State<App>, Path(id): Path<Uuid>, headers: HeaderMap,
) -> Result<Response> {
    let viewer = auth::writer(&app,&headers).await?;
    let browser = browser_digest(&headers);
    let id = id.to_string();
    let current = app.db(move |db| {
        db.pragma_update(None,"secure_delete",true)?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        require_session(&tx, &viewer, true)?;
        let current = tx.query_row(
            "DELETE FROM push_devices WHERE player=?1 AND id=?2 RETURNING browser_digest IS ?3",
            params![viewer.id,id,browser], |r|r.get::<_,bool>(0),
        ).optional()?.ok_or_else(missing_device)?;
        tx.commit()?;
        Ok(current)
    }).await?;
    let mut response = StatusCode::NO_CONTENT.into_response();
    if current {
        forget_browser(&app,response.headers_mut());
    }
    Ok(response)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BrowserReset {
    endpoint_digest: Option<String>,
}

pub async fn reset_browser(
    State(app): State<App>, headers: HeaderMap, Json(reset): Json<BrowserReset>,
) -> Result<Response> {
    let viewer = auth::writer(&app, &headers).await?;
    let browser = browser_digest(&headers);
    if reset.endpoint_digest.as_ref().is_some_and(|digest| !crate::telemetry::hex_revision(digest)) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Use a supported browser push subscription."));
    }
    let current = app.db(move |db| {
        db.pragma_update(None, "secure_delete", true)?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        require_session(&tx, &viewer, true)?;
        let current = if let Some(digest) = reset.endpoint_digest {
            let owner = tx.query_row("SELECT player FROM push_devices WHERE endpoint_digest=?1", [&digest],
                |row| row.get::<_, i64>(0)).optional()?;
            if owner.is_some_and(|owner| owner != viewer.id) {
                return Err(foreign_subscription());
            }
            tx.query_row(
                "DELETE FROM push_devices WHERE player=?1 AND endpoint_digest=?2 RETURNING browser_digest IS ?3",
                params![viewer.id, digest, browser], |row| row.get::<_, bool>(0),
            ).optional()?.unwrap_or(false)
        } else {
            tx.execute("DELETE FROM push_devices WHERE player=?1 AND browser_digest=?2",
                params![viewer.id, browser])? > 0
        };
        tx.commit()?;
        Ok(current)
    }).await?;
    let mut response = StatusCode::NO_CONTENT.into_response();
    if current {
        forget_browser(&app, response.headers_mut());
    }
    Ok(response)
}

pub async fn test_delivery(
    State(app): State<App>, Path(id): Path<Uuid>, headers: HeaderMap,
) -> Result<StatusCode> {
    let viewer = auth::writer(&app,&headers).await?;
    let key = public(&app).ok_or_else(unavailable)?;
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        require_session(&tx, &viewer, true)?;
        queue::enqueue_test(&tx, viewer.id, &id.to_string(), &key)?;
        tx.commit()?;
        Ok(())
    }).await?;
    Ok(StatusCode::ACCEPTED)
}
