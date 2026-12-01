mod queue;
mod secret;
mod worker;
#[cfg(test)]
mod tests;

use crate::{
    auth,
    db::{ApiError, App, Result},
};
use axum::{
    Json,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
};
use openidconnect::reqwest;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::{sync::Arc, time::Duration};

pub(super) use queue::enqueue_event;
pub(crate) use queue::prune;
pub(crate) use worker::run;
pub(crate) use secret::endpoint as webhook_endpoint;
use secret::{Vault, endpoint};

pub(crate) struct Discord {
    vault: Vault,
    http: reqwest::Client,
}

impl Discord {
    fn new(key: &str) -> anyhow::Result<Self> {
        Ok(Self {
            vault: Vault::from_env(key)?,
            http: webhook_client()?,
        })
    }
}

pub(crate) fn webhook_client() -> anyhow::Result<reqwest::Client> {
    reqwest::Client::builder()
        .https_only(true)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .timeout(Duration::from_secs(8))
        .build()
        .map_err(|_| anyhow::anyhow!("Could not start the Discord HTTP client."))
}

pub(crate) fn configured() -> anyhow::Result<Option<Arc<Discord>>> {
    match std::env::var("SROSTER_ALERT_KEY") {
        Ok(key) => Ok(Some(Arc::new(Discord::new(&key)?))),
        Err(std::env::VarError::NotPresent) => Ok(None),
        Err(_) => Err(anyhow::anyhow!("SROSTER_ALERT_KEY is invalid.")),
    }
}

fn channel_unavailable() -> ApiError {
    ApiError(StatusCode::SERVICE_UNAVAILABLE, "Discord delivery is unavailable.")
}

#[derive(Serialize)]
pub struct Settings {
    available: bool,
    revision: i64,
    configured: bool,
    enabled: bool,
    last_delivery: Option<Receipt>,
    last_test: Option<Receipt>,
}

#[derive(Serialize)]
struct Receipt {
    id: i64,
    kind: String,
    state: String,
    created: i64,
}

fn view(db: &Connection, player: i64, available: bool) -> Result<Settings> {
    let (revision, configured, enabled) = db.query_row(
        "SELECT revision,webhook IS NOT NULL,enabled FROM discord_alert_settings WHERE player=?1",
        [player], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    ).optional()?.unwrap_or((0, false, false));
    let receipt = |only_test: bool| -> Result<Option<Receipt>> {
        Ok(db.query_row(
            "SELECT id,CASE WHEN kind='test' THEN 'test' ELSE 'alert' END,state,created FROM discord_alert_deliveries
             WHERE recipient=?1 AND revision=?2 AND (NOT ?3 OR kind='test')
             ORDER BY created DESC,id DESC LIMIT 1",
            params![player,revision,only_test],
            |r| Ok(Receipt { id:r.get(0)?, kind:r.get(1)?, state:r.get(2)?, created:r.get(3)? }),
        ).optional()?)
    };
    Ok(Settings { available, revision, configured, enabled, last_delivery:receipt(false)?, last_test:receipt(true)? })
}

pub async fn settings(State(app): State<App>, headers: HeaderMap) -> Result<Json<Settings>> {
    let player = auth::user(&app,&headers).await?.id;
    let available = app.discord.is_some();
    Ok(Json(app.db(move |db| view(db,player,available)).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    revision: i64,
    enabled: bool,
    webhook: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Revision {
    revision: i64,
}

pub async fn save(
    State(app): State<App>, headers: HeaderMap, Json(edit): Json<Edit>,
) -> Result<Json<Settings>> {
    let player = auth::writer(&app,&headers).await?.id;
    if edit.enabled && app.discord.is_none() {
        return Err(channel_unavailable());
    }
    let sealed = edit.webhook.as_deref().map(|raw| {
        let discord = app.discord.as_ref().ok_or_else(channel_unavailable)?;
        discord.vault.seal(player, &endpoint(raw)?)
    }).transpose()?;
    let available = app.discord.is_some();
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let previous = view(&tx,player,available)?;
        if previous.revision != edit.revision {
            return Err(conflict());
        }
        if edit.enabled && sealed.is_none() && !previous.configured {
            return Err(ApiError(StatusCode::BAD_REQUEST, "Add a webhook before enabling delivery."));
        }
        tx.execute(
            "INSERT INTO discord_alert_settings(player,revision,enabled,webhook)
             VALUES(?1,?2,?3,coalesce(?4,(SELECT webhook FROM discord_alert_settings WHERE player=?1)))
             ON CONFLICT(player) DO UPDATE SET revision=excluded.revision,enabled=excluded.enabled,
                webhook=excluded.webhook,
                paused_until=CASE WHEN ?4 IS NULL THEN discord_alert_settings.paused_until ELSE 0 END",
            params![player,edit.revision+1,edit.enabled,sealed],
        )?;
        queue::cancel_queued(&tx,player)?;
        let updated = view(&tx,player,available)?;
        tx.commit()?;
        Ok(Json(updated))
    }).await
}

pub async fn remove(
    State(app): State<App>, headers: HeaderMap, Query(edit): Query<Revision>,
) -> Result<Json<Settings>> {
    let player = auth::writer(&app,&headers).await?.id;
    let available = app.discord.is_some();
    app.db(move |db| {
        db.pragma_update(None,"secure_delete",true)?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let previous = view(&tx,player,available)?;
        if previous.revision != edit.revision {
            return Err(conflict());
        }
        tx.execute(
            "UPDATE discord_alert_settings SET webhook=NULL,enabled=0,paused_until=0,revision=revision+1 WHERE player=?1",
            [player],
        )?;
        queue::cancel_queued(&tx,player)?;
        let updated = view(&tx,player,available)?;
        tx.commit()?;
        Ok(Json(updated))
    }).await
}

fn conflict() -> ApiError {
    ApiError(StatusCode::CONFLICT, "Discord settings changed in another browser.")
}

pub async fn test_delivery(
    State(app): State<App>, headers: HeaderMap,
) -> Result<(StatusCode, Json<Settings>)> {
    let player = auth::writer(&app,&headers).await?.id;
    if app.discord.is_none() {
        return Err(channel_unavailable());
    }
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let current = view(&tx,player,true)?;
        if !current.enabled {
            return Err(ApiError(StatusCode::CONFLICT, "Enable Discord delivery before sending a test."));
        }
        if tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM discord_alert_deliveries
             WHERE recipient=?1 AND kind='test' AND created>unixepoch()-30)",
            [player], |r|r.get::<_,bool>(0),
        )? {
            return Err(ApiError(StatusCode::TOO_MANY_REQUESTS, "Wait 30 seconds between Discord tests."));
        }
        tx.execute(
            "INSERT INTO discord_alert_deliveries(recipient,revision,kind,occurred_at,created,due)
             VALUES(?1,?2,'test',unixepoch(),unixepoch(),unixepoch())",
            params![player,current.revision],
        )?;
        let updated = view(&tx,player,true)?;
        tx.commit()?;
        Ok((StatusCode::ACCEPTED,Json(updated)))
    }).await
}
