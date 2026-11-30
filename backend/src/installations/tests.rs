use crate::{auth, router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use rusqlite::params;
use serde_json::{Value, json};
use tower::ServiceExt;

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
