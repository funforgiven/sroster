use super::*;
use crate::tests::fixture;

#[test]
fn only_a_fresh_authentication_time_confirms_the_attempt() {
    assert!(fresh(Some(120), 100, 130));
    assert!(fresh(Some(100), 100, 130));
    assert!(!fresh(None, 100, 130));
    assert!(!fresh(Some(75), 100, 130));
    assert!(!fresh(Some(150), 100, 130));
    assert!(!fresh(Some(100), 100, 720));
}

#[tokio::test]
async fn verified_subject_and_original_browser_are_required_for_a_deletion_proof() {
    let (_tmp, app, session_token) = fixture().await;
    let session = digest(&session_token);
    let match_session = session.clone();
    app.db(move |db| {
        db.execute("UPDATE sroster_player SET issuer=?1 WHERE id=2", [issuer()])?;
        db.execute(
            "INSERT INTO oidc_deletion_attempts VALUES('binding','state','nonce','verifier',?1,unixepoch(),unixepoch()+60)",
            [&match_session],
        )?;
        assert!(consume_attempt(db, "binding", "different")?.is_none());
        assert!(consume_attempt(db, "binding", "state")?.is_some());
        assert!(consume_attempt(db, "binding", "state")?.is_none());
        Ok(())
    }).await.unwrap();
    let mut browser = HeaderMap::new();
    browser.insert(
        header::COOKIE,
        format!("sroster_session={session_token}").parse().unwrap(),
    );
    let now = chrono::Utc::now().timestamp();
    for (headers, subject, time) in [
        (HeaderMap::new(), "friend", Some(now)),
        (browser.clone(), "owner", Some(now)),
        (browser.clone(), "friend", Some(now - 60)),
    ] {
        let rejected = finish_verification(
            &app, &headers, session.clone(), now - 1, subject.into(), time,
        ).await.unwrap();
        assert_eq!(rejected.headers()[header::LOCATION], "/account?delete_verification=failed");
        assert_eq!(rejected.headers().get_all(header::SET_COOKIE).iter().count(), 1);
    }
    let accepted = finish_verification(
        &app, &browser, session.clone(), now - 1, "friend".into(), Some(now),
    ).await.unwrap();
    assert_eq!(accepted.headers()[header::LOCATION], "/account");
    assert!(accepted.headers().get_all(header::SET_COOKIE).iter().any(|cookie| {
        cookie.to_str().unwrap().starts_with("sroster_delete_proof=")
            && cookie.to_str().unwrap().contains("Path=/api/account/delete")
    }));
    app.db(move |db| {
        db.execute(
            "INSERT INTO oidc_deletion_attempts VALUES('new','state','nonce','verifier',?1,unixepoch(),unixepoch()+60)",
            [&session],
        )?;
        db.execute("DELETE FROM web_sessions WHERE digest=?1", [&session])?;
        assert!(consume_attempt(db, "new", "state")?.is_none());
        assert!(!db.prepare("SELECT 1 FROM account_deletion_proofs")?.exists([])?);
        Ok(())
    }).await.unwrap();
}
