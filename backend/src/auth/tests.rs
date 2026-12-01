use super::*;
use openidconnect::core::{CoreJsonWebKey, CoreJsonWebKeySet};
use rsa::{
    RsaPrivateKey,
    pkcs1v15::SigningKey,
    signature::{SignatureEncoding, Signer},
    traits::PublicKeyParts,
};

#[test]
fn feedback_login_can_return_only_to_a_fixed_review_route() {
    let id = "5cb7142d-d4f8-494e-a0f1-00e30d410834";
    assert_eq!(login_destination(Some(id)), format!("/feedback/review/{id}"));
    for invalid in [None, Some("https://example.test"), Some("//example.test"), Some("/feedback/review/")] {
        assert_eq!(login_destination(invalid), "/");
    }
}

#[test]
fn signed_tokens_require_the_issuer_client_nonce_expiry_and_provisioned_organization() {
    let key = RsaPrivateKey::new(&mut rand::rngs::OsRng, 2048).unwrap();
    let public:CoreJsonWebKey=serde_json::from_value(json!({
        "kty":"RSA", "alg":"RS256", "use":"sig", "kid":"fixture",
        "n":URL_SAFE_NO_PAD.encode(key.n().to_bytes_be()), "e":URL_SAFE_NO_PAD.encode(key.e().to_bytes_be())
    })).unwrap();
    let signing_key = SigningKey::<Sha256>::new(key);
    let verifier = CoreIdTokenVerifier::new_public_client(
        ClientId::new("local".into()),
        IssuerUrl::new(ISSUER.into()).unwrap(),
        CoreJsonWebKeySet::new(vec![public]),
    );
    let now = chrono::Utc::now().timestamp();
    let claims = json!({"iss":ISSUER,"aud":["local","project"],"azp":"local","sub":"player","name":"Blade",
        "exp":now+300,"iat":now,"nonce":"attempt","urn:zitadel:iam:user:resourceowner:id":"players"});
    let verify = |claims: Value, bad_signature: bool| {
        let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"RS256","kid":"fixture"}"#);
        let input = format!("{header}.{}", URL_SAFE_NO_PAD.encode(claims.to_string()));
        let mut signature = signing_key.sign(input.as_bytes()).to_vec();
        if bad_signature {
            signature[0] ^= 1;
        }
        let token: CoreIdToken = serde_json::from_value(json!(format!(
            "{input}.{}",
            URL_SAFE_NO_PAD.encode(signature)
        )))
        .unwrap();
        verified_profile(
            &token,
            verifier.clone(),
            &ClientId::new("local".into()),
            "attempt".into(),
            Some("project"),
            "players",
        )
    };
    let profile = verify(claims.clone(), false).unwrap();
    assert_eq!(profile.subject, "player");
    assert_eq!(profile.name, "Blade");
    assert_eq!(profile.authentication_time, None);
    assert_eq!(profile.email, None);
    let mut fresh = claims.clone();
    fresh["auth_time"] = json!(now - 12);
    assert_eq!(verify(fresh, false).unwrap().authentication_time, Some(now - 12));
    let mut contact = claims.clone();
    contact["email"] = json!("Blade+guild@EXAMPLE.TEST");
    assert_eq!(verify(contact.clone(), false).unwrap().email, None);
    contact["email_verified"] = json!(false);
    assert_eq!(verify(contact.clone(), false).unwrap().email, None);
    contact["email_verified"] = json!(true);
    assert_eq!(verify(contact.clone(), false).unwrap().email.as_deref(), Some("Blade+guild@example.test"));
    contact["email"] = json!("http://example.test");
    assert_eq!(verify(contact, false).unwrap().email, None);
    assert!(verify(claims.clone(), true).is_err());
    for (field, value) in [
        ("iss", json!("https://unrelated.example")),
        ("aud", json!(["project"])),
        ("aud", json!(["local", "unrelated"])),
        ("azp", json!("some-other-client")),
        ("azp", Value::Null),
        ("nonce", json!("other")),
        ("exp", json!(now - 300)),
        (
            "urn:zitadel:iam:user:resourceowner:id",
            json!("another-org"),
        ),
        ("sub", json!("")),
    ] {
        let mut invalid = claims.clone();
        invalid[field] = value;
        assert!(verify(invalid, false).is_err(), "accepted invalid {field}");
    }
}

#[test]
fn authorization_uses_exact_callback_state_nonce_and_s256() {
    let metadata: CoreProviderMetadata = serde_json::from_value(json!({
        "issuer":ISSUER,"authorization_endpoint":format!("{ISSUER}/authorize"),
        "token_endpoint":format!("{ISSUER}/token"),"jwks_uri":format!("{ISSUER}/keys"),
        "response_types_supported":["code"],"subject_types_supported":["public"],
        "id_token_signing_alg_values_supported":["RS256"]
    }))
    .unwrap();
    let callback = "http://localhost:8000/auth/callback";
    let client = CoreClient::from_provider_metadata(
        metadata,
        ClientId::new("local".into()),
        Some(ClientSecret::new("fixture".into())),
    )
    .set_redirect_uri(RedirectUrl::new(callback.into()).unwrap());
    for (prompt, expected, max_age) in [
        (Prompt::Default, None, None),
        (Prompt::SelectAccount, Some("select_account"), None),
        (Prompt::Reauthenticate, Some("login"), Some("0")),
    ] {
        let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
        let (url, state, nonce) = authorization_url(&client, challenge, prompt);
        let pairs: std::collections::HashMap<_, _> = url.query_pairs().collect();
        assert_eq!(pairs["response_type"], "code");
        assert_eq!(pairs["redirect_uri"], callback);
        assert_eq!(pairs["state"].as_ref(), state.secret());
        assert_eq!(pairs["nonce"].as_ref(), nonce.secret());
        assert_eq!(pairs["code_challenge_method"], "S256");
        assert!(pairs["scope"].split_ascii_whitespace().any(|scope| scope == "email"));
        assert_eq!(
            pairs["code_challenge"],
            URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.secret()))
        );
        assert!(!pairs.contains_key("code_verifier"));
        assert_eq!(pairs.get("prompt").map(|v| v.as_ref()), expected);
        assert_eq!(pairs.get("max_age").map(|v| v.as_ref()), max_age);
    }
}
