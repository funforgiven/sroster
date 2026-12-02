use super::super::{
    ITEM_WATCH,
    delivery::{Content, label},
};
use super::{
    Telegram,
    queue::{self, Job, Outcome},
};
use crate::{db::App, locale::Locale};
use chrono::Utc;
use openidconnect::reqwest::{Response, StatusCode};
use serde::Deserialize;
use serde_json::json;
use std::time::Duration;

fn plain_name(name: &str) -> String {
    name.chars().filter(|c| !c.is_control()).take(120).collect()
}

fn message(content: &Content, origin: &str, locale: Locale) -> String {
    match content {
        Content::Test => locale
            .text([
                "Sroster test alert. Telegram delivery is working.",
                "Sroster deneme uyarısı. Telegram bildirimi çalışıyor.",
                "Sroster-Testwarnung. Die Zustellung an Telegram funktioniert.",
                "Alerta de prueba de Sroster. El envío a Telegram funciona.",
                "Alerta de teste do Sroster. A entrega pelo Telegram está funcionando.",
            ])
            .into(),
        Content::Reminder => {
            let title = locale.text([
                "A Sroster reminder is due.",
                "Bir Sroster hatırlatıcısının zamanı geldi.",
                "Eine Sroster-Erinnerung ist fällig.",
                "Hay un recordatorio de Sroster pendiente.",
                "Um lembrete do Sroster está pendente.",
            ]);
            format!("{title}\n{origin}/notifications")
        }
        Content::Disconnects(members) => {
            let link = format!("\n{origin}/alerts");
            let limit = 4096usize.saturating_sub(link.encode_utf16().count());
            let summary = super::super::delivery::disconnect_message(members, locale, plain_name, limit);
            format!("{summary}{link}")
        }
        Content::Event {
            character,
            name,
            server,
            kind,
            consignment_sale,
            death_summary,
            ..
        } => {
            let path = if death_summary.is_some() || matches!(kind.as_str(), ITEM_WATCH | "stall_sale" | "consignment_sale") {
                "/alerts".to_owned()
            } else {
                format!("/characters/{character}")
            };
            let title = format!(
                "{} · {} · {}",
                label(kind, locale),
                plain_name(name),
                plain_name(server)
            );
            if let Some(sale) = consignment_sale {
                let detail = super::super::delivery::describe_consignment_sale(sale, locale, plain_name);
                format!("{title}\n{detail}\n{origin}{path}")
            } else if let Some(summary) = death_summary {
                let detail = super::super::delivery::describe_death(summary, locale, plain_name);
                format!("{title}\n{detail}\n{origin}{path}")
            } else {
                format!("{title}\n{origin}{path}")
            }
        }
    }
}

#[derive(Deserialize)]
struct Reply {
    ok: bool,
    error_code: Option<u16>,
    parameters: Option<Parameters>,
}
#[derive(Deserialize)]
struct Parameters {
    retry_after: Option<i64>,
}

fn classify(status: StatusCode, reply: Option<Reply>, retry_header: Option<i64>) -> Outcome {
    if status.is_server_error() {
        return Outcome::Unconfirmed;
    }
    if status == StatusCode::TOO_MANY_REQUESTS
        || reply
            .as_ref()
            .is_some_and(|r| !r.ok && r.error_code == Some(429))
    {
        let seconds = reply
            .and_then(|r| r.parameters)
            .and_then(|p| p.retry_after)
            .or(retry_header)
            .unwrap_or(5);
        return Outcome::Throttled(seconds.clamp(1, 86_400));
    }
    match reply {
        Some(r) if r.ok && status.is_success() => Outcome::Sent,
        Some(r) if !r.ok && status == StatusCode::FORBIDDEN && r.error_code == Some(403) => {
            Outcome::Blocked
        }
        Some(r) if !r.ok && r.error_code.is_some_and(|c| c >= 500) => Outcome::Unconfirmed,
        None if status.is_success() => Outcome::Unconfirmed,
        _ => Outcome::Failed,
    }
}

async fn reply(response: &mut Response) -> Option<Reply> {
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if bytes.len() + chunk.len() > 32 * 1024 {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).ok()
}

async fn send(telegram: &Telegram, job: &Job, origin: &str) -> Outcome {
    let Ok(destination) = telegram
        .vault
        .open(telegram.scope(job.player).as_bytes(), &job.destination)
    else {
        return Outcome::Failed;
    };
    let Ok(chat) = <[u8; 8]>::try_from(destination) else {
        return Outcome::Failed;
    };
    let payload = json!({"chat_id":i64::from_be_bytes(chat),"text":message(&job.content,origin,job.locale),
        "link_preview_options":{"is_disabled":true}});
    // The bot token is part of Telegram's request URL. Never log provider responses or request errors.
    let Ok(mut response) = telegram
        .http
        .post(telegram.endpoint.clone())
        .header("content-type", "application/json")
        .body(payload.to_string())
        .send()
        .await
    else {
        return Outcome::Unconfirmed;
    };
    let status = response.status();
    let retry = response
        .headers()
        .get("retry-after")
        .and_then(|value| value.to_str().ok()?.parse().ok());
    let reply = reply(&mut response).await;
    classify(status, reply, retry)
}

pub(crate) async fn run(app: App) {
    let Some(telegram) = app.telegram.clone() else {
        return;
    };
    let bot = telegram.bot_id;
    let mut timer = tokio::time::interval(Duration::from_secs(1));
    timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut paused_until = 0;
    loop {
        timer.tick().await;
        let now = Utc::now().timestamp();
        if now < paused_until {
            continue;
        }
        let job = match app.db(move |db| queue::claim(db, now, bot)).await {
            Ok(Some(job)) => job,
            Ok(None) => continue,
            Err(_) => {
                eprintln!("Telegram delivery queue unavailable.");
                continue;
            }
        };
        let outcome = send(&telegram, &job, &app.origin).await;
        let now = Utc::now().timestamp();
        if let Outcome::Throttled(seconds) = &outcome {
            paused_until = now + *seconds;
        }
        if app
            .db(move |db| queue::finish(db, &job, outcome, now))
            .await
            .is_err()
        {
            eprintln!("Telegram delivery receipt unavailable.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinguishes_provider_acceptance_rate_limits_blocks_and_unconfirmed_sends() {
        let parse = |value: &str| serde_json::from_str(value).ok();
        assert_eq!(
            classify(StatusCode::OK, parse(r#"{"ok":true}"#), None),
            Outcome::Sent
        );
        assert_eq!(classify(StatusCode::OK, None, None), Outcome::Unconfirmed);
        assert_eq!(
            classify(StatusCode::BAD_GATEWAY, None, None),
            Outcome::Unconfirmed
        );
        assert_eq!(
            classify(
                StatusCode::TOO_MANY_REQUESTS,
                parse(r#"{"ok":false,"error_code":429,"parameters":{"retry_after":7}}"#),
                Some(10)
            ),
            Outcome::Throttled(7)
        );
        assert_eq!(
            classify(
                StatusCode::FORBIDDEN,
                parse(r#"{"ok":false,"error_code":403}"#),
                None
            ),
            Outcome::Blocked
        );
        assert_eq!(classify(StatusCode::FORBIDDEN, None, None), Outcome::Failed);
        assert_eq!(
            classify(
                StatusCode::UNAUTHORIZED,
                parse(r#"{"ok":false,"error_code":401}"#),
                None
            ),
            Outcome::Failed
        );
    }
}
