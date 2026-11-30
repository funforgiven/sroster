use super::wire::BrowserKeys;
use crate::db::{ApiError, Result};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use url::Url;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Keys {
    p256dh: String,
    auth: String,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Subscription {
    pub(super) endpoint: String,
    pub(super) expiration_time: Option<i64>,
    keys: Keys,
}

fn invalid_subscription() -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, "Use a supported browser push subscription.")
}

pub(super) fn endpoint(raw: &str) -> Result<Url> {
    if raw.len()>2048 || raw.bytes().any(|byte|byte.is_ascii_control() || byte.is_ascii_whitespace()) {
        return Err(invalid_subscription());
    }
    let url = Url::parse(raw).map_err(|_|invalid_subscription())?;
    let host = url.host_str().ok_or_else(invalid_subscription)?;
    let known = match host {
        "fcm.googleapis.com" => url.path().starts_with("/fcm/send/") || url.path().starts_with("/wp/"),
        "updates.push.services.mozilla.com" | "push.services.mozilla.com" => url.path().starts_with("/wpush/"),
        _ if host.ends_with(".push.apple.com") => url.path().len()>1,
        _ if host.ends_with(".notify.windows.com") => url.path()=="/w/" || url.path()=="/w",
        _ => false,
    };
    if !known || url.scheme()!="https" || url.port().is_some() || !url.username().is_empty()
        || url.password().is_some() || url.fragment().is_some() {
        return Err(invalid_subscription());
    }
    Ok(url)
}

impl Subscription {
    pub(super) fn validate(&self) -> Result<Url> {
        let url = endpoint(&self.endpoint)?;
        self.browser_keys()?;
        Ok(url)
    }

    pub(super) fn browser_keys(&self) -> Result<BrowserKeys> {
        BrowserKeys::decode(&self.keys.p256dh,&self.keys.auth).map_err(|_|invalid_subscription())
    }
}
