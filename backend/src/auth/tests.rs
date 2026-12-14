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
    assert_eq!(login_destination(Some(id), Some("/alerts")), format!("/feedback/review/{id}"));
    for invalid in [None, Some("https://example.test"), Some("//example.test"), Some("/feedback/review/")] {
        assert_eq!(login_destination(invalid, None), "/");
    }
}

#[test]
fn notification_sign_in_targets_are_exact_local_pages() {
    for path in ["/alerts", "/notifications", "/characters/1", "/characters/9223372036854775807"] {
        assert_eq!(notification_target(path), Some(path));
        assert_eq!(login_destination(None, Some(path)), path);
    }
    for invalid in ["https://example.test", "//example.test", "/alerts?tab=1", "/alerts/",
        "/characters/1\n", "/characters/0", "/characters/01", "/characters/+1",
        "/characters/9223372036854775808", "/characters/1/3d", "/characters/%31"] {
        assert_eq!(notification_target(invalid), None, "{invalid:?}");
        assert_eq!(login_destination(None, Some(invalid)), "/");
    }
}

#[tokio::test]
async fn a_notification_destination_is_consumed_only_with_its_own_current_login_attempt() {
    let (_temp, app, _) = crate::tests::fixture().await;
    app.db(|db| {
        db.execute_batch(
            "INSERT INTO oidc_attempts(digest,state,nonce,verifier,expires,notification_target) VALUES
                ('current','state','nonce','verifier',unixepoch()+60,'/notifications'),
                ('earlier','state','nonce','verifier',unixepoch(),'/alerts'),
                ('unqualified','state','nonce','verifier',unixepoch()+60,'//example.test');",
        )?;
        assert!(consume_login_attempt(db, "different", "state").is_err());
        assert!(consume_login_attempt(db, "current", "different").is_err());
        assert!(consume_login_attempt(db, "earlier", "state").is_err());
        assert_eq!(consume_login_attempt(db, "current", "state")?,
            ("nonce".to_owned(), "verifier".to_owned(), "/notifications".to_owned()));
        assert!(consume_login_attempt(db, "current", "state").is_err());
        assert_eq!(consume_login_attempt(db, "unqualified", "state")?.2, "/");
        Ok(())
    }).await.unwrap();
}

#[test]
fn signed_tokens_require_the_issuer_client_nonce_expiry_and_required_group() {
    let key = RsaPrivateKey::new(&mut rand::rngs::OsRng, 2048).unwrap();
    let public:CoreJsonWebKey=serde_json::from_value(json!({
        "kty":"RSA", "alg":"RS256", "use":"sig", "kid":"fixture",
        "n":URL_SAFE_NO_PAD.encode(key.n().to_bytes_be()), "e":URL_SAFE_NO_PAD.encode(key.e().to_bytes_be())
    })).unwrap();
    let signing_key = SigningKey::<Sha256>::new(key);
    let verifier = CoreIdTokenVerifier::new_public_client(
        ClientId::new("local".into()),
        IssuerUrl::new(DEFAULT_ISSUER.into()).unwrap(),
        CoreJsonWebKeySet::new(vec![public]),
    );
    let now = chrono::Utc::now().timestamp();
    let claims = json!({"iss":DEFAULT_ISSUER,"aud":["local"],"azp":"local","sub":"player","name":"Blade",
        "exp":now+300,"iat":now,"nonce":"attempt","groups":["sroster-players"]});
    let allowed = vec!["sroster-players".to_owned(), "infra-admin".to_owned()];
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
            &allowed,
        )
    };
    let profile = verify(claims.clone(), false).unwrap();
    assert_eq!(profile.subject, "player");
    assert_eq!(profile.name, "Blade");
    assert_eq!(profile.authentication_time, None);
    assert_eq!(profile.email, None);
    let mut admin = claims.clone();
    admin["groups"] = json!(["infra-admin"]);
    assert_eq!(verify(admin, false).unwrap().subject, "player");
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
        ("aud", json!(["other-client"])),
        ("aud", json!(["local", "unrelated"])),
        ("azp", json!("some-other-client")),
        ("nonce", json!("other")),
        ("exp", json!(now - 300)),
        ("groups", json!(["unrelated-group"])),
        ("groups", json!([])),
        ("groups", Value::Null),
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
        "issuer":DEFAULT_ISSUER,"authorization_endpoint":format!("{DEFAULT_ISSUER}/authorize"),
        "token_endpoint":format!("{DEFAULT_ISSUER}/api/oidc/token"),"jwks_uri":format!("{DEFAULT_ISSUER}/.well-known/jwks.json"),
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
        assert!(pairs["scope"].split_ascii_whitespace().any(|scope| scope == "groups"));
        assert_eq!(
            pairs["code_challenge"],
            URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.secret()))
        );
        assert!(!pairs.contains_key("code_verifier"));
        assert_eq!(pairs.get("prompt").map(|v| v.as_ref()), expected);
        assert_eq!(pairs.get("max_age").map(|v| v.as_ref()), max_age);
    }
}
