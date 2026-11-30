use crate::db::{ApiError, Result};
use axum::http::StatusCode;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use rand::RngCore;
use ring::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use url::Url;

const NONCE_BYTES: usize = 12;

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

pub(super) struct Vault(LessSafeKey);

impl Vault {
    pub(super) fn from_env(value: &str) -> anyhow::Result<Self> {
        let bytes = URL_SAFE_NO_PAD.decode(value).map_err(|_| invalid_key())?;
        let key = UnboundKey::new(&AES_256_GCM, &bytes).map_err(|_| invalid_key())?;
        Ok(Self(LessSafeKey::new(key)))
    }

    pub(super) fn seal(&self, player: i64, endpoint: &Url) -> Result<Vec<u8>> {
        let mut nonce = [0; NONCE_BYTES];
        rand::rngs::OsRng.fill_bytes(&mut nonce);
        let mut secret = endpoint.as_str().as_bytes().to_vec();
        self.0.seal_in_place_append_tag(
            Nonce::assume_unique_for_key(nonce), Aad::from(player.to_be_bytes()), &mut secret,
        ).map_err(|_| vault_error())?;
        let mut encoded = nonce.to_vec();
        encoded.extend_from_slice(&secret);
        Ok(encoded)
    }

    pub(super) fn open(&self, player: i64, stored: &[u8]) -> Result<Url> {
        if stored.len() < NONCE_BYTES + AES_256_GCM.tag_len() {
            return Err(vault_error());
        }
        let (nonce, sealed) = stored.split_at(NONCE_BYTES);
        let mut secret = sealed.to_vec();
        let raw = self.0.open_in_place(
            Nonce::try_assume_unique_for_key(nonce).map_err(|_| vault_error())?,
            Aad::from(player.to_be_bytes()),
            &mut secret,
        ).map_err(|_| vault_error())?;
        endpoint(std::str::from_utf8(raw).map_err(|_| vault_error())?).map_err(|_| vault_error())
    }
}

fn invalid_key() -> anyhow::Error {
    anyhow::anyhow!("SROSTER_ALERT_KEY must encode 32 bytes as unpadded base64url.")
}

fn vault_error() -> ApiError {
    ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Discord webhook could not be opened.")
}
