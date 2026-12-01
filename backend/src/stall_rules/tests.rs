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
        "stall_rules_revision":revision});
    let frame = |at, revision: &str, rows: Value| json!({"server":"Legion","name":"Blade","at":at,
        "revision":revision,"rows":rows});
    let mut rows: Vec<_> = (1..=51).map(|id| json!({"id":id,"type_ids":[3,1,1],"name":"Fixture tonic",
        "code":format!("ITEM_FIXTURE_{id}"),"stall":false,"stall_price":"0","consignment":false,
        "consignment_price":"0","quantity":1})).collect();
    rows[0]["stall_price"] = json!("9007199254740992");
    rows[1]["stall_price"] = json!("9007199254740993");
    rows[50]["name"] = Value::Null;
    rows[50]["type_ids"] = Value::Null;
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

    let newer = "b".repeat(64);
    assert_eq!(publish("/v1/report", report(at + 1, &newer)).await, 204);
    assert_eq!(read("").await.1["status"], "waiting");
    assert_eq!(publish("/v1/stall-rules", frame(at + 1, &newer, json!([]))).await, 204);
    let empty = read("").await.1;
    assert_eq!(empty["status"], "ready");
    assert_eq!(empty["total"], 0);
    app.db(|db| { db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?; Ok(()) }).await.unwrap();
    assert_eq!(read("").await.0, 404);
}
