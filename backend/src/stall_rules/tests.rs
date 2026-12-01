use super::*;
use crate::{router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::Request};
use tower::ServiceExt;

#[tokio::test]
async fn stall_filter_pages_exact_prices_and_is_scoped_to_current_access_and_report() {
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
        .body(Body::from(payload.to_string())).unwrap()).await.unwrap().status();
    let read = async |suffix: &str| {
        let response = api.clone().oneshot(Request::get(format!("/api/characters/1/stall-rules{suffix}"))
            .header("cookie", format!("sroster_session={friend}")).body(Body::empty()).unwrap()).await.unwrap();
        let status = response.status();
        let body: Value = serde_json::from_slice(&to_bytes(response.into_body(), 32768).await.unwrap()).unwrap();
        (status, body)
    };
    let revision = "a".repeat(64);
    let report = |at, revision: &str| json!({"version":1,"server":"Legion","name":"Blade","at":at,"level":114,
        "bot_controls":true,"stall_rules_edit":true,"stall_rules_revision":revision});
    let frame = |at, revision: &str, rows: Value| json!({"server":"Legion","name":"Blade","at":at,
        "revision":revision,"rows":rows});
    let mut rows: Vec<_> = (1..=51).map(|id| json!({"id":id,"type_ids":[3,1,1],"name":"Fixture tonic",
        "code":format!("ITEM_FIXTURE_{id}"),"stall":false,"stall_price":"0","consignment":false,
        "consignment_price":"0","quantity":1})).collect();
    rows[0]["stall_price"] = json!("9007199254740992");
    rows[1]["stall_price"] = json!("9007199254740993");
    rows[50]["name"] = Value::Null;
    rows[50]["type_ids"] = Value::Null;
    rows[50]["quantity"] = Value::Null;
    assert_eq!(read("").await.1["status"], "unavailable");
    assert_eq!(publish("/v1/report", report(at, &revision)).await, 204);
    assert_eq!(read("").await.1["status"], "waiting");
    let mut malformed = rows[0].clone();
    malformed["stall_price"] = json!("9223372036854775808");
    assert_eq!(publish("/v1/stall-rules", frame(at, &revision, json!([malformed]))).await, 400);
    assert_eq!(publish("/v1/stall-rules", frame(at, &revision, json!(rows))).await, 204);
    assert_eq!(publish("/v1/stall-rules", frame(at, &revision, json!([]))).await, 409);
    let page = read("").await.1;
    assert_eq!(page["next_offset"], 50);
    assert_eq!(page["total"], 51);
    assert_eq!(page["categories"], json!(["potion","other"]));
    let page = read("?offset=50").await.1;
    assert_eq!(page["previous_offset"], 0);
    assert_eq!(page["rows"][0]["code"], "ITEM_FIXTURE_51");
    assert!(page["rows"][0]["name"].is_null());
    assert_eq!(read("?q=51&category=other").await.1["total"], 1);
    let page = read("?category=potion&q=FIXTURE&sort=stall_price&descending=true").await.1;
    assert_eq!(page["total"], 50);
    assert_eq!(page["rows"][0]["stall_price"], "9007199254740993");
    assert_eq!(page["rows"][1]["stall_price"], "9007199254740992");
    assert_eq!(page["editable"], false);
    let queue = async |ids: Value, changes: Value| api.clone().oneshot(Request::post("/api/characters/1/commands")
        .header("cookie", format!("sroster_session={friend}")).header("x-csrf-token", "fixture-csrf")
        .header("content-type", "application/json")
        .body(Body::from(json!({"action":"edit_stall_rules","request_id":uuid::Uuid::new_v4(),
            "parameters":{"expected_revision":revision,"item_ids":ids,"changes":changes}}).to_string())).unwrap())
        .await.unwrap().status();
    assert_eq!(read("?selection=true").await.0, 409);
    assert_eq!(queue(json!([1]), json!({"stall":true})).await, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read("").await.1["editable"], true);
    assert_eq!(read("?selection=true&category=potion").await.1["rows"].as_array().unwrap().len(), 50);
    let range = read("?selection=true&descending=true&range_start=49&range_end=51").await.1;
    let ids: Vec<_> = range["rows"].as_array().unwrap().iter().map(|row| row["id"].as_u64().unwrap()).collect();
    assert_eq!(ids, [51, 50, 49]);
    assert_eq!(read("?selection=true&range_start=50").await.0, 400);
    assert_eq!(read("?selection=true&range_start=50&range_end=52").await.0, 409);
    assert_eq!(queue(json!([1,1]), json!({"consignment":true})).await, 400);
    assert_eq!(queue(json!([1]), json!({"stall_price":"01"})).await, 400);
    assert_eq!(queue(json!([1]), json!({"stall_price":9007199254740993_i64})).await, 400);
    assert_eq!(queue(json!([1]), json!({"quantity":2147483648_u64})).await, 400);
    assert_eq!(queue(json!([1,51]), json!({"quantity":2})).await, 409);
    assert_eq!(queue(json!([1,2]), json!({"stall":false})).await, 409);
    let changes = json!({"stall":true,"stall_price":"9223372036854775807","consignment":true,"consignment_price":"0","quantity":0});
    assert_eq!(queue(json!([2,1]), changes.clone()).await, 202);
    let claim = async || {
        let response = api.clone().oneshot(Request::post("/v1/commands/next")
            .header("authorization", format!("Bearer {token}")).header("content-type", "application/json")
            .body(Body::from(json!({"server":"Legion","name":"Blade"}).to_string())).unwrap()).await.unwrap();
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap()
    };
    let dispatched = claim().await;
    assert_eq!(dispatched["command"]["parameters"]["item_ids"], json!([1,2]));
    assert_eq!(dispatched["command"]["parameters"]["changes"], changes);
    assert_eq!(queue(json!([1,2]), changes).await, 202);

    let newer = "b".repeat(64);
    assert_eq!(publish("/v1/report", report(at + 1, &newer)).await, 204);
    assert!(claim().await["command"].is_null());
    assert_eq!(read("").await.1["status"], "waiting");
    assert_eq!(publish("/v1/stall-rules", frame(at + 1, &newer, json!([]))).await, 204);
    let empty = read("").await.1;
    assert_eq!(empty["status"], "ready");
    assert_eq!(empty["total"], 0);
    app.db(|db| { db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?; Ok(()) }).await.unwrap();
    assert_eq!(read("").await.0, 404);
}

#[test]
fn maximum_stall_rule_selection_fits_the_publisher_command_envelope() {
    let ids: Vec<_> = (u32::MAX - MAX_ROWS as u32 + 1..=u32::MAX).rev().collect();
    let edit = Edit::parse(json!({"item_ids":ids,"expected_revision":"a".repeat(64),"changes":{
        "stall":true,"stall_price":"9223372036854775807","consignment":true,"consignment_price":"0","quantity":2147483647,
    }})).unwrap();
    assert_eq!(edit.item_ids.last(), Some(&u32::MAX));
    assert!(serde_json::to_vec(&edit).unwrap().len() < 512 * 1024 - 2048);
}
