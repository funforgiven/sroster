use crate::db::{ApiError, Result};
use axum::http::StatusCode;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use rand::RngCore;
use ring::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};

const NONCE_BYTES: usize = 12;

pub(super) struct Vault(LessSafeKey);

impl Vault {
    pub(super) fn load(value: &str) -> anyhow::Result<Self> {
        let bytes = URL_SAFE_NO_PAD.decode(value).map_err(|_| invalid_key())?;
        let key = UnboundKey::new(&AES_256_GCM, &bytes).map_err(|_| invalid_key())?;
        Ok(Self(LessSafeKey::new(key)))
    }

    pub(super) fn seal(&self, scope: &[u8], plaintext: &[u8]) -> Result<Vec<u8>> {
        let mut nonce = [0; NONCE_BYTES];
        rand::rngs::OsRng.fill_bytes(&mut nonce);
        let mut secret = plaintext.to_vec();
        self.0.seal_in_place_append_tag(
            Nonce::assume_unique_for_key(nonce), Aad::from(scope), &mut secret,
        ).map_err(|_| vault_error())?;
        let mut encoded = nonce.to_vec();
        encoded.extend_from_slice(&secret);
        Ok(encoded)
    }

    pub(super) fn open(&self, scope: &[u8], stored: &[u8]) -> Result<Vec<u8>> {
        if stored.len() < NONCE_BYTES + AES_256_GCM.tag_len() {
            return Err(vault_error());
        }
        let (nonce, sealed) = stored.split_at(NONCE_BYTES);
        let mut plaintext = sealed.to_vec();
        let length = self.0.open_in_place(
            Nonce::try_assume_unique_for_key(nonce).map_err(|_| vault_error())?,
            Aad::from(scope),
            &mut plaintext,
        ).map_err(|_| vault_error())?.len();
        plaintext.truncate(length);
        Ok(plaintext)
    }
}

fn invalid_key() -> anyhow::Error {
    anyhow::anyhow!("SROSTER_ALERT_KEY must encode 32 bytes as unpadded base64url.")
}

fn vault_error() -> ApiError {
    ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Alert credentials could not be opened.")
}
