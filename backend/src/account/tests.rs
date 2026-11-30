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
