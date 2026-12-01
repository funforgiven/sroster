use std::time::Duration;

use chrono::Utc;
use openidconnect::reqwest::{self, StatusCode};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde_json::{Value, json};
use url::Url;

use crate::{alerts::discord, db::{App, Result}, locale::Locale};

pub(super) struct Relay {
    http: reqwest::Client,
    endpoint: Url,
    locale: Locale,
    pub(super) tag: String,
}

impl Relay {
    pub(super) fn new(raw: &str, locale: Locale) -> anyhow::Result<Self> {
        let mut endpoint = discord::webhook_endpoint(raw)
            .map_err(|_| anyhow::anyhow!("SROSTER_FEEDBACK_WEBHOOK must be an HTTPS Discord webhook."))?;
        endpoint.query_pairs_mut().append_pair("wait", "true");
        let tag = crate::auth::digest(endpoint.as_str());
        Ok(Self { http: discord::webhook_client()?, endpoint, locale, tag })
    }
}

struct Notice { id: String, attempts: i64 }

fn claim(db: &mut Connection, now: i64, tag: &str) -> Result<Option<Notice>> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute("UPDATE feedback SET relay_state='unconfirmed',relay_after=0,relay_tag=NULL
        WHERE relay_state='sending' AND relay_after<=?1", [now])?;
    tx.execute("UPDATE feedback SET relay_state='cancelled',relay_after=0,relay_tag=NULL
        WHERE relay_state='queued' AND relay_tag IS NOT ?1", [tag])?;
    let notice = tx.query_row("UPDATE feedback SET relay_state='sending',relay_attempts=relay_attempts+1,relay_after=?1+60
        WHERE id=(SELECT id FROM feedback WHERE relay_state='queued' AND relay_after<=?1
            ORDER BY relay_after,created,id LIMIT 1)
        RETURNING id,relay_attempts", [now], |row| Ok(Notice { id: row.get(0)?, attempts: row.get(1)? })).optional()?;
    tx.commit()?;
    Ok(notice)
}

fn message(origin: &str, id: &str, locale: Locale) -> Value {
    let caption = locale.text(["New Sroster feedback.", "Sroster için yeni geri bildirim.", "Neues Sroster-Feedback.",
        "Nuevos comentarios sobre Sroster.", "Novo feedback sobre o Sroster."]);
    json!({"content":format!("{caption} <{origin}/feedback/review/{id}>"),
        "allowed_mentions":{"parse":[]},"flags":4})
}

enum Outcome { Sent, RateLimited(i64), Failed, Unconfirmed }

async fn send(relay: &Relay, origin: &str, id: &str) -> Outcome {
    let response = relay.http.post(relay.endpoint.clone()).header("content-type", "application/json")
        .body(message(origin, id, relay.locale).to_string()).send().await;
    let Ok(response) = response else { return Outcome::Unconfirmed };
    let status = response.status();
    if status.is_success() {
        Outcome::Sent
    } else if status == StatusCode::TOO_MANY_REQUESTS {
        let delay = response.headers().get("retry-after").and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse::<f64>().ok()).filter(|value| value.is_finite() && *value >= 0.)
            .map_or(5, |value| value.ceil().clamp(1., (i64::MAX / 2) as f64) as i64);
        Outcome::RateLimited(delay)
    } else if status.is_server_error() {
        Outcome::Unconfirmed
    } else {
        Outcome::Failed
    }
}

fn finish(db: &mut Connection, notice: &Notice, outcome: Outcome, now: i64) -> Result<()> {
    let (state, retry_at) = match outcome {
        Outcome::Sent => ("sent", 0),
        Outcome::RateLimited(delay) if notice.attempts < 4 => ("queued", now.saturating_add(delay)),
        Outcome::RateLimited(_) | Outcome::Failed => ("failed", 0),
        Outcome::Unconfirmed => ("unconfirmed", 0),
    };
    db.execute("UPDATE feedback SET relay_state=?2,relay_after=?3,
        relay_tag=CASE WHEN ?2='queued' THEN relay_tag ELSE NULL END
        WHERE id=?1 AND relay_state='sending' AND relay_attempts=?4", params![notice.id, state, retry_at, notice.attempts])?;
    Ok(())
}

pub(crate) async fn run(app: App) {
    let Some(relay) = app.feedback.relay.clone() else { return };
    let mut timer = tokio::time::interval(Duration::from_secs(1));
    timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut pause_until = 0;
    loop {
        timer.tick().await;
        let now = Utc::now().timestamp();
        if now < pause_until { continue; }
        let tag = relay.tag.clone();
        let notice = match app.db(move |db| claim(db, now, &tag)).await {
            Ok(Some(notice)) => notice,
            Ok(None) => continue,
            Err(_) => { eprintln!("Feedback notice queue unavailable."); continue; }
        };
        let outcome = send(&relay, &app.origin, &notice.id).await;
        let now = Utc::now().timestamp();
        if let Outcome::RateLimited(delay) = &outcome {
            pause_until = now.saturating_add(*delay);
        }
        if app.db(move |db| finish(db, &notice, outcome, now)).await.is_err() {
            eprintln!("Feedback notice receipt unavailable.");
        }
    }
}

#[cfg(test)]
mod tests;
