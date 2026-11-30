use super::*;
use crate::{router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::Request};
use tower::ServiceExt;

#[tokio::test]
async fn trade_items_filter_current_rows_and_recheck_the_whole_selection_at_claim() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 2;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let publish = async |path: &str, payload: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}")).header("content-type", "application/json")
        .body(Body::from(payload.to_string())).unwrap()).await.unwrap();
    let read = async |suffix: &str| {
        let response = api.clone().oneshot(Request::get(format!("/api/characters/1/trade-items{suffix}"))
            .header("cookie", format!("sroster_session={friend}")).body(Body::empty()).unwrap()).await.unwrap();
        let status = response.status();
        let body: Value = serde_json::from_slice(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap();
        (status, body)
    };
    let revision = "a".repeat(64);
    let report = |at, rev: &str| json!({"version":1,"server":"Legion","name":"Blade","at":at,"level":114,
        "bot_controls":true,"trade_items_edit":true,"trade_items_revision":rev});
    let items = json!([
        {"id":16,"code":"ITEM_A","name":"Fixture silk","enabled":false,"quantity":0},
        {"id":27,"code":"ITEM_B","name":"Fixture pottery","enabled":true,"quantity":21},
        {"id":32,"code":null,"name":"Unknown item","enabled":false,"quantity":0}
    ]);
    let frame = |items: Value| json!({"server":"Legion","name":"Blade","at":at,"revision":revision,"items":items});
    assert_eq!(read("").await.1["status"], "unavailable");
    assert_eq!(publish("/v1/report", report(at, &revision)).await.status(), 204);
    assert_eq!(read("").await.1["status"], "waiting");
    assert_eq!(publish("/v1/trade-items", frame(items.clone())).await.status(), 204);
    assert_eq!(publish("/v1/trade-items", frame(json!([]))).await.status(), 409);
    let filtered = read("?q=FIXTURE&sort=quantity&descending=true").await.1;
    assert_eq!(filtered["items"], json!([items[1],items[0]]));
    assert_eq!(filtered["editable"], false);
    assert_eq!(read("?q=16").await.1["items"][0]["id"], 16);

    let queue = async |ids: Value, changes: Value| api.clone().oneshot(Request::post("/api/characters/1/commands")
        .header("cookie", format!("sroster_session={friend}")).header("x-csrf-token", "fixture-csrf")
        .header("content-type", "application/json")
        .body(Body::from(json!({"action":"edit_trade_items","request_id":uuid::Uuid::new_v4(),
            "parameters":{"expected_revision":revision,"item_ids":ids,"changes":changes}}).to_string())).unwrap())
        .await.unwrap().status();
    assert_eq!(queue(json!([16]), json!({"enabled":true})).await, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read("").await.1["editable"], true);
    assert_eq!(queue(json!([16,32]), json!({"enabled":true})).await, 409);
    assert_eq!(queue(json!([16,16]), json!({"enabled":true})).await, 400);
    assert_eq!(queue(json!([16]), json!({"quantity":2147483648_i64})).await, 400);
    assert_eq!(queue(json!([16]), json!({"quantity":0})).await, 409);
    let claim = async || {
        let response = publish("/v1/commands/next", json!({"server":"Legion","name":"Blade"})).await;
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap()
    };
    assert_eq!(queue(json!([27,16]), json!({"enabled":true,"quantity":21})).await, 202);
    assert_eq!(claim().await["command"]["parameters"]["item_ids"], json!([16,27]));
    assert_eq!(queue(json!([16,27]), json!({"enabled":false})).await, 202);
    assert_eq!(publish("/v1/report", report(at + 1, &"b".repeat(64))).await.status(), 204);
    assert!(claim().await["command"].is_null());
    app.db(|db| { db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?; Ok(()) }).await.unwrap();
    assert_eq!(read("").await.0, 404);
}
