use crate::{auth, router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::Request};
use serde_json::{Value, json};
use tower::ServiceExt;

#[tokio::test]
async fn radar_demand_requires_csrf_and_keeps_one_fresh_sample_for_the_claim() {
    let (_tmp, app, viewer) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let at = chrono::Utc::now().timestamp();
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1,latest=?2 WHERE id=1",
            rusqlite::params![at,json!({"region":25000,"radar_sampling":true}).to_string()])?;
        db.execute("INSERT INTO map_frames VALUES(1,?1,?2)", rusqlite::params![at,json!({"npcs":[]}).to_string()])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let call = async |path: &str, body: Option<Value>, publisher: bool, csrf: &str| {
        let mut request = if body.is_some() { Request::post(path) } else { Request::get(path) };
        request = if publisher { request.header("authorization", format!("Bearer {token}")) }
            else { request.header("cookie", format!("sroster_session={viewer}")).header("x-csrf-token", csrf) };
        let reply = api.clone().oneshot(request.header("content-type", "application/json")
            .body(body.map_or_else(Body::empty, |value| Body::from(value.to_string()))).unwrap()).await.unwrap();
        let status = reply.status();
        let bytes = to_bytes(reply.into_body(), 64000).await.unwrap();
        (status, serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null))
    };
    let request = "/api/characters/1/map/radar/request";
    let next = "/v1/map/radar/next";
    let target = json!({"server":"Legion","name":"Blade","at":at});
    assert!(call(next, Some(target.clone()), true, "").await.1["claim"].is_null());
    assert_eq!(call(request, Some(json!({})), false, "").await.0, 403);
    assert_eq!(call(request, Some(json!({})), false, "fixture-csrf").await.1["requested"], 1);
    let claim = call(next, Some(target.clone()), true, "").await.1["claim"].as_i64().unwrap();
    assert!(call(next, Some(target.clone()), true, "").await.1["claim"].is_null());
    let result = "/v1/map/radar/result";
    let mut frame = target.clone();
    frame["claim"] = json!(claim + 1);
    frame["layers"] = json!({"npcs":[{"name":"Fresh visitor","region":25000,"x":6,"y":7}]});
    assert_eq!(call(result, Some(frame.clone()), true, "").await.0, 409);
    frame["claim"] = json!(claim);
    assert_eq!(call(result, Some(frame.clone()), true, "").await.0, 204);
    frame["layers"] = json!({"npcs":[]});
    assert_eq!(call(result, Some(frame.clone()), true, "").await.0, 204);
    let nearby = "/api/characters/1/nearby";
    assert_eq!(call(nearby, None, false, "").await.1["layers"]["npcs"][0]["name"], "Fresh visitor");
    app.db(|db| {
        db.execute("UPDATE map_radar_frames SET at=unixepoch()-21", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(call(nearby, None, false, "").await.1["layers"]["npcs"], json!([]));
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1 AND grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(call(result, Some(frame), true, "").await.0, 409);
    assert_eq!(call(nearby, None, false, "").await.0, 404);
}
