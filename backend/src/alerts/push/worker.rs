use super::{
    Push,
    queue::{self, Job, Outcome},
    scope, subscription,
    wire,
};
use super::super::{ITEM_WATCH, delivery::{Content, disconnect_heading, label}};
use crate::{db::App, locale::Locale};
use chrono::Utc;
use openidconnect::reqwest::{StatusCode, header::HeaderMap};
use serde_json::{Value, json};
use std::time::Duration;

fn payload(content: &Content, locale: Locale) -> Value {
    // Avoid character names, game data and note text in the lock-screen preview.
    let mut message = match content {
        Content::Test => json!({
            "title":locale.text(["Sroster test alert","Sroster deneme uyarısı","Sroster-Testwarnung","Alerta de prueba de Sroster","Alerta de teste do Sroster"]),
            "body":locale.text(["Device delivery is available.","Cihaza bildirim gönderilebiliyor.","Zustellung an dieses Gerät verfügbar.","El envío a este dispositivo está disponible.","A entrega para este dispositivo está disponível."]),
            "path":"/alerts",
        }),
        Content::Reminder => json!({
            "title":locale.text(["Sroster reminder","Sroster hatırlatıcısı","Sroster-Erinnerung","Recordatorio de Sroster","Lembrete do Sroster"]),
            "body":locale.text(["A reminder is due.","Bir hatırlatıcının zamanı geldi.","Eine Erinnerung ist fällig.","Hay un recordatorio pendiente.","Um lembrete está pendente."]),
            "path":"/notifications",
        }),
        Content::Disconnects(_) => json!({
            "title":locale.text(["Sroster alert","Sroster uyarısı","Sroster-Warnung","Alerta de Sroster","Alerta do Sroster"]),
            "body":disconnect_heading(locale),
            "path":"/alerts",
        }),
        Content::Event { character, kind, death_summary, .. } => json!({
            "title":locale.text(["Sroster alert","Sroster uyarısı","Sroster-Warnung","Alerta de Sroster","Alerta do Sroster"]),
            "body":label(kind, locale),
            "path":if death_summary.is_some() || matches!(kind.as_str(), "stall_sale" | "consignment_sale" | ITEM_WATCH) {
                "/alerts".to_owned()
            } else { format!("/characters/{character}") },
        }),
    };
    message["lang"] = json!(locale.tag());
    message
}

fn classify(status: StatusCode, headers: &HeaderMap) -> Outcome {
    match status {
        StatusCode::NOT_FOUND | StatusCode::GONE => Outcome::ExpiredDevice,
        StatusCode::TOO_MANY_REQUESTS => {
            let seconds = headers.get("retry-after").and_then(|value| value.to_str().ok())
                .and_then(|value| {
                    value.parse::<i64>().ok().or_else(|| {
                        chrono::DateTime::parse_from_rfc2822(value).ok()
                            .map(|date| date.timestamp()-Utc::now().timestamp())
                    })
                }).unwrap_or(30).clamp(1,i64::MAX/2);
            Outcome::Throttled(seconds)
        }
        status if status.is_success() => Outcome::Sent,
        status if status.is_server_error() => Outcome::Unconfirmed,
        _ => Outcome::Failed,
    }
}

async fn send(push: &Push, job: &Job, now: i64) -> Outcome {
    let prepare = || -> Option<_> {
        let raw = push.vault.open(&scope(job.player,&job.device),&job.subscription).ok()?;
        let saved: subscription::Subscription = serde_json::from_slice(&raw).ok()?;
        let endpoint = subscription::endpoint(&saved.endpoint).ok()?;
        let auth = push.vapid.authorization(&endpoint,now).ok()?;
        let body = wire::encrypt(&saved.browser_keys().ok()?,payload(&job.content,job.locale).to_string().as_bytes()).ok()?;
        Some((endpoint,auth,body))
    };
    let Some((endpoint, authorization, body)) = prepare() else {
        return Outcome::Failed;
    };
    match push.http.post(endpoint)
        .header("authorization",authorization)
        .header("content-encoding","aes128gcm")
        .header("content-type","application/octet-stream")
        .header("ttl","120")
        .body(body)
        .send().await
    {
        Ok(response) => classify(response.status(),response.headers()),
        Err(_) => Outcome::Unconfirmed,
    }
}

pub(crate) async fn run(app: App) {
    let Some(push) = app.push.clone() else { return };
    let mut timer = tokio::time::interval(Duration::from_secs(1));
    timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        timer.tick().await;
        let public = push.vapid.public().to_owned();
        let now = Utc::now().timestamp();
        let job = match app.db(move |db|queue::claim(db,now,&public)).await {
            Ok(Some(job)) => job,
            Ok(None) => continue,
            Err(_) => {
                eprintln!("Browser push queue unavailable.");
                continue;
            }
        };
        let outcome = send(&push,&job,now).await;
        if app.db(move |db|queue::finish(db,&job,outcome,Utc::now().timestamp())).await.is_err() {
            eprintln!("Browser push receipt unavailable.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grouped_disconnect_preview_excludes_names_and_servers() {
        use crate::alerts::delivery::DisconnectedCharacter;

        let notification = payload(&Content::Disconnects(vec![
            DisconnectedCharacter { name: "Private Blade".into(), server: "Private server".into() },
            DisconnectedCharacter { name: "Private Wizard".into(), server: "Private server".into() },
        ]), Locale::Tr);
        assert_eq!(notification["body"], "Birden fazla karakterin bağlantısı kesildi");
        assert_eq!(notification["lang"], "tr");
        assert_eq!(notification["path"], "/alerts");
        assert!(!notification.to_string().contains("Private"));
    }

    #[test]
    fn notification_summary_omits_character_identity_and_classifies_provider_responses() {
        use crate::history::death_recap::Summary;

        let event = |death_summary| Content::Event {
            character:19,name:"Private name".into(),server:"Private server".into(),kind:"death".into(),amount:None,stall_sale:None,
            consignment_sale:None, death_summary,
        };
        assert_eq!(payload(&event(None), Locale::Tr)["path"],"/characters/19");
        let notification = payload(&event(Some(Summary { killer: "Private killer".into(), damage: 25_000 })), Locale::Tr);
        assert_eq!(notification["body"],"Öldü");
        assert_eq!(notification["lang"],"tr");
        assert_eq!(notification["path"],"/alerts");
        assert!(!notification.to_string().contains("Private"));
        assert!(!notification.to_string().contains("25000"));
        let mut headers = HeaderMap::new();
        headers.insert("retry-after","45".parse().unwrap());
        assert!(matches!(classify(StatusCode::TOO_MANY_REQUESTS,&headers),Outcome::Throttled(45)));
        assert!(matches!(classify(StatusCode::GONE,&headers),Outcome::ExpiredDevice));
        assert!(matches!(classify(StatusCode::CREATED,&headers),Outcome::Sent));
        assert!(matches!(classify(StatusCode::GATEWAY_TIMEOUT,&headers),Outcome::Unconfirmed));
    }
}
