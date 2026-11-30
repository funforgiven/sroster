use super::*;
use crate::{auth, router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::Request};
use tower::ServiceExt;

#[tokio::test]
async fn saved_flowers_scope_edits_to_reported_slots_revision_and_access() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 3;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, value: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(value.to_string())).unwrap()).await.unwrap();
    let read = async || {
        let response = api.clone().oneshot(Request::get("/api/characters/1/training")
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 16000).await.unwrap()).unwrap()
    };
    let queue = async |revision: &str, changes: Value| api.clone().oneshot(Request::post("/api/characters/1/commands")
        .header("cookie", format!("sroster_session={friend}"))
        .header("x-csrf-token", "fixture-csrf")
        .header("content-type", "application/json")
        .body(Body::from(json!({"action":EDIT_ACTION,"request_id":uuid::Uuid::new_v4(),
            "parameters":{"profile":"Hunt","expected_revision":revision,"changes":changes}
        }).to_string())).unwrap()).await.unwrap().status();
    let revision = "c".repeat(64);
    let newer = "d".repeat(64);
    let report = |at, rev: &str| json!({"version":1,"server":"Legion","name":"Blade","at":at,"level":114,
        "profile":"Hunt","bot_controls":true,"training_flowers_edit_revision":rev});
    let frame = |rev: &str, flowers: Value| json!({"server":"Legion","name":"Blade","at":at,
        "profile":"Hunt","flowers":flowers,"flower_revision":rev});
    let empty = json!({"enabled":false,"item":"","position":null});
    let flowers = json!({"enabled":false,"slots":[empty, null, empty, empty, empty]});
    let edit = json!({"enabled":true,"slots":[{"slot":1,"enabled":true,"item":"ITEM_ETC_SUMMON_FLOWER_01",
        "spot":{"kind":"set","region":65535,"x":-104.5,"y":0.0}}]});
    assert_eq!(send("/v1/report", report(at, &revision)).await.status(), 204);
    assert_eq!(send("/v1/training", frame(&newer, flowers.clone())).await.status(), 409);
    assert_eq!(send("/v1/training", frame(&revision, flowers.clone())).await.status(), 204);
    let saved = read().await;
    assert_eq!(saved["flowers"], flowers);
    assert_eq!(saved["flower_revision"], revision.as_str());
    assert_eq!(saved["flower_choices"][0], json!({"value":"","label":"No flower"}));
    assert_eq!(saved["flower_choices"][5]["label"], "Whirling Snow Flower");

    assert_eq!(queue(&revision, edit.clone()).await, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    for invalid in [
        json!({"slots":[{"slot":6,"enabled":true}]}),
        json!({"slots":[{"slot":1,"item":"path-or-unknown-code"}]}),
        json!({"slots":[{"slot":1,"enabled":true},{"slot":1,"item":""}]}),
        json!({"slots":[{"slot":1,"spot":{"kind":"set","region":0,"x":1,"y":1}}]}),
        json!({"slots":[{"slot":1,"spot":{"kind":"set","region":1,"x":1000001,"y":1}}]}),
    ] {
        assert_eq!(queue(&revision, invalid).await, 400);
    }
    assert_eq!(queue(&revision, json!({"slots":[{"slot":2,"enabled":true}]})).await, 409);
    assert_eq!(queue(&revision, json!({"slots":[{"slot":1,"spot":{"kind":"clear"}}]})).await, 409);
    assert_eq!(queue(&revision, edit.clone()).await, 202);
    let target = json!({"server":"Legion","name":"Blade"});
    let claim = send("/v1/commands/next", target.clone()).await;
    let claim: Value = serde_json::from_slice(&to_bytes(claim.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(claim["command"]["action"], EDIT_ACTION);
    assert_eq!(claim["command"]["parameters"]["changes"], edit);

    assert_eq!(queue(&revision, json!({"enabled":true})).await, 202);
    assert_eq!(send("/v1/report", report(at + 1, &newer)).await.status(), 204);
    let claim = send("/v1/commands/next", target).await;
    let claim: Value = serde_json::from_slice(&to_bytes(claim.into_body(), 4096).await.unwrap()).unwrap();
    assert!(claim["command"].is_null());
    assert!(read().await["flower_revision"].is_null());
}
