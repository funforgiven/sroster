use axum::{body::{Body, to_bytes}, http::Request};
use tower::ServiceExt;

use super::*;
use crate::{router, tests::fixture};

#[tokio::test]
async fn town_buy_catalog_and_edits_follow_item_identity_and_current_access() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let digest = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 3;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let publisher = |path: &str, data: Value| Request::post(path)
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(data.to_string())).unwrap();
    let send = async |path: &str, data: Value| {
        api.clone().oneshot(publisher(path, data)).await.unwrap().status()
    };
    let read = async |query: &str| {
        let req = Request::get(format!("/api/characters/1/town-buy{query}"))
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap();
        let response = api.clone().oneshot(req).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 24_000).await.unwrap()).unwrap()
    };
    let queue = async |params: Value| {
        let req = Request::post("/api/characters/1/commands")
            .header("cookie", format!("sroster_session={friend}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(json!({"action":EDIT_ACTION,"request_id":uuid::Uuid::new_v4(),"parameters":params}).to_string()))
            .unwrap();
        api.clone().oneshot(req).await.unwrap().status()
    };
    let claim = async || {
        let req = publisher("/v1/commands/next", json!({"server":"Legion","name":"Blade"}));
        let res = api.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(res.into_body(), 16_000).await.unwrap())
            .unwrap()["command"].clone()
    };

    let revision = "a".repeat(64);
    let newer = "b".repeat(64);
    let report = |at, revision: &str, edit| json!({
        "version":1,"server":"Legion","name":"Blade","at":at,"level":114,
        "bot_controls":true,"town_buy_revision":revision,"town_buy_edit":edit
    });
    let frame = |at, revision: &str, items| json!({
        "server":"Legion","name":"Blade","at":at,"revision":revision,"items":items
    });
    let edit = |item_id, changes| json!({"expected_revision":revision,"item_id":item_id,"changes":changes});
    let items = json!([
        {"id":11,"name":"Recovery potion","code":"ITEM_MP_HIGH","level":80,"enabled":true,
         "quantity":20,"from_level":1,"buy_once":false},
        {"id":12,"name":"Recovery potion","code":"ITEM_HP_HIGH","level":81,"enabled":false,
         "quantity":0,"from_level":0,"buy_once":false},
        {"id":20,"name":null,"code":"ITEM_UNNAMED","buy_once":null}
    ]);
    assert_eq!(read("").await["status"], "unavailable");
    assert_eq!(send("/v1/report", report(at, &revision, true)).await, 204);
    assert_eq!(read("").await["status"], "waiting");
    assert_eq!(send("/v1/town-buy", frame(at - 1, &revision, items.clone())).await, 409);
    assert_eq!(send("/v1/town-buy", frame(at, &revision, json!([{"id":11,"quantity":100001}]))).await, 400);
    assert_eq!(send("/v1/town-buy", frame(at, &revision, json!([{"id":11},{"id":11}]))).await, 400);
    assert_eq!(send("/v1/town-buy", frame(at, &revision, json!([{"id":11,"private_field":"local"}]))).await, 422);
    assert_eq!(send("/v1/town-buy", frame(at, &revision, items.clone())).await, 204);
    assert_eq!(send("/v1/town-buy", frame(at, &revision, json!([]))).await, 409);
    assert_eq!(read("?q=recovery").await["total"], 2);
    assert_eq!(read("?q=12").await["items"][0]["code"], "ITEM_HP_HIGH");
    assert_eq!(read("?q=2").await["total"], 0);
    assert_eq!(read("?enabled=true").await["items"][0]["id"], 11);
    assert_eq!(read("?limit=1&offset=1").await["next_offset"], 2);
    assert_eq!(read("?q=unnamed").await["items"][0]["id"], 20);
    assert_eq!(read("").await["editable"], false);

    let changes = json!({"quantity":100000,"from_level":0,"buy_once":true,"enabled":false});
    let valid = edit(11, changes.clone());
    assert_eq!(queue(valid.clone()).await, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read("").await["editable"], true);
    for changes in [json!({}), json!({"quantity":-1}), json!({"from_level":100001}),
                    json!({"buy_once":1}), json!({"enabled":null}), json!({"code":"OTHER"})] {
        assert_eq!(queue(edit(11, changes)).await, 400);
    }
    assert_eq!(queue(edit(1000, json!({"enabled":true}))).await, 409);
    assert_eq!(queue(edit(20, json!({"buy_once":true}))).await, 409);
    assert_eq!(queue(edit(12, json!({"enabled":false}))).await, 409);
    assert_eq!(queue(valid.clone()).await, 202);

    assert_eq!(send("/v1/report", report(at + 1, &newer, true)).await, 204);
    assert!(claim().await.is_null());
    assert_eq!(read("").await["status"], "waiting");
    assert_eq!(queue(valid.clone()).await, 409);
    assert_eq!(send("/v1/report", report(at + 2, &revision, true)).await, 204);
    assert_eq!(queue(valid.clone()).await, 202);
    let command = claim().await;
    assert_eq!(command["action"], EDIT_ACTION);
    assert_eq!(command["parameters"], valid);

    app.db(|db| {
        db.execute("UPDATE sroster_installation SET revoked_at=CURRENT_TIMESTAMP", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read("").await["status"], "unavailable");
}
