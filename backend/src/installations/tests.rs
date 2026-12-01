use crate::{auth, router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use rusqlite::params;
use serde_json::{Value, json};
use tower::ServiceExt;

#[tokio::test]
async fn installation_status_follows_accepted_reports_and_survives_a_character_move() {
    use crate::{db::App, telemetry::{Report, save}};
    let (_temp, prior, friend) = fixture().await;
    let now = chrono::Utc::now().timestamp();
    let old_at = now - 180;
    let owner = auth::random();
    let session = auth::digest(&owner);
    prior.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [session])?;
        db.execute("INSERT INTO sroster_installation (id,name,credential_digest,owner_id,created_at)
            VALUES(2,'New PC','new-pc',1,CURRENT_TIMESTAMP)", [])?;
        db.execute("UPDATE sroster_character SET reported_at=?1,received_at=datetime(?1,'unixepoch')", [old_at])?;
        db.execute_batch("DROP TABLE installation_reports; PRAGMA user_version=111;")?;
        Ok(())
    }).await.unwrap();
    let app = App::new(prior.path.as_ref().clone(), prior.origin.to_string()).await.unwrap();
    let api = router(app.clone());
    let list = async |session: &str| {
        let response = api.clone().oneshot(Request::get("/api/installations")
            .header("cookie", format!("sroster_session={session}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap()
    };
    assert_eq!(list(&friend).await["installations"], json!([]));
    let before = list(&owner).await;
    assert_eq!(before["installations"][0]["status"], "stale");
    assert_eq!(before["installations"][0]["last_report_at"], old_at);
    assert_eq!(before["installations"][1]["status"], "awaiting_report");
    assert!(before["installations"][1]["last_report_at"].is_null());

    app.db(move |db| {
        let report = |at| Report { version: 1, at, name: "Blade".into(), server: "Legion".into(),
            level: 114, game_account_id: None, measurements: serde_json::Map::new() };
        let new_digest = "new-pc".to_owned();
        assert!(save(db, new_digest.clone(), report(now - 9), now - 7)?);
        assert!(!save(db, new_digest.clone(), report(now - 9), now - 6)?);
        assert_eq!(save(db, new_digest, report(now - 10), now - 5).unwrap_err().0, 409);
        assert_eq!(db.query_row("SELECT installation_id FROM sroster_character WHERE id=1", [], |r| r.get::<_, i64>(0))?, 2);
        Ok(())
    }).await.unwrap();
    let reported = list(&owner).await;
    assert_eq!(reported["installations"][0]["last_report_at"], old_at);
    assert_eq!(reported["installations"][1]["status"], "reporting");
    assert_eq!(reported["installations"][1]["last_report_at"], now - 7);
    assert!(reported["now"].as_i64().unwrap() >= now - 7);

    let revoke = api.clone().oneshot(Request::post("/api/installations/2/revoke")
        .header("cookie", format!("sroster_session={owner}"))
        .header("x-csrf-token", "fixture-csrf")
        .body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(revoke.status(), 204);
    let after = list(&owner).await;
    assert_eq!(after["installations"][1]["status"], "revoked");
    assert_eq!(after["installations"][1]["last_report_at"], now - 7);
}

#[tokio::test]
async fn replacement_activates_on_fresh_data_and_preserves_other_installations() {
    let (_temp, app, friend) = fixture().await;
    let api = router(app.clone());
    let owner = auth::random();
    let primary = format!("sroster_{}", auth::random());
    let secondary = format!("sroster_{}", auth::random());
    let (session, old, other) = (
        auth::digest(&owner),
        auth::digest(&primary),
        auth::digest(&secondary),
    );
    let now = chrono::Utc::now().timestamp();
    app.db(move|db|{
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)",[session])?;
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1",[old])?;
        db.execute("UPDATE sroster_character SET reported_at=?1",[now-30])?;
        db.execute("INSERT INTO sroster_installation(name,credential_digest,owner_id,created_at) VALUES('other',?1,1,CURRENT_TIMESTAMP)",[other])?;
        Ok(())
    }).await.unwrap();
    let change = |session: &str, method: &str, path: &str| {
        Request::builder()
            .method(method)
            .uri(path)
            .header("cookie", format!("sroster_session={session}"))
            .header("x-csrf-token", "fixture-csrf")
            .body(Body::empty())
            .unwrap()
    };
    let send = |token: &str, at: i64, name: &str| {
        Request::post("/v1/report")
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(Body::from(
                json!({"version":1,"at":at,"level":114,"server":"Legion","name":name}).to_string(),
            ))
            .unwrap()
    };
    let path = "/api/installations/1/rotation";
    assert_eq!(
        api.clone()
            .oneshot(change(&friend, "POST", path))
            .await
            .unwrap()
            .status(),
        404
    );
    let stage = || async {
        let reply = api
            .clone()
            .oneshot(change(&owner, "POST", path))
            .await
            .unwrap();
        assert_eq!(reply.status(), 201);
        let body: Value =
            serde_json::from_slice(&to_bytes(reply.into_body(), 1024).await.unwrap()).unwrap();
        body["token"].as_str().unwrap().to_owned()
    };
    let discarded = stage().await;
    assert_eq!(
        api.clone()
            .oneshot(change(&owner, "POST", path))
            .await
            .unwrap()
            .status(),
        409
    );
    assert_eq!(
        api.clone()
            .oneshot(change(&owner, "DELETE", path))
            .await
            .unwrap()
            .status(),
        204
    );
    assert_eq!(
        api.clone()
            .oneshot(send(&discarded, now, "Blade"))
            .await
            .unwrap()
            .status(),
        401
    );
    let expired = stage().await;
    app.db(|db| {
        db.execute("UPDATE installation_rotations SET expires=unixepoch()", [])?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(
        api.clone()
            .oneshot(send(&expired, now, "Blade"))
            .await
            .unwrap()
            .status(),
        401
    );
    let replacement = stage().await;
    assert_eq!(
        api.clone()
            .oneshot(send(&replacement, now - 31, "Blade"))
            .await
            .unwrap()
            .status(),
        409
    );
    assert_eq!(
        api.clone()
            .oneshot(send(&replacement, now - 30, "Blade"))
            .await
            .unwrap()
            .status(),
        204
    );
    assert_eq!(
        api.clone()
            .oneshot(send(&primary, now - 10, "Blade"))
            .await
            .unwrap()
            .status(),
        204
    );
    assert_eq!(
        api.clone()
            .oneshot(send(&replacement, now, "Blade"))
            .await
            .unwrap()
            .status(),
        204
    );
    assert_eq!(
        api.clone()
            .oneshot(send(&primary, now + 1, "Blade"))
            .await
            .unwrap()
            .status(),
        401
    );
    assert_eq!(
        api.clone()
            .oneshot(send(&secondary, now, "Other"))
            .await
            .unwrap()
            .status(),
        204
    );
    let later = stage().await;
    assert_eq!(
        api.clone()
            .oneshot(change(&owner, "POST", "/api/installations/1/revoke"))
            .await
            .unwrap()
            .status(),
        204
    );
    for key in [&later, &replacement] {
        assert_eq!(
            api.clone()
                .oneshot(send(key, now + 1, "Blade"))
                .await
                .unwrap()
                .status(),
            401
        );
    }
    app.db(|db| {
        assert_eq!(
            db.query_row(
                "SELECT installation_id FROM sroster_character WHERE name=?1",
                params!["Blade"],
                |r| r.get::<_, i64>(0)
            )?,
            1
        );
        Ok(())
    })
    .await
    .unwrap();
}
