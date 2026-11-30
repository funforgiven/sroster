use super::super::credentials;
use crate::db::{ApiError, Result};
use axum::http::StatusCode;
use url::Url;

pub(super) fn endpoint(raw: &str) -> Result<Url> {
    let raw = raw.trim();
    if raw.len() > 512 || raw.bytes().any(|b| b.is_ascii_control()) {
        return Err(invalid_endpoint());
    }
    let url = Url::parse(raw).map_err(|_| invalid_endpoint())?;
    if url.scheme() != "https"
        || url.host_str() != Some("discord.com")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(invalid_endpoint());
    }
    let path: Vec<_> = url.path_segments().ok_or_else(invalid_endpoint)?.collect();
    let (id, token) = match path[..] {
        ["api", "webhooks", id, token] | ["api", "v10", "webhooks", id, token] => (id, token),
        _ => return Err(invalid_endpoint()),
    };
    if !id.bytes().all(|b| b.is_ascii_digit())
        || !id.parse::<u64>().is_ok_and(|id| id != 0)
        || !(20..=256).contains(&token.len())
        || !token.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err(invalid_endpoint());
    }
    Url::parse(&format!("https://discord.com/api/v10/webhooks/{id}/{token}"))
        .map_err(|_| invalid_endpoint())
}

fn invalid_endpoint() -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, "Enter the HTTPS webhook URL copied from Discord.")
}

pub(super) struct Vault(credentials::Vault);

impl Vault {
    pub(super) fn from_env(value: &str) -> anyhow::Result<Self> {
        Ok(Self(credentials::Vault::load(value)?))
    }

    pub(super) fn seal(&self, player: i64, endpoint: &Url) -> Result<Vec<u8>> {
        self.0.seal(&player.to_be_bytes(),endpoint.as_str().as_bytes())
    }

    pub(super) fn open(&self, player: i64, stored: &[u8]) -> Result<Url> {
        let raw = self.0.open(&player.to_be_bytes(),stored)?;
        endpoint(std::str::from_utf8(&raw).map_err(|_| vault_error())?).map_err(|_| vault_error())
    }
}

fn vault_error() -> ApiError {
    ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Discord webhook could not be opened.")
}
