use super::{
    Discord,
    queue::{self, Delivery, Outcome},
};
use super::super::{ITEM_WATCH, delivery::{Content, label}};
use crate::{db::App, locale::Locale};
use chrono::Utc;
use openidconnect::reqwest::{StatusCode, header::HeaderMap};
use serde_json::{Value, json};
use std::time::Duration;

fn markdown_name(value: &str) -> String {
    let mut text = String::new();
    for ch in value.chars().filter(|ch| !ch.is_control()).take(120) {
        if "\\*_~`|[]<>".contains(ch) {
            text.push('\\');
        }
        text.push(ch);
    }
    text
}

pub(super) fn payload(content: &Content, origin: &str, locale: Locale) -> Value {
    let message = match content {
        Content::Test => locale.text([
            "Sroster test alert. Discord delivery is working.",
            "Sroster deneme uyarısı. Discord bildirimi çalışıyor.",
            "Sroster-Testwarnung. Die Zustellung an Discord funktioniert.",
            "Alerta de prueba de Sroster. El envío a Discord funciona.",
            "Alerta de teste do Sroster. A entrega para o Discord está funcionando.",
        ]).to_owned(),
        Content::Reminder => {
            let notice = locale.text(["A Sroster reminder is due.","Bir Sroster hatırlatıcısının zamanı geldi.",
                "Eine Sroster-Erinnerung ist fällig.","Hay un recordatorio de Sroster pendiente.","Um lembrete do Sroster está pendente."]);
            format!("{notice} <{origin}/notifications>")
        }
        Content::Disconnects(members) => {
            let link = format!("\n<{origin}/alerts>");
            let limit = 2000usize.saturating_sub(link.encode_utf16().count());
            let summary = super::super::delivery::disconnect_message(members, locale, markdown_name, limit);
            format!("{summary}{link}")
        }
        Content::Event { character, name, server, kind, amount, stall_sale, consignment_sale, death_summary } => {
            let measured = match (kind.as_str(), amount) {
                ("no_progress", Some(minutes)) => locale.text([
                    " for at least {count} min", " · En az {count} dk.", " seit mindestens {count} Min.",
                    " durante al menos {count} min", " há pelo menos {count} min",
                ]).replace("{count}", &locale.grouped_integer(*minutes)),
                ("entitlement_ending", Some(1)) => locale.text([
                    " in under 1 day", " · 1 günden az", " in weniger als 1 Tag",
                    " en menos de 1 día", " em menos de 1 dia",
                ]).to_owned(),
                ("entitlement_ending", Some(days)) => locale.text([
                    " in under {count} days", " · {count} günden az", " in weniger als {count} Tagen",
                    " en menos de {count} días", " em menos de {count} dias",
                ]).replace("{count}", &locale.grouped_integer(*days)),
                (_, Some(level)) => format!(" · {}", locale.grouped_integer(*level)),
                _ => String::new(),
            };
            let title = format!("{}{measured} · {} · {}",label(kind, locale),markdown_name(name),markdown_name(server));
            if let Some(sale) = stall_sale {
                let buyer = markdown_name(&sale.buyer);
                let slot = locale.text(["Slot", "Yuva", "Platz", "Espacio", "Espaço"]);
                let model = locale.text(["Model", "Model", "Modell", "Modelo", "Modelo"]);
                let gold = locale.text(["gold", "altın", "Gold", "oro", "ouro"]);
                let buyer_label = locale.text(["Buyer", "Alıcı", "Käufer", "Comprador", "Comprador"]);
                let detail = sale.listing.as_ref().map_or_else(|| format!("{slot} {}", sale.slot), |listing| {
                    let item = listing.name.as_deref().map(markdown_name).unwrap_or_else(|| format!("{model} {}", listing.model));
                    let quantity = locale.grouped_integer(listing.quantity.into());
                    let amount = locale.grouped_integer(listing.total_gold);
                    format!("{item} × {quantity} · {amount} {gold}")
                });
                format!("{title}\n{detail} · {buyer_label} {buyer}\n<{origin}/alerts>")
            } else if let Some(sale) = consignment_sale {
                let detail = super::super::delivery::describe_consignment_sale(sale, locale, markdown_name);
                format!("{title}\n{detail}\n<{origin}/alerts>")
            } else if let Some(summary) = death_summary {
                let detail = super::super::delivery::describe_death(summary, locale, markdown_name);
                format!("{title}\n{detail}\n<{origin}/alerts>")
            } else if kind == ITEM_WATCH {
                format!("{title}\n<{origin}/alerts>")
            } else {
                format!("{title}\n<{origin}/characters/{character}>")
            }
        }
    };
    json!({"content":message,"allowed_mentions":{"parse":[]},"flags":4})
}

fn seconds(headers: &HeaderMap, field: &str) -> Option<i64> {
    headers.get(field)?.to_str().ok()?.parse::<f64>().ok()
        .filter(|delay| delay.is_finite() && *delay >= 0.)
        .map(|delay|delay.ceil().clamp(1., (i64::MAX / 2) as f64) as i64)
}

fn classify(status: StatusCode, headers: &HeaderMap) -> Outcome {
    if status.is_success() {
        let pause = if headers.get("x-ratelimit-remaining").is_some_and(|v|v=="0") {
            seconds(headers, "x-ratelimit-reset-after").unwrap_or(0)
        } else {
            0
        };
        Outcome::Sent { pause }
    } else if status == StatusCode::TOO_MANY_REQUESTS {
        Outcome::Throttled {
            seconds: seconds(headers, "retry-after")
                .or_else(||seconds(headers,"x-ratelimit-reset-after")).unwrap_or(5),
            global: headers.get("x-ratelimit-global").is_some_and(|v|v=="true")
                || headers.get("x-ratelimit-scope").is_some_and(|v|v=="global"),
        }
    } else if matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::NOT_FOUND) {
        Outcome::Rejected
    } else if status.is_server_error() {
        // Discord may have accepted the message before an error reached us.
        Outcome::Unconfirmed
    } else {
        Outcome::Failed
    }
}

async fn send(discord: &Discord, delivery: &Delivery, origin: &str) -> Outcome {
    let Ok(mut endpoint) = discord.vault.open(delivery.player,&delivery.webhook) else {
        return Outcome::Failed;
    };
    endpoint.query_pairs_mut().append_pair("wait", "true");
    let response = discord.http.post(endpoint)
        .header("content-type","application/json")
        .body(payload(&delivery.content,origin,delivery.locale).to_string())
        .send().await;
    match response {
        Ok(response) => classify(response.status(), response.headers()),
        Err(_) => Outcome::Unconfirmed,
    }
}

pub(crate) async fn run(app: App) {
    let Some(discord) = app.discord.clone() else { return };
    let mut timer = tokio::time::interval(Duration::from_secs(1));
    timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut global_pause = 0;
    loop {
        timer.tick().await;
        let now = Utc::now().timestamp();
        if now < global_pause {
            continue;
        }
        let delivery = match app.db(move |db| queue::claim(db,now)).await {
            Ok(Some(delivery)) => delivery,
            Ok(None) => continue,
            Err(_) => {
                eprintln!("Discord delivery queue unavailable.");
                continue;
            }
        };
        let outcome = send(&discord,&delivery,&app.origin).await;
        let now = Utc::now().timestamp();
        if let Outcome::Throttled { seconds, global:true } = &outcome {
            global_pause = now + *seconds;
        }
        if app.db(move |db| queue::finish(db,&delivery,outcome,now)).await.is_err() {
            eprintln!("Discord delivery receipt unavailable.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stall_sale_uses_exact_details_and_suppresses_mentions() {
        use crate::history::{StallSale, StallSaleListing};

        let notification = payload(&Content::Event {
            character: 19,
            name: "Seller".into(),
            server: "Fixture server".into(),
            kind: "stall_sale".into(),
            consignment_sale: None,
            death_summary: None,
            amount: None,
            stall_sale: Some(StallSale {
                slot: 2,
                buyer: "@everyone".into(),
                listing: Some(StallSaleListing {
                    model: 731,
                    name: Some("Fixture *item*".into()),
                    quantity: 3,
                    total_gold: 9_007_199_254_740_993,
                }),
            }),
        }, "https://local.example", Locale::PtBr);
        assert!(notification["content"].as_str().unwrap().contains(
            "Fixture \\*item\\* × 3 · 9.007.199.254.740.993 ouro · Comprador @everyone"
        ));
        assert!(notification["content"].as_str().unwrap().ends_with("<https://local.example/alerts>"));
        assert_eq!(notification["allowed_mentions"]["parse"], json!([]));
    }

    #[test]
    fn death_alert_details_are_localized_and_do_not_trigger_mentions() {
        use crate::history::death_recap::Summary;

        let notification = payload(&Content::Event {
            character: 19,
            name: "Blade".into(),
            server: "Legion".into(),
            kind: "death".into(),
            amount: None,
            stall_sale: None,
            consignment_sale: None,
            death_summary: Some(Summary { killer: "@everyone *Wolf*".into(), damage: 25_000 }),
        }, "https://local.example", Locale::De);
        let content = notification["content"].as_str().unwrap();
        assert!(content.contains("Der tödliche Treffer von @everyone \\*Wolf\\* verursachte 25.000 Schaden."));
        assert!(content.ends_with("\n<https://local.example/alerts>"));
        assert_eq!(notification["allowed_mentions"]["parse"], json!([]));
    }

    #[test]
    fn tracks_only_confirmed_sends_and_explicit_rate_limit_retries() {
        let mut headers = HeaderMap::new();
        headers.insert("retry-after","1.2".parse().unwrap());
        headers.insert("x-ratelimit-scope","global".parse().unwrap());
        assert!(matches!(classify(StatusCode::TOO_MANY_REQUESTS,&headers),
            Outcome::Throttled { seconds:2,global:true }));
        assert!(matches!(classify(StatusCode::BAD_GATEWAY,&headers),Outcome::Unconfirmed));
        assert!(matches!(classify(StatusCode::NOT_FOUND,&headers),Outcome::Rejected));
        assert!(matches!(classify(StatusCode::BAD_REQUEST,&headers),Outcome::Failed));
        headers.insert("x-ratelimit-remaining","0".parse().unwrap());
        headers.insert("x-ratelimit-reset-after","4.5".parse().unwrap());
        assert!(matches!(classify(StatusCode::OK,&headers),Outcome::Sent { pause:5 }));
    }
}
