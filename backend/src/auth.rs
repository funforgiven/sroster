use axum::{
    Json,
    extract::{Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Redirect, Response},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use openidconnect::{
    AuthorizationCode, ClientId, ClientSecret, CsrfToken, EndpointMaybeSet, EndpointNotSet,
    EndpointSet, IssuerUrl, Nonce, PkceCodeChallenge, PkceCodeVerifier, RedirectUrl, Scope,
    core::{
        CoreAuthPrompt, CoreAuthenticationFlow, CoreClient, CoreIdToken, CoreIdTokenVerifier,
        CoreProviderMetadata,
    },
    reqwest,
};
use rand::RngCore;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use crate::db::{ApiError, App, Result};
use crate::sharing::recipients;
pub mod dashboard_lock;
pub mod deletion;
pub mod sessions;

pub(crate) const DEFAULT_ISSUER: &str = "https://id.fahrican.com";
const DEFAULT_REQUIRED_GROUPS: &[&str] = &["sroster-players", "infra-admin"];

pub(crate) fn issuer() -> String {
    std::env::var("SROSTER_OIDC_ISSUER")
        .ok()
        .map(|value| value.trim().trim_end_matches('/').to_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DEFAULT_ISSUER.to_owned())
}

fn required_groups() -> Vec<String> {
    match std::env::var("SROSTER_OIDC_REQUIRED_GROUPS") {
        Ok(value) => value
            .split(',')
            .map(str::trim)
            .filter(|group| !group.is_empty())
            .map(str::to_owned)
            .collect(),
        Err(_) => DEFAULT_REQUIRED_GROUPS
            .iter()
            .map(|group| (*group).to_owned())
            .collect(),
    }
}

type Client = CoreClient<
    EndpointSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointMaybeSet,
    EndpointMaybeSet,
>;

pub fn random() -> String {
    let mut bytes = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

pub fn digest(s: &str) -> String {
    format!("{:x}", Sha256::digest(s.as_bytes()))
}

fn unavailable() -> ApiError {
    ApiError(StatusCode::SERVICE_UNAVAILABLE, "Sign-in is unavailable.")
}
fn denied() -> ApiError {
    ApiError(StatusCode::FORBIDDEN, "Sign-in could not be verified.")
}
pub fn unauthenticated() -> ApiError {
    ApiError(StatusCode::UNAUTHORIZED, "Sign in to continue.")
}

async fn client(app: &App) -> Result<(Client, reqwest::Client)> {
    let http = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|_| unavailable())?;
    let issuer = IssuerUrl::new(issuer()).map_err(|_| unavailable())?;
    let metadata = CoreProviderMetadata::discover_async(issuer, &http)
        .await
        .map_err(|_| unavailable())?;
    let c = CoreClient::from_provider_metadata(
        metadata,
        ClientId::new(std::env::var("SROSTER_OIDC_CLIENT_ID").map_err(|_| unavailable())?),
        Some(ClientSecret::new(
            std::env::var("SROSTER_OIDC_CLIENT_SECRET").map_err(|_| unavailable())?,
        )),
    )
    .set_redirect_uri(
        RedirectUrl::new(format!("{}/auth/callback", app.origin)).map_err(|_| unavailable())?,
    );
    Ok((c, http))
}

pub(crate) fn cookie(app: &App, name: &str, token: &str, ttl: u32, path: &str) -> HeaderValue {
    let secure = if app.origin.starts_with("https://") {
        "; Secure"
    } else {
        ""
    };
    format!("{name}={token}; Path={path}; Max-Age={ttl}; HttpOnly; SameSite=Lax{secure}")
        .parse()
        .unwrap()
}

pub(crate) fn read_cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|h| h.to_str().ok())
        .flat_map(|h| h.split(';'))
        .filter_map(|c| c.trim().split_once('='))
        .find(|(k, v)| *k == name && v.len() == 43)
        .map(|(_, v)| v.to_owned())
}

#[derive(Default, Deserialize)]
pub struct LoginOptions {
    #[serde(default)]
    select_account: bool,
    feedback_entry: Option<uuid::Uuid>,
    notification_target: Option<String>,
}

#[derive(Clone, Copy)]
enum Prompt {
    Default,
    SelectAccount,
    Reauthenticate,
}

fn authorization_url(
    client: &Client,
    challenge: PkceCodeChallenge,
    prompt: Prompt,
) -> (url::Url, CsrfToken, Nonce) {
    let mut authorization = client
        .authorize_url(
            CoreAuthenticationFlow::AuthorizationCode,
            CsrfToken::new_random,
            Nonce::new_random,
        )
        .add_scope(Scope::new("profile".into()))
        .add_scope(Scope::new("email".into()))
        .add_scope(Scope::new("groups".into()))
        .set_pkce_challenge(challenge);
    match prompt {
        Prompt::Default => {}
        Prompt::SelectAccount => {
            authorization = authorization.add_prompt(CoreAuthPrompt::SelectAccount);
        }
        Prompt::Reauthenticate => {
            authorization = authorization
                .add_prompt(CoreAuthPrompt::Login)
                .set_max_age(std::time::Duration::ZERO);
        }
    }
    authorization.url()
}

pub async fn login(
    State(app): State<App>,
    Query(options): Query<LoginOptions>,
) -> Result<Response> {
    let (client, _) = client(&app).await?;
    let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
    let prompt = if options.select_account {
        Prompt::SelectAccount
    } else {
        Prompt::Default
    };
    let (url, state, nonce) = authorization_url(&client, challenge, prompt);
    let binding = random();
    let hash = digest(&binding);
    let feedback_entry = options.feedback_entry.map(|id| id.to_string());
    let target = options.notification_target.filter(|path| notification_target(path).is_some());
    app.db(move |db| {
        let tx = db.transaction()?;
        tx.execute("DELETE FROM oidc_attempts WHERE expires <= unixepoch()", [])?;
        tx.execute(
            "INSERT INTO oidc_attempts(digest,state,nonce,verifier,expires,feedback_entry,notification_target)
             VALUES (?1,?2,?3,?4,unixepoch()+600,?5,?6)",
            params![hash, state.secret(), nonce.secret(), verifier.secret(), feedback_entry, target],
        )?;
        tx.commit()?;
        Ok(())
    })
    .await?;
    let mut response = Redirect::to(url.as_str()).into_response();
    response.headers_mut().append(
        header::SET_COOKIE,
        cookie(&app, "sroster_login", &binding, 600, "/auth"),
    );
    Ok(response)
}

#[derive(Deserialize)]
pub struct Callback {
    state: String,
    code: Option<String>,
}

pub async fn callback(
    State(app): State<App>,
    headers: HeaderMap,
    Query(query): Query<Callback>,
) -> Result<Response> {
    let binding = read_cookie(&headers, "sroster_login").ok_or_else(denied)?;
    let Callback { state, code } = query;
    let (nonce, verifier, deletion_attempt, destination) = app.db(move |db| {
        let hash = digest(&binding);
        if let Some((nonce, verifier, session, started)) = deletion::consume_attempt(db, &hash, &state)? {
            return Ok((nonce, verifier, Some((session, started)), None));
        }
        let (nonce, verifier, destination) = consume_login_attempt(db, &hash, &state)?;
        Ok((nonce, verifier, None, Some(destination)))
    }).await?;
    let Some(code) = code else {
        return if deletion_attempt.is_some() {
            Ok(deletion::verification_failed(&app))
        } else {
            Err(denied())
        };
    };
    let (c, http) = client(&app).await?;
    let tokens = c
        .exchange_code(AuthorizationCode::new(code))
        .map_err(|_| unavailable())?
        .set_pkce_verifier(PkceCodeVerifier::new(verifier))
        .request_async(&http)
        .await
        .map_err(|_| {
            eprintln!("OIDC code exchange rejected.");
            denied()
        })?;
    let id_token = tokens.extra_fields().id_token().ok_or_else(denied)?;
    let allowed_groups = required_groups();
    let profile = verified_profile(
        id_token,
        c.id_token_verifier(),
        c.client_id(),
        nonce,
        &allowed_groups,
    );
    if let Some((session, started)) = deletion_attempt {
        let Ok(profile) = profile else {
            return Ok(deletion::verification_failed(&app));
        };
        return deletion::finish_verification(
            &app, &headers, session, started, profile.subject, profile.authentication_time,
        ).await;
    }
    let profile = profile?;
    let email = profile.email.as_deref().zip(app.recipient_email_key.as_deref())
        .map(|(address, key)| recipients::email_digest(key, address));
    let session = random();
    let session_hash = digest(&session);
    let old = read_cookie(&headers, "sroster_session").map(|s| digest(&s));
    let push_browser = crate::alerts::push::browser_digest(&headers);
    let current_issuer = issuer();
    let forget_push = app.db(move |db| {
        let tx=db.transaction()?;
        let id:i64=tx.query_row("INSERT INTO sroster_player (issuer,subject,display_name,friend_code) VALUES (?1,?2,?3,?4)
            ON CONFLICT(issuer,subject) DO UPDATE SET display_name=excluded.display_name RETURNING id",
            params![current_issuer,profile.subject,profile.name,uuid::Uuid::new_v4().simple().to_string()], |r|r.get(0))?;
        recipients::save_verified_email(&tx, id, email.as_deref())?;
        tx.execute("DELETE FROM web_sessions WHERE digest=?1 OR expires <= unixepoch()",[old])?;
        tx.execute("INSERT INTO web_sessions VALUES (?1,?2,?3,unixepoch()+28800)",params![session_hash,id,random()])?;
        let mut forget = false;
        if let Some(browser) = push_browser {
            tx.execute("DELETE FROM push_devices WHERE browser_digest=?1 AND player!=?2",params![browser,id])?;
            forget = tx.execute("UPDATE push_devices SET session=?3 WHERE browser_digest=?1 AND player=?2",
                params![browser,id,session_hash])? == 0;
        }
        tx.commit()?;
        Ok(forget)
    }).await?;
    // Signing in can replace the session associated with the previous cookie.
    app.notify();
    let mut response = Redirect::to(destination.as_deref().unwrap_or("/")).into_response();
    response.headers_mut().append(
        header::SET_COOKIE,
        cookie(&app, "sroster_login", "", 0, "/auth"),
    );
    response.headers_mut().append(
        header::SET_COOKIE,
        cookie(&app, "sroster_session", &session, 28800, "/"),
    );
    if forget_push {
        crate::alerts::push::forget_browser(&app,response.headers_mut());
    }
    Ok(response)
}

fn consume_login_attempt(db: &Connection, hash: &str, state: &str) -> Result<(String, String, String)> {
    db.query_row(
        "DELETE FROM oidc_attempts WHERE digest=?1 AND state=?2 AND expires>unixepoch()
         RETURNING nonce,verifier,feedback_entry,notification_target",
        params![hash, state], |r| {
            let feedback: Option<String> = r.get(2)?;
            let target: Option<String> = r.get(3)?;
            Ok((r.get(0)?, r.get(1)?, login_destination(feedback.as_deref(), target.as_deref())))
        },
    ).optional()?.ok_or_else(denied)
}

fn notification_target(path: &str) -> Option<&str> {
    if matches!(path, "/alerts" | "/notifications") {
        return Some(path);
    }
    let id = path.strip_prefix("/characters/")?;
    (id.len() <= 19 && matches!(id.as_bytes().first(), Some(b'1'..=b'9'))
        && id.bytes().all(|byte| byte.is_ascii_digit()) && id.parse::<i64>().is_ok()).then_some(path)
}

fn login_destination(feedback_entry: Option<&str>, target: Option<&str>) -> String {
    feedback_entry.and_then(|entry| uuid::Uuid::parse_str(entry).ok())
        .map_or_else(|| target.and_then(notification_target).unwrap_or("/").to_owned(),
            |id| format!("/feedback/review/{id}"))
}

struct VerifiedProfile {
    subject: String,
    name: String,
    authentication_time: Option<i64>,
    email: Option<String>,
}

fn verified_profile<'a>(
    id_token: &CoreIdToken,
    verifier: CoreIdTokenVerifier<'a>,
    client_id: &ClientId,
    nonce: String,
    allowed_groups: &[String],
) -> Result<VerifiedProfile> {
    let claims = id_token
        .claims(&verifier, &Nonce::new(nonce))
        .map_err(|error| {
            use openidconnect::ClaimsVerificationError::*;
            let category = match error {
                InvalidAudience(_) => "audience",
                InvalidNonce(_) => "nonce",
                InvalidIssuer(_) => "issuer",
                Expired(_) => "expiry",
                SignatureVerification(_) => "signature",
                _ => "other claim",
            };
            eprintln!("OIDC verification rejected {category}.");
            denied()
        })?;
    // The library leaves the authorized-party check to the relying party.
    match claims.authorized_party() {
        Some(party) if party != client_id => return Err(denied()),
        None if claims.audiences().len() > 1 => return Err(denied()),
        _ => {}
    }
    // The core claims verifier checks issuer, audience, signature, expiry and nonce.
    // Enforce group membership from this same verified ID token.
    let compact = id_token.to_string();
    let payload = compact
        .split('.')
        .nth(1)
        .and_then(|s| URL_SAFE_NO_PAD.decode(s).ok())
        .ok_or_else(denied)?;
    let values: Value = serde_json::from_slice(&payload).map_err(|_| denied())?;
    let authorized_group = !allowed_groups.is_empty()
        && values["groups"]
            .as_array()
            .is_some_and(|groups| {
                groups
                    .iter()
                    .filter_map(Value::as_str)
                    .any(|group| allowed_groups.iter().any(|allowed| allowed == group))
            });
    if !authorized_group {
        return Err(denied());
    }
    let sub = claims.subject().to_string();
    if sub.is_empty() || sub.len() > 255 {
        return Err(denied());
    }
    let name: String = values["name"]
        .as_str()
        .or_else(|| values["preferred_username"].as_str())
        .unwrap_or("Player")
        .chars()
        .take(255)
        .collect();
    let email = claims.email().filter(|_| claims.email_verified() == Some(true))
        .and_then(|email| recipients::normalized_email(email.as_str()));
    Ok(VerifiedProfile { subject: sub, name, authentication_time: claims.auth_time().map(|time| time.timestamp()), email })
}

#[derive(Clone, Serialize)]
pub struct User {
    #[serde(skip)]
    pub id: i64,
    pub name: String,
    pub friend_code: String,
    #[serde(skip)]
    pub csrf: String,
    #[serde(skip)]
    session: String,
    pub pin_configured: bool,
    pub locked: bool,
}

impl User {
    pub(crate) fn session_digest(&self) -> &str {
        &self.session
    }

    fn cache_scope(&self) -> String {
        digest(&format!("browser-cache:{}", self.session_digest()))
    }

    fn check_cache_scope(&self, expected: Option<&[u8]>) -> Result<()> {
        if expected.is_some_and(|value| value != self.cache_scope().as_bytes()) {
            return Err(ApiError(StatusCode::CONFLICT, "The browser session changed. Try again."));
        }
        Ok(())
    }
}

pub async fn user(app: &App, headers: &HeaderMap) -> Result<User> {
    user_with_scope(app, headers, None).await
}

pub(crate) async fn user_with_scope(app: &App, headers: &HeaderMap, query_scope: Option<String>) -> Result<User> {
    let hash = digest(&read_cookie(headers, "sroster_session").ok_or_else(unauthenticated)?);
    let device = sessions::device(headers);
    let expected_scope = headers.get("x-sroster-cache-scope").cloned();
    let (user, changed) = app.db(move |db| {
        let (user, touch) = db.query_row("SELECT p.id,coalesce(n.nickname,p.display_name),p.friend_code,s.csrf,pin.player IS NOT NULL,
            pin.player IS NOT NULL AND u.session IS NULL,
            d.last_used IS NULL OR d.last_used<=unixepoch()-60 OR (d.device IS NULL AND ?2 IS NOT NULL)
            FROM web_sessions s JOIN sroster_player p ON p.id=s.player
            JOIN browser_session_details d ON d.session=s.digest
            LEFT JOIN player_nicknames n ON n.player=p.id
            LEFT JOIN dashboard_pins pin ON pin.player=p.id LEFT JOIN dashboard_unlocks u ON u.session=s.digest
            WHERE s.digest=?1 AND s.expires>unixepoch()",params![hash,device],|r| Ok((User{id:r.get(0)?,name:r.get(1)?,friend_code:r.get(2)?,csrf:r.get(3)?,
            session:hash.clone(),pin_configured:r.get(4)?,locked:r.get(5)?},r.get::<_,bool>(6)?)))
            .optional()?.ok_or_else(unauthenticated)?;
        user.check_cache_scope(expected_scope.as_ref().map(HeaderValue::as_bytes))?;
        user.check_cache_scope(query_scope.as_deref().map(str::as_bytes))?;
        let changed = touch
            && db.execute("UPDATE browser_session_details SET device=coalesce(device,?2),last_used=unixepoch()
                WHERE session=?1 AND (last_used IS NULL OR last_used<=unixepoch()-60 OR (device IS NULL AND ?2 IS NOT NULL))",
                params![hash,device])? > 0;
        Ok((user, changed))
    }).await?;
    if changed {
        let _ = app.view_changes.send(crate::live::Change::BrowserSessions(user.id));
    }
    Ok(user)
}

pub async fn writer(app: &App, headers: &HeaderMap) -> Result<User> {
    let user = csrf_user(app, headers).await?;
    if user.locked {
        return Err(ApiError(
            StatusCode::LOCKED,
            "Unlock this dashboard to make changes.",
        ));
    }
    Ok(user)
}

pub(crate) async fn csrf_user(app: &App, headers: &HeaderMap) -> Result<User> {
    let u = user(app, headers).await?;
    if let Some(origin) = headers.get(header::ORIGIN) {
        if origin.as_bytes() != app.origin.as_bytes() {
            return Err(ApiError(StatusCode::FORBIDDEN, "Origin rejected."));
        }
    }
    let token = headers
        .get("x-csrf-token")
        .map(HeaderValue::as_bytes)
        .unwrap_or_default();
    if !bool::from(u.csrf.as_bytes().ct_eq(token)) {
        return Err(ApiError(StatusCode::FORBIDDEN, "CSRF token rejected."));
    }
    Ok(u)
}

pub async fn session(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    match user(&app, &headers).await {
        Ok(u) => {
            let cache_scope = u.cache_scope();
            Ok(Json(json!({"user":u,"csrf_token":u.csrf,"cache_scope":cache_scope,
                "item_art":app.item_art.is_some() || app.native_assets.is_some(),
                "native_asset_discovery":app.native_assets.is_some()})))
        }
        Err(ApiError(StatusCode::UNAUTHORIZED, _)) => {
            Ok(Json(json!({"user":null,"csrf_token":null,"cache_scope":null})))
        }
        Err(e) => Err(e),
    }
}

pub async fn logout(State(app): State<App>, headers: HeaderMap) -> Result<Response> {
    let viewer = csrf_user(&app, &headers).await?;
    let browser = crate::alerts::push::browser_digest(&headers);
    app.db(move |db| {
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        tx.execute(
            "DELETE FROM push_devices WHERE player=?1 AND (session=?2 OR browser_digest=?3)",
            params![viewer.id,viewer.session,browser],
        )?;
        tx.execute("DELETE FROM web_sessions WHERE digest=?1", [&viewer.session])?;
        tx.commit()?;
        Ok(())
    })
    .await?;
    app.notify();
    let mut response = StatusCode::NO_CONTENT.into_response();
    response.headers_mut().append(
        header::SET_COOKIE,
        cookie(&app, "sroster_session", "", 0, "/"),
    );
    crate::alerts::push::forget_browser(&app,response.headers_mut());
    Ok(response)
}

#[cfg(test)]
mod tests;
