mod queue;
mod worker;

use super::{ITEM_WATCH, KINDS, credentials::Vault};
use crate::{
    auth,
    db::{ApiError, App, Result},
    locale::Locale,
};
use axum::{
    Json,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use openidconnect::reqwest;
use ring::hmac;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::HashSet, sync::Arc, time::Duration};
use subtle::ConstantTimeEq;
use url::Url;

pub(super) use queue::enqueue_event;
pub(crate) use queue::prune;
pub(crate) use worker::run;

const LINK_SECONDS: i64 = 300;
const SECRET_HEADER: &str = "x-telegram-bot-api-secret-token";
const SESSION: &str = "SELECT 1 FROM web_sessions s
    LEFT JOIN dashboard_pins p ON p.player=s.player LEFT JOIN dashboard_unlocks u ON u.session=s.digest
    WHERE s.digest=?1 AND s.player=?2 AND s.expires>unixepoch() AND (p.player IS NULL OR u.session IS NOT NULL)";

pub(crate) struct Telegram {
    bot_id: i64,
    username: String,
    secret: String,
    endpoint: Url,
    http: reqwest::Client,
    vault: Vault,
    fingerprints: hmac::Key,
}

impl Telegram {
    fn new(token: &str, username: String, secret: String, key: &str) -> anyhow::Result<Self> {
        let (id, suffix) = token
            .split_once(':')
            .ok_or_else(|| anyhow::anyhow!("Invalid Telegram bot token."))?;
        anyhow::ensure!(
            id.bytes().all(|c| c.is_ascii_digit()) && url_safe(suffix, 20, 128),
            "Invalid Telegram bot token."
        );
        let bot_id = id
            .parse::<i64>()
            .ok()
            .filter(|id| *id > 0)
            .ok_or_else(|| anyhow::anyhow!("Invalid Telegram bot ID."))?;
        anyhow::ensure!(
            (5..=32).contains(&username.len())
                && username
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'_'),
            "Invalid Telegram bot username."
        );
        anyhow::ensure!(
            url_safe(&secret, 32, 256),
            "Invalid Telegram webhook secret."
        );
        let vault = Vault::load(key)?;
        let raw = URL_SAFE_NO_PAD
            .decode(key)
            .map_err(|_| anyhow::anyhow!("Invalid Telegram alert encryption key."))?;
        let derived = hmac::sign(
            &hmac::Key::new(hmac::HMAC_SHA256, &raw),
            b"sroster:telegram-destination:v1",
        );
        let endpoint = Url::parse(&format!("https://api.telegram.org/bot{token}/sendMessage"))
            .map_err(|_| anyhow::anyhow!("Invalid Telegram bot endpoint."))?;
        Ok(Self {
            bot_id,
            username,
            secret,
            endpoint,
            vault,
            fingerprints: hmac::Key::new(hmac::HMAC_SHA256, derived.as_ref()),
            http: reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(10))
                .build()?,
        })
    }

    fn scope(&self, player: i64) -> String {
        format!("telegram:{}:{player}", self.bot_id)
    }
}

pub(crate) fn configured() -> anyhow::Result<Option<Arc<Telegram>>> {
    let values = [
        "SROSTER_TELEGRAM_BOT_TOKEN",
        "SROSTER_TELEGRAM_BOT_USERNAME",
        "SROSTER_TELEGRAM_WEBHOOK_SECRET",
    ]
    .map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()));
    match values {
        [None, None, None] => Ok(None),
        [Some(token), Some(username), Some(secret)] => {
            let key = std::env::var("SROSTER_ALERT_KEY")
                .map_err(|_| anyhow::anyhow!("Telegram requires SROSTER_ALERT_KEY."))?;
            Ok(Some(Arc::new(Telegram::new(
                &token, username, secret, &key,
            )?)))
        }
        _ => anyhow::bail!("Configure all three SROSTER_TELEGRAM variables together."),
    }
}

fn url_safe(value: &str, min: usize, max: usize) -> bool {
    (min..=max).contains(&value.len())
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

fn unavailable() -> ApiError {
    ApiError(
        StatusCode::SERVICE_UNAVAILABLE,
        "Telegram is unavailable on this deployment.",
    )
}

fn changed() -> ApiError {
    ApiError(
        StatusCode::CONFLICT,
        "Telegram connection changed. Reload the settings and try again.",
    )
}

#[derive(Serialize)]
struct Receipt {
    state: String,
    created: i64,
}

fn read(db: &Connection, player: i64, active_bot: Option<i64>) -> Result<Value> {
    let (revision, stored_bot, kinds): (i64, Option<i64>, String) = db
        .query_row(
            "SELECT revision,bot_id,kinds FROM telegram_alert_settings WHERE player=?1",
            [player],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?
        .unwrap_or((0, None, "[]".into()));
    let connected = stored_bot.is_some();
    let current = connected && stored_bot == active_bot;
    let pending: Option<i64> = db
        .query_row(
            "SELECT l.expires FROM telegram_link_codes l JOIN web_sessions s ON s.digest=l.session
         WHERE l.player=?1 AND l.bot_id=?2 AND l.expires>unixepoch() AND s.expires>unixepoch()",
            params![player, active_bot],
            |row| row.get(0),
        )
        .optional()?;
    let receipt = |test| -> Result<Option<Receipt>> {
        Ok(db.query_row(
            "SELECT state,created FROM telegram_alert_deliveries WHERE recipient=?1 AND (kind='test')=?2
             ORDER BY id DESC LIMIT 1", params![player,test], |r| Ok(Receipt { state:r.get(0)?, created:r.get(1)? }),
        ).optional()?)
    };
    Ok(
        json!({"available":active_bot.is_some(),"revision":revision,"connected":connected,"current":current,
        "pending_until":pending,"kinds":super::parse_settings::<Vec<String>>(&kinds)?,
        "available_kinds":KINDS.iter().copied().chain([ITEM_WATCH,"reminder"]).collect::<Vec<_>>(),
        "last_test":receipt(true)?,"last_delivery":receipt(false)?}),
    )
}

pub async fn settings(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    let bot = app.telegram.as_ref().map(|telegram| telegram.bot_id);
    app.db(move |db| {
        let tx = db.transaction()?;
        read(&tx, viewer, bot).map(Json)
    })
    .await
}

pub async fn link(State(app): State<App>, headers: HeaderMap) -> Result<(StatusCode, Json<Value>)> {
    let viewer = auth::writer(&app, &headers).await?;
    let telegram = app.telegram.as_ref().ok_or_else(unavailable)?;
    let bot = telegram.bot_id;
    let session = viewer.session_digest().to_owned();
    let player = viewer.id;
    let code = auth::random();
    let digest = auth::digest(&code);
    let expires = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if !tx.prepare(SESSION)?.exists(params![session,player])? {
            return Err(auth::unauthenticated());
        }
        if tx.prepare("SELECT 1 FROM telegram_alert_settings WHERE player=?1 AND bot_id=?2")?.exists(params![player,bot])? {
            return Err(changed());
        }
        let now = chrono::Utc::now().timestamp();
        let expires = now + LINK_SECONDS;
        let updated = tx.execute(
            "INSERT INTO telegram_link_codes(player,session,digest,bot_id,created,expires) VALUES(?1,?2,?3,?4,?5,?6)
             ON CONFLICT(player) DO UPDATE SET session=excluded.session,digest=excluded.digest,bot_id=excluded.bot_id,
                created=excluded.created,expires=excluded.expires WHERE telegram_link_codes.created<=excluded.created-3",
            params![player,session,digest,bot,now,expires],
        )?;
        if updated == 0 {
            return Err(ApiError(StatusCode::TOO_MANY_REQUESTS, "Wait a moment before creating another Telegram link."));
        }
        tx.commit()?;
        Ok(expires)
    }).await?;
    Ok((
        StatusCode::CREATED,
        Json(
            json!({"url":format!("https://t.me/{}?start={code}",telegram.username),"expires_at":expires}),
        ),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preferences {
    revision: i64,
    kinds: Vec<String>,
}

pub async fn save(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<Preferences>,
) -> Result<Json<Value>> {
    let player = auth::writer(&app, &headers).await?.id;
    let bot = app.telegram.as_ref().ok_or_else(unavailable)?.bot_id;
    let mut unique = HashSet::new();
    if input.kinds.iter().any(|kind| {
        !(KINDS.contains(&kind.as_str()) || matches!(kind.as_str(), ITEM_WATCH | "reminder"))
            || !unique.insert(kind)
    }) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Unknown or duplicate alert rule.",
        ));
    }
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let n = tx.execute(
            "UPDATE telegram_alert_settings SET revision=revision+1,kinds=?4
             WHERE player=?1 AND revision=?2 AND bot_id=?3",
            params![player, input.revision, bot, json!(input.kinds).to_string()],
        )?;
        if n == 0 {
            return Err(changed());
        }
        queue::cancel(&tx, player)?;
        let result = read(&tx, player, Some(bot))?;
        tx.commit()?;
        Ok(Json(result))
    })
    .await
}

#[derive(Deserialize)]
pub struct Revision {
    revision: i64,
}

pub async fn disconnect(
    State(app): State<App>,
    headers: HeaderMap,
    Query(input): Query<Revision>,
) -> Result<StatusCode> {
    let player = auth::writer(&app, &headers).await?.id;
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let revision: Option<i64> = tx
            .query_row(
                "SELECT revision FROM telegram_alert_settings WHERE player=?1",
                [player],
                |r| r.get(0),
            )
            .optional()?;
        if revision.unwrap_or(0) != input.revision {
            return Err(changed());
        }
        queue::remove(&tx, player)?;
        tx.execute("DELETE FROM telegram_link_codes WHERE player=?1", [player])?;
        tx.commit()?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

pub async fn test_delivery(
    State(app): State<App>,
    headers: HeaderMap,
) -> Result<(StatusCode, Json<Value>)> {
    let player = auth::writer(&app, &headers).await?.id;
    let bot = app.telegram.as_ref().ok_or_else(unavailable)?.bot_id;
    let settings = app
        .db(move |db| {
            queue::enqueue_test(db, player, bot)?;
            read(db, player, Some(bot))
        })
        .await?;
    Ok((StatusCode::ACCEPTED, Json(settings)))
}

#[derive(Deserialize)]
pub struct Update {
    message: Option<Message>,
}
#[derive(Deserialize)]
struct Message {
    chat: Chat,
    from: Option<Sender>,
    text: Option<String>,
}
#[derive(Deserialize)]
struct Chat {
    id: i64,
    #[serde(rename = "type")]
    kind: String,
}
#[derive(Deserialize)]
struct Sender {
    id: i64,
    is_bot: bool,
}

fn start_code(message: &Message) -> Option<&str> {
    let sender = message.from.as_ref()?;
    if message.chat.kind != "private"
        || sender.is_bot
        || sender.id <= 0
        || message.chat.id != sender.id
    {
        return None;
    }
    let mut parts = message.text.as_deref()?.split_ascii_whitespace();
    if parts.next()? != "/start" {
        return None;
    }
    let code = parts.next()?;
    (url_safe(code, 43, 43) && parts.next().is_none()).then_some(code)
}

pub async fn webhook(
    State(app): State<App>,
    headers: HeaderMap,
    body: std::result::Result<Json<Update>, axum::extract::rejection::JsonRejection>,
) -> Result<Response> {
    let telegram = app.telegram.clone().ok_or_else(unavailable)?;
    let received = headers
        .get(SECRET_HEADER)
        .map(|value| value.as_bytes())
        .unwrap_or_default();
    if !bool::from(received.ct_eq(telegram.secret.as_bytes())) {
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "Telegram webhook rejected.",
        ));
    }
    let Json(update) =
        body.map_err(|error| ApiError(error.status(), "Invalid Telegram update."))?;
    let Some(message) = update.message else {
        return Ok(StatusCode::NO_CONTENT.into_response());
    };
    let Some(code) = start_code(&message) else {
        return Ok(StatusCode::NO_CONTENT.into_response());
    };
    let digest = auth::digest(code);
    let chat_id = message.chat.id;
    let linked = app
        .db(move |db| redeem(db, &telegram, &digest, chat_id))
        .await?;
    Ok(match linked {
        None => StatusCode::NO_CONTENT.into_response(),
        Some(locale) => Json(json!({"method":"sendMessage","chat_id":chat_id,"text":locale.text([
            "Telegram is connected to Sroster. Return to Alerts to choose what to receive.",
            "Telegram Sroster’a bağlandı. Alacağın bildirimleri Uyarılar bölümünden seç.",
            "Telegram ist mit Sroster verbunden. Wähle unter Warnungen aus, was du erhalten möchtest.",
            "Telegram está conectado a Sroster. Vuelve a Alertas para elegir qué recibir.",
            "O Telegram está conectado ao Sroster. Volte a Alertas para escolher o que receber.",
        ])})).into_response(),
    })
}

fn redeem(
    db: &mut Connection,
    telegram: &Telegram,
    digest: &str,
    chat: i64,
) -> Result<Option<Locale>> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let row: Option<(i64,String)> = tx.query_row(
        "SELECT player,session FROM telegram_link_codes WHERE digest=?1 AND bot_id=?2 AND expires>unixepoch()",
        params![digest,telegram.bot_id], |r| Ok((r.get(0)?,r.get(1)?)),
    ).optional()?;
    let Some((player, session)) = row else {
        return Ok(None);
    };
    if !tx.prepare(SESSION)?.exists(params![session, player])? {
        return Ok(None);
    }
    let identity = format!("{}:{chat}", telegram.bot_id);
    let fingerprint = hmac::sign(&telegram.fingerprints, identity.as_bytes());
    if tx
        .prepare("SELECT 1 FROM telegram_alert_settings WHERE destination_key=?1")?
        .exists([fingerprint.as_ref()])?
    {
        return Ok(None);
    }
    let payload = telegram
        .vault
        .seal(telegram.scope(player).as_bytes(), &chat.to_be_bytes())?;
    let n = tx.execute("INSERT INTO telegram_alert_settings(player,revision,bot_id,destination_key,destination)
        VALUES(?1,1,?2,?3,?4) ON CONFLICT(player) DO UPDATE SET revision=telegram_alert_settings.revision+1,
            bot_id=excluded.bot_id,destination_key=excluded.destination_key,destination=excluded.destination,kinds='[]'
        WHERE telegram_alert_settings.bot_id IS NOT excluded.bot_id", params![player,telegram.bot_id,fingerprint.as_ref(),payload])?;
    if n == 0 {
        return Ok(None);
    }
    tx.execute("DELETE FROM telegram_link_codes WHERE player=?1", [player])?;
    queue::cancel(&tx, player)?;
    let locale = Locale::for_player(&tx, player)?;
    tx.commit()?;
    Ok(Some(locale))
}

#[cfg(test)]
mod tests;
