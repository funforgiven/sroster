use super::{
    Discord,
    queue::{self, Content, Delivery, Outcome},
};
use crate::db::App;
use chrono::Utc;
use openidconnect::reqwest::{StatusCode, header::HeaderMap};
use serde_json::{Value, json};
use std::time::Duration;

fn display_kind(kind: &str) -> &str {
    match kind {
        "game_disconnect" => "Disconnected from the game",
        "back_in_game" => "Back in game",
        "hunter" => "Hunter or trader nearby",
        "thief" => "Thief nearby",
        "offline" => "Character offline",
        "observed_bot_stop" => "Bot stopped on its own",
        "level_up" => "Level up",
        "death" => "Died",
        "repeated_deaths" => "Three deaths in 30 minutes",
        "transport_death" => "Pet or transport died",
        "attack" => "Attacked by a player",
        "gm" => "GM nearby",
        "unique" => "Unique spawned",
        "alchemy" => "Alchemy finished",
        "rare_drop" => "Rare equipment drop",
        "drop" => "Equipment drop",
        _ => "Gameplay alert",
    }
}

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

pub(super) fn payload(content: &Content, origin: &str) -> Value {
    let message = match content {
        Content::Test => "Sroster test alert. Discord delivery is working.".to_owned(),
        Content::Reminder => format!("A Sroster reminder is due. <{origin}/notifications>"),
        Content::Event { character, name, server, kind, level } => {
            let measured = level.map(|level| format!(" · {level}")).unwrap_or_default();
            format!(
                "{}{measured} · {} · {}\n<{origin}/characters/{character}>",
                display_kind(kind),markdown_name(name),markdown_name(server),
            )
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
        .body(payload(&delivery.content,origin).to_string())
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
