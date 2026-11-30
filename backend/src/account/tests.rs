use crate::{auth, router, tests::fixture};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::Request,
};
use serde_json::{Value, json};
use tower::ServiceExt;

async fn call(api: &Router, session: &str, path: &str, edit: Option<Value>) -> (u16, Value) {
    let request = Request::builder()
        .method(if edit.is_some() { "PUT" } else { "GET" })
        .uri(path)
        .header("cookie", format!("sroster_session={session}"))
        .header("x-csrf-token", "fixture-csrf")
        .header("content-type", "application/json")
        .body(Body::from(edit.unwrap_or(Value::Null).to_string()))
        .unwrap();
    let reply = api.clone().oneshot(request).await.unwrap();
    let status = reply.status().as_u16();
    (
        status,
        serde_json::from_slice(&to_bytes(reply.into_body(), 8192).await.unwrap()).unwrap(),
    )
}

#[tokio::test]
async fn nickname_survives_identity_refresh_and_only_changes_the_authors_shared_name() {
    let (_temp, app, friend) = fixture().await;
    let api = router(app.clone());
    let owner = auth::random();
    let hash = auth::digest(&owner);
    app.db(move |db| {
        db.execute(
            "INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)",
            [hash],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    let path = "/api/account/profile";
    let change = |name: &str, expected: &str| Some(json!({"nickname":name,"expected":expected}));
    assert_eq!(
        call(&api, &friend, path, None).await.1,
        json!({"nickname":"","display_name":"Friend"})
    );
    for invalid in ["x", "ab@cd", "a\nb", "1234567890123456789012345"] {
        assert_eq!(call(&api, &friend, path, change(invalid, "")).await.0, 400);
    }
    assert_eq!(
        call(&api, &friend, path, change("  Kılıç_02  ", ""))
            .await
            .1["nickname"],
        "Kılıç_02"
    );
    assert_eq!(
        call(&api, &friend, path, change("Kılıç_02", "")).await.0,
        200
    );
    assert_eq!(
        call(&api, &friend, path, change("Late update", "")).await.0,
        409
    );
    app.db(|db| {
        db.execute(
            "UPDATE sroster_player SET display_name='Updated identity' WHERE id=2",
            [],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(
        call(&api, &friend, "/api/session", None).await.1["user"]["name"],
        "Kılıç_02"
    );
    assert_eq!(
        call(&api, &owner, "/api/grants", None).await.1["grants"][0]["recipient"],
        "Kılıç_02"
    );
    assert_eq!(
        call(&api, &owner, path, None).await.1["display_name"],
        "Owner"
    );
    assert_eq!(
        call(&api, &friend, path, change("", "Kılıç_02")).await.1["display_name"],
        "Updated identity"
    );
    assert_eq!(
        call(&api, &owner, "/api/grants", None).await.1["grants"][0]["recipient"],
        "Updated identity"
    );
}

#[tokio::test]
async fn replacing_a_friend_code_keeps_grants_and_retires_the_old_invitation() {
    let (_temp, app, friend) = fixture().await;
    let api = router(app.clone());
    let owner = auth::random();
    let owner_hash = auth::digest(&owner);
    let original = uuid::Uuid::new_v4().simple().to_string();
    let seeded = original.clone();
    app.db(move |db| {
        db.execute(
            "INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)",
            [owner_hash],
        )?;
        db.execute(
            "UPDATE sroster_player SET friend_code=?1 WHERE id=2",
            [seeded],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    let send = |session: &str, path: &str, data: Value, csrf: &str| {
        let request = Request::post(path)
            .header("cookie", format!("sroster_session={session}"))
            .header("content-type", "application/json")
            .header("x-csrf-token", csrf)
            .body(Body::from(data.to_string()))
            .unwrap();
        api.clone().oneshot(request)
    };
    let path = "/api/account/friend-code";
    let body = json!({"expected":original});
    assert_eq!(
        send(&friend, path, body.clone(), "bad")
            .await
            .unwrap()
            .status(),
        403
    );
    assert_eq!(
        send(&owner, path, body.clone(), "fixture-csrf")
            .await
            .unwrap()
            .status(),
        409
    );
    assert_eq!(
        send(&friend, path, body.clone(), "fixture-csrf")
            .await
            .unwrap()
            .status(),
        204
    );
    assert_eq!(
        send(&friend, path, body, "fixture-csrf")
            .await
            .unwrap()
            .status(),
        409
    );
    let (_, state) = call(&api, &friend, "/api/session", None).await;
    let replacement = state["user"]["friend_code"].as_str().unwrap();
    assert!(replacement != original && uuid::Uuid::parse_str(replacement).is_ok());
    let (_, received) = call(&api, &friend, "/api/grants/received", None).await;
    assert_eq!(received["grants"][0]["access"], "read");
    let grant =
        |code: &str| json!({"friend_code":code,"scope":"character","targets":[1],"access":"play"});
    assert_eq!(
        send(&owner, "/api/grants", grant(&original), "fixture-csrf")
            .await
            .unwrap()
            .status(),
        404
    );
    assert_eq!(
        send(&owner, "/api/grants", grant(replacement), "fixture-csrf")
            .await
            .unwrap()
            .status(),
        204
    );
    assert_eq!(
        call(&api, &friend, "/api/grants/received", None).await.1["grants"][0]["access"],
        "play"
    );
}
