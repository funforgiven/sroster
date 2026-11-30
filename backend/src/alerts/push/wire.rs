use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use ring::{
    aead::{AES_128_GCM, Aad, LessSafeKey, Nonce, UnboundKey},
    agreement::{self, ECDH_P256, EphemeralPrivateKey, UnparsedPublicKey},
    error::Unspecified,
    hkdf::{self, HKDF_SHA256},
    rand::{SecureRandom, SystemRandom},
    signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair},
};
use serde_json::json;
use url::Url;

const PUBLIC_BYTES: usize = 65;
const SECRET_BYTES: usize = 16;
const RECORD_SIZE: u32 = 4096;

pub(super) struct Vapid {
    key: EcdsaKeyPair,
    public: String,
    subject: String,
}

impl Vapid {
    pub(super) fn load(encoded: &str, subject: String) -> anyhow::Result<Self> {
        let key_error = || anyhow::anyhow!("SROSTER_PUSH_VAPID_KEY must be a base64url P-256 PKCS#8 private key.");
        let bytes = URL_SAFE_NO_PAD.decode(encoded).map_err(|_| key_error())?;
        let key = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &bytes, &SystemRandom::new())
            .map_err(|_| key_error())?;
        let contact = Url::parse(&subject).ok().filter(|url| {
            matches!(url.scheme(), "https" | "mailto")
                && url.username().is_empty() && url.password().is_none()
                && url.fragment().is_none()
                && (url.scheme() != "mailto" || (url.path().contains('@') && url.query().is_none()))
                && subject.len() <= 320
        });
        if contact.is_none() {
            anyhow::bail!("SROSTER_PUSH_SUBJECT must be an HTTPS or mailto contact URI.");
        }
        let public = URL_SAFE_NO_PAD.encode(key.public_key().as_ref());
        Ok(Self { key, public, subject })
    }

    pub(super) fn public(&self) -> &str {
        &self.public
    }

    pub(super) fn authorization(&self, endpoint: &Url, now: i64) -> Result<String, Unspecified> {
        let header = URL_SAFE_NO_PAD.encode(br#"{"typ":"JWT","alg":"ES256"}"#);
        let claims = URL_SAFE_NO_PAD.encode(json!({
            "aud":endpoint.origin().ascii_serialization(),
            "exp":now+3600,
            "sub":self.subject,
        }).to_string());
        let input = format!("{header}.{claims}");
        let signature = self.key.sign(&SystemRandom::new(), input.as_bytes())?;
        Ok(format!("vapid t={input}.{}, k={}", URL_SAFE_NO_PAD.encode(signature.as_ref()), self.public))
    }
}

#[derive(Clone)]
pub(super) struct BrowserKeys {
    public: [u8; PUBLIC_BYTES],
    auth: [u8; SECRET_BYTES],
}

impl BrowserKeys {
    pub(super) fn decode(public: &str, auth: &str) -> Result<Self, Unspecified> {
        if public.len() != 87 || auth.len() != 22 {
            return Err(Unspecified);
        }
        let auth = URL_SAFE_NO_PAD.decode(auth).map_err(|_| Unspecified)?
            .try_into().map_err(|_| Unspecified)?;
        let public: [u8; PUBLIC_BYTES] = URL_SAFE_NO_PAD.decode(public).map_err(|_| Unspecified)?
            .try_into().map_err(|_| Unspecified)?;
        if public[0] != 4 {
            return Err(Unspecified);
        }
        // Reject unusable curve points at subscription time.
        let peer = UnparsedPublicKey::new(&ECDH_P256, &public);
        let probe = EphemeralPrivateKey::generate(&ECDH_P256, &SystemRandom::new())?;
        agreement::agree_ephemeral(probe, &peer, |_| ())?;
        Ok(Self { public, auth })
    }
}

struct OutputLength<const N: usize>;
impl<const N: usize> hkdf::KeyType for OutputLength<N> {
    fn len(&self) -> usize { N }
}

fn expand<const N: usize>(prk: &hkdf::Prk, info: &[&[u8]]) -> Result<[u8; N], Unspecified> {
    let mut result = [0; N];
    prk.expand(info, OutputLength::<N>)?.fill(&mut result)?;
    Ok(result)
}

fn encrypt_record(
    keys: &BrowserKeys,
    sender: &[u8],
    shared: &[u8],
    salt: [u8; SECRET_BYTES],
    message: &[u8],
) -> Result<Vec<u8>, Unspecified> {
    // RFC 8291 uses application-server and browser keys in this exact context.
    let combined = hkdf::Salt::new(HKDF_SHA256, &keys.auth).extract(shared);
    let material = expand::<32>(&combined, &[b"WebPush: info\0", &keys.public, sender])?;
    let key = hkdf::Salt::new(HKDF_SHA256, &salt).extract(&material);
    let cek = expand::<16>(&key, &[b"Content-Encoding: aes128gcm\0"])?;
    let nonce = expand::<12>(&key, &[b"Content-Encoding: nonce\0"])?;
    let cipher = LessSafeKey::new(UnboundKey::new(&AES_128_GCM,&cek)?);
    let mut encrypted = message.to_vec();
    encrypted.push(2);
    cipher.seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::empty(), &mut encrypted)?;
    let mut body = Vec::with_capacity(86 + encrypted.len());
    body.extend_from_slice(&salt);
    body.extend_from_slice(&RECORD_SIZE.to_be_bytes());
    body.push(PUBLIC_BYTES as u8);
    body.extend_from_slice(sender);
    body.extend_from_slice(&encrypted);
    Ok(body)
}

pub(super) fn encrypt(keys: &BrowserKeys, message: &[u8]) -> Result<Vec<u8>, Unspecified> {
    if message.len() > 3993 {
        return Err(Unspecified);
    }
    let rng = SystemRandom::new();
    let sender = EphemeralPrivateKey::generate(&ECDH_P256, &rng)?;
    let public = sender.compute_public_key()?;
    let peer = UnparsedPublicKey::new(&ECDH_P256, &keys.public);
    let mut salt = [0; SECRET_BYTES];
    rng.fill(&mut salt)?;
    agreement::agree_ephemeral(sender, &peer, |shared| {
        encrypt_record(keys, public.as_ref(), shared, salt, message)
    })?
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey as VerificationKey};
    use serde_json::Value;

    #[test]
    fn encryption_matches_rfc_8291_section_five() {
        let decode = |value| URL_SAFE_NO_PAD.decode(value).unwrap();
        let keys = BrowserKeys::decode(
            concat!("BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcx","aOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4"),
            "BTBZMqHH6r4Tts7J_aSIgg",
        ).unwrap();
        let sender = decode(concat!("BP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIg","Dll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A8"));
        let shared = decode("kyrL1jIIOHEzg3sM2ZWRHDRB62YACZhhSlknJ672kSs");
        let salt = decode("DGv6ra1nlYgDCS1FRnbzlw").try_into().unwrap();
        let message = decode("V2hlbiBJIGdyb3cgdXAsIEkgd2FudCB0byBiZSBhIHdhdGVybWVsb24");
        let expected = concat!(
            "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27ml",
            "mlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPT",
            "pK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN",
        );
        let body = encrypt_record(&keys,&sender,&shared,salt,&message).unwrap();
        assert_eq!(URL_SAFE_NO_PAD.encode(body),expected);
        assert!(encrypt(&keys,&vec![0;3994]).is_err());
    }

    #[test]
    fn vapid_signs_only_the_provider_origin_and_a_bounded_expiry() {
        let document = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING,&SystemRandom::new()).unwrap();
        let signing = Vapid::load(&URL_SAFE_NO_PAD.encode(document.as_ref()),"mailto:push@example.com".into()).unwrap();
        let endpoint = Url::parse("https://fcm.googleapis.com/fcm/send/fixture").unwrap();
        let auth = signing.authorization(&endpoint,10_000).unwrap();
        let (jwt, key) = auth.strip_prefix("vapid t=").unwrap().split_once(", k=").unwrap();
        assert_eq!(key,signing.public());
        let (signed,signature) = jwt.rsplit_once('.').unwrap();
        let (_,claims) = signed.split_once('.').unwrap();
        let claims: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(claims).unwrap()).unwrap();
        assert_eq!(claims["aud"],"https://fcm.googleapis.com");
        assert_eq!(claims["exp"],13_600);
        assert_eq!(claims["sub"],"mailto:push@example.com");
        VerificationKey::new(&ECDSA_P256_SHA256_FIXED,URL_SAFE_NO_PAD.decode(key).unwrap())
            .verify(signed.as_bytes(),&URL_SAFE_NO_PAD.decode(signature).unwrap()).unwrap();
    }
}
