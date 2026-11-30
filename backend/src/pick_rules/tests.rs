use super::*;
use crate::{router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::Request};
use tower::ServiceExt;

#[tokio::test]
async fn item_rules_follow_report_revision_and_current_character_access() {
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
    let send = async |path: &str, body: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(body.to_string())).unwrap()).await.unwrap().status();
    let read = async |suffix: &str| {
        let result = api.clone().oneshot(Request::get(format!("/api/characters/1/pick-rules{suffix}"))
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        let status = result.status();
        let body = to_bytes(result.into_body(), 32_000).await.unwrap();
        (status, serde_json::from_slice::<Value>(&body).unwrap())
    };
    let revision = "a".repeat(64);
    let second = "b".repeat(64);
    let report = |at, revision: Option<&str>| json!({"server":"Legion","name":"Blade","at":at,
        "version":1,"level":114,"pick_rules_revision":revision});
    let frame = |at, revision: &str, rows| json!({"server":"Legion","name":"Blade","at":at,"revision":revision,"rows":rows});
    let rows = json!([
        {"id":11,"name":"Gold","code":"ITEM_GOLD_A","level":0,"tid1":3,"tid2":5,"pick":true,"pet_pick":false},
        {"id":81,"name":"Étude blade","code":"ITEM_TEST_BLADE","level":30,"tid1":1,"tid2":6,"sell":false,"store":true},
        {"id":89,"name":"Test shield","level":5,"tid1":1,"tid2":4,"store":false}
    ]);
    assert_eq!(read("").await.1["status"], "unavailable");
    assert_eq!(send("/v1/report", report(at, Some(&revision))).await, 204);
    assert_eq!(read("").await.1["status"], "waiting");
    assert_eq!(send("/v1/pick-rules", frame(at - 1, &revision, rows.clone())).await, 409);
    assert_eq!(send("/v1/pick-rules", frame(at, &second, rows.clone())).await, 409);
    assert_eq!(send("/v1/pick-rules", frame(at, &revision, json!([rows[0], rows[0]]))).await, 400);
    assert_eq!(send("/v1/pick-rules", frame(at, &revision, json!([{"id":1,"sound":"native path"}]))).await, 422);
    assert_eq!(send("/v1/pick-rules", frame(at, &revision, rows.clone())).await, 204);
    assert_eq!(send("/v1/pick-rules", frame(at, &revision, rows)).await, 204);
    assert_eq!(send("/v1/pick-rules", frame(at, &revision, json!([]))).await, 409);

    let first = read("?limit=1").await.1;
    assert_eq!(first["rows"][0]["id"], 11);
    assert_eq!(first["rows"][0]["pet_pick"], false);
    assert!(first["rows"][0]["sell"].is_null());
    assert_eq!(first["next_offset"], 1);
    let rest = read("?offset=1").await.1;
    assert_eq!(rest["rows"][0]["id"], 81);
    assert!(rest["next_offset"].is_null());
    assert_eq!(read("?category=weapons&flag=store&q=%C3%89TUDE").await.1["total"], 1);
    assert_eq!(read("?category=weapons&flag=sell").await.1["total"], 0);
    assert_eq!(read("?sort=level&offset=1&limit=1").await.1["rows"][0]["id"], 89);
    assert_eq!(read("?q=ITEM_TEST").await.1["total"], 1);
    assert_eq!(read("?q=8").await.1["total"], 0);
    assert_eq!(read("?q=81").await.1["total"], 1);
    assert_eq!(read("?limit=101").await.0, 400);
    app.db(|db| {
        db.execute("UPDATE sroster_character SET received_at=datetime('now','-91 seconds') WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    let stale = read("").await.1;
    assert_eq!(stale["status"], "ready");
    assert_eq!(stale["fresh"], false);

    assert_eq!(send("/v1/report", report(at + 1, Some(&second))).await, 204);
    assert_eq!(read("").await.1["status"], "waiting");
    assert_eq!(send("/v1/pick-rules", frame(at + 1, &second, json!([]))).await, 204);
    let empty = read("").await.1;
    assert_eq!(empty["status"], "ready");
    assert_eq!(empty["total"], 0);
    app.db(|db| {
        db.execute("UPDATE sroster_installation SET revoked_at=CURRENT_TIMESTAMP", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read("").await.1["status"], "unavailable");
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read("").await.0, 404);
    assert_eq!(api.oneshot(Request::get("/api/characters/1/pick-rules").body(Body::empty()).unwrap())
        .await.unwrap().status(), 401);
}
