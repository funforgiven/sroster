use axum::{Json, extract::State, http::{HeaderMap, StatusCode}};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use ring::hmac;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{auth, db::{ApiError, App, Result}};

use super::missing;

fn invalid() -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, "Enter one email address or friend code.")
}

fn review_again() -> ApiError {
    ApiError(StatusCode::CONFLICT, "Review the recipient again.")
}

pub(crate) fn normalized_email(input: &str) -> Option<String> {
    let email = input.trim();
    let (local, domain) = email.split_once('@')?;
    if email.len() > 254 || local.is_empty() || local.len() > 64
        || local.chars().any(|c| c.is_whitespace() || c.is_control())
        || !domain.split('.').all(|label| {
            !label.is_empty() && label.len() <= 63 && !label.starts_with('-') && !label.ends_with('-')
                && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
    {
        return None;
    }
    Some(format!("{local}@{}", domain.to_ascii_lowercase()))
}

pub(crate) fn email_key(secret: &str) -> hmac::Key {
    let root = hmac::Key::new(hmac::HMAC_SHA256, secret.as_bytes());
    let derived = hmac::sign(&root, b"sroster:friend-recipient-email-key:v1");
    hmac::Key::new(hmac::HMAC_SHA256, derived.as_ref())
}

pub(crate) fn email_digest(key: &hmac::Key, normalized: &str) -> String {
    URL_SAFE_NO_PAD.encode(hmac::sign(key, normalized.as_bytes()))
}

pub(crate) fn save_verified_email(db: &Connection, player: i64, digest: Option<&str>) -> Result<()> {
    if let Some(digest) = digest {
        db.execute("INSERT INTO player_verified_emails(player,digest) VALUES(?1,?2)
            ON CONFLICT(player) DO UPDATE SET digest=excluded.digest", params![player, digest])?;
    } else {
        db.execute("DELETE FROM player_verified_emails WHERE player=?1", [player])?;
    }
    Ok(())
}

fn choose_another(owner: i64, recipient: i64) -> Result<()> {
    if owner == recipient {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Choose another player."));
    }
    Ok(())
}

fn by_code(db: &Connection, owner: i64, code: &str) -> Result<(i64, String)> {
    let normalized = uuid::Uuid::parse_str(code.trim())
        .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "Invalid friend code."))?
        .simple()
        .to_string();
    let (id, name) = db.query_row("SELECT p.id,coalesce(n.nickname,p.display_name) FROM sroster_player p
         LEFT JOIN player_nicknames n ON n.player=p.id WHERE p.friend_code=?1",
        [normalized], |r| Ok((r.get(0)?, r.get(1)?)),
    ).optional()?.ok_or_else(missing)?;
    choose_another(owner, id)?;
    Ok((id, name))
}

// An address must currently resolve to exactly one provisioned Sroster profile.
const UNIQUE_ADDRESS: &str = "(SELECT count(*) FROM player_verified_emails other WHERE other.digest=e.digest)=1";

pub(super) fn resolve(db: &Connection, owner: &auth::User, code: Option<&str>, review: Option<&str>) -> Result<i64> {
    match (code, review) {
        (Some(code), None) => Ok(by_code(db, owner.id, code)?.0),
        (None, Some(token)) => {
            if token.len() != 43 || !token.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
                return Err(review_again());
            }
            let id = db.query_row(&format!("SELECT r.recipient FROM friend_recipient_reviews r
                JOIN player_verified_emails e ON e.player=r.recipient AND e.digest=r.email_digest
                WHERE r.digest=?1 AND r.session=?2 AND r.expires_at>unixepoch() AND {UNIQUE_ADDRESS}"),
                params![auth::digest(token), owner.session_digest()], |r| r.get(0),
            ).optional()?.ok_or_else(review_again)?;
            choose_another(owner.id, id)?;
            Ok(id)
        }
        _ => Err(invalid()),
    }
}

#[derive(Deserialize)]
pub struct Lookup {
    friend_code: Option<String>,
    email: Option<String>,
}

pub async fn review(State(app): State<App>, headers: HeaderMap, Json(req): Json<Lookup>) -> Result<Json<Value>> {
    let owner = auth::writer(&app, &headers).await?;
    let email = match (req.friend_code, req.email) {
        (Some(code), None) => {
            let name = app.db(move |db| Ok(by_code(db, owner.id, &code)?.1)).await?;
            return Ok(Json(json!({"recipient": name})));
        }
        (None, Some(email)) => normalized_email(&email).ok_or_else(invalid)?,
        _ => return Err(invalid()),
    };
    let key = app.recipient_email_key.as_deref().ok_or(ApiError(
        StatusCode::SERVICE_UNAVAILABLE, "Email recipient lookup is unavailable.",
    ))?;
    let digest = email_digest(key, &email);
    let token = auth::random();
    let token_digest = auth::digest(&token);
    let recipient = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let counted = tx.execute("INSERT INTO friend_email_lookup_limits(player,minute,lookups)
            VALUES(?1,unixepoch()/60,1) ON CONFLICT(player) DO UPDATE SET minute=excluded.minute,
                lookups=CASE WHEN minute=excluded.minute THEN lookups+1 ELSE 1 END
            WHERE minute<>excluded.minute OR lookups<10", [owner.id])?;
        if counted == 0 {
            return Err(ApiError(StatusCode::TOO_MANY_REQUESTS, "Wait a minute before looking up another email address."));
        }
        let found: Option<(i64, String)> = tx.query_row(&format!("SELECT p.id,coalesce(n.nickname,p.display_name)
            FROM player_verified_emails e JOIN sroster_player p ON p.id=e.player
            LEFT JOIN player_nicknames n ON n.player=p.id
            WHERE e.digest=?1 AND {UNIQUE_ADDRESS}"), [&digest], |r| Ok((r.get(0)?, r.get(1)?)),
        ).optional()?;
        let name = match found {
            Some((id, name)) if id != owner.id => {
                tx.execute("DELETE FROM friend_recipient_reviews WHERE expires_at<=unixepoch()", [])?;
                let inserted = tx.execute("INSERT INTO friend_recipient_reviews(digest,session,recipient,email_digest,expires_at)
                    SELECT ?1,digest,?3,?4,min(expires,unixepoch()+300) FROM web_sessions
                    WHERE digest=?2 AND player=?5 AND expires>unixepoch()",
                    params![token_digest, owner.session_digest(), id, digest, owner.id])?;
                if inserted == 0 {
                    return Err(auth::unauthenticated());
                }
                Some(name)
            }
            _ => None,
        };
        tx.commit()?;
        Ok(name)
    }).await?.ok_or_else(missing)?;
    Ok(Json(json!({"recipient": recipient, "recipient_review": token})))
}
