use crate::{auth, router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::Request};
use serde_json::{Value, json};
use tower::ServiceExt;

#[tokio::test]
async fn consignment_binds_empty_and_populated_snapshots_to_the_current_game_session() {
    let (_tmp, app, friend) = fixture().await;
    let bearer = format!("sroster_{}", auth::random());
    let digest = auth::digest(&bearer);
    let at = chrono::Utc::now().timestamp() - 20;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let post = async |offset, account, session: &str, enabled, frame: Value| {
        let response = api.clone().oneshot(Request::post("/v1/report")
            .header("authorization", format!("Bearer {bearer}"))
            .header("content-type", "application/json")
            .body(Body::from(json!({"version":1,"server":"Legion","name":"Blade","level":114,
                "at":at+offset,"game_account_id":account,"game_session":session,
                "consignment_observation":enabled,"consignment":frame}).to_string()))
            .unwrap()).await.unwrap();
        assert_eq!(response.status(), 204);
    };
    let get = async |path: &str, viewer: &str| {
        let response = api.clone().oneshot(Request::get(path).header("cookie", format!("sroster_session={viewer}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 60_000).await.unwrap();
        (status, serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null))
    };
    let endpoint = "/api/characters/1/consignment";
    let read = async || {
        let (status, body) = get(endpoint, &friend).await;
        assert_eq!(status, 200);
        body
    };
    let first = "a".repeat(32);
    let second = "b".repeat(32);
    let frame = |session: &str, items| json!({"game_session":session,"observed_at":at,"items":items});
    let row = |id, state, price| json!({"id":id,"state":state,"price":price,"model":731,
        "name":"Native item","quantity":3,"expires_at":null});
    assert_eq!(read().await["status"], "unavailable");
    post(0, 17, &first, true, Value::Null).await;
    assert_eq!(read().await["status"], "waiting");
    post(1, 17, &first, true, frame(&first, json!([]))).await;
    assert_eq!(read().await, json!({"status":"ready","observed_at":at,"fresh":true,"items":[]}));
    let items = json!([
        row(90, 3, Value::Null),
        row(80, 1, json!("18446744073709551615")),
        row(70, 2, json!("0")),
    ]);
    post(2, 17, &first, true, frame(&first, items.clone())).await;
    let populated = read().await;
    assert_eq!(populated["items"][0]["state"], "expired");
    assert_eq!(populated["items"][0]["price"], "0");
    assert_eq!(populated["items"][1]["state"], "sold");
    assert_eq!(populated["items"][1]["price"], "18446744073709551615");
    assert_eq!(populated["items"][2]["state"], "unknown");
    assert_eq!(populated["items"][2]["native_state"], 3);
    assert_eq!(populated["items"][2]["price"], Value::Null);
    assert!(populated.get("game_session").is_none());
    assert!(get("/api/characters/1", &friend).await.1["character"].get("consignment").is_none());
    assert_eq!(get(endpoint, "").await.0, 401);
    assert_eq!(get("/api/public/market", "").await.1["listings"], json!([]));
    app.db(|db| {
        db.execute("UPDATE sroster_character SET received_at=datetime('now','-91 seconds') WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read().await["fresh"], false);
    assert_eq!(read().await["items"], populated["items"]);

    post(3, 17, &second, true, frame(&first, items.clone())).await;
    assert_eq!(read().await["status"], "waiting");
    post(4, 17, &second, true, frame(&second, json!([row(1,0,json!("01"))]))).await;
    assert_eq!(read().await["status"], "waiting");
    post(5, 17, &second, true, frame(&second, items.clone())).await;
    assert_eq!(read().await["items"].as_array().unwrap().len(), 3);
    post(6, 18, &"c".repeat(32), false, Value::Null).await;
    assert_eq!(read().await["status"], "unavailable");
    post(7, 18, &"c".repeat(32), true, frame(&"c".repeat(32), items)).await;
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(get(endpoint, &friend).await.0, 404);
}
