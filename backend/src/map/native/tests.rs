use crate::{auth, router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

#[tokio::test]
async fn native_routes_require_current_scoped_access_and_return_only_parsed_routes() {
    let (_tmp, app, friend) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
        db.execute(
            "UPDATE sroster_character SET latest=?1 WHERE id=1",
            [json!({"region":25000,"route_walk":true,"route_teleports":true}).to_string()],
        )?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let authenticated = async |path: &str, data: Option<Value>| {
        let builder = if data.is_some() { Request::post(path) } else { Request::get(path) };
        let response = api.clone().oneshot(builder
            .header("cookie", format!("sroster_session={friend}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(data.map_or_else(Body::empty, |v|Body::from(v.to_string()))).unwrap()).await.unwrap();
        let status = response.status();
        let body = to_bytes(response.into_body(),131072).await.unwrap();
        (status,serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null))
    };
    let publisher = async |path: &str, data: Value| {
        let reply = api.clone().oneshot(Request::post(path)
            .header("authorization",format!("Bearer {credential}"))
            .header("content-type","application/json")
            .body(Body::from(data.to_string())).unwrap()).await.unwrap();
        let status=reply.status();
        let body=to_bytes(reply.into_body(),8192).await.unwrap();
        (status,serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null))
    };
    let request = Uuid::new_v4();
    let calculate = "/api/characters/1/routes/calculate";
    let mut data = json!({"request_id":request,"mode":"walking","destination":{"region":25001,"x":4,"y":5,"z":0}});
    assert_eq!(authenticated(calculate,Some(data.clone())).await.0,409);
    data["destination"]["region"] = json!(25000);
    for _ in 0..2 {
        assert_eq!(authenticated(calculate,Some(data.clone())).await.1["id"], request.to_string());
    }
    let mut other = data.clone();
    other["request_id"] = json!(Uuid::new_v4());
    assert_eq!(authenticated(calculate,Some(other)).await.0,429);
    let target = json!({"server":"Legion","name":"Blade"});
    let claimed = publisher("/v1/routes/next",target.clone()).await.1;
    assert_eq!(claimed["route"]["id"],request.to_string());
    assert!(publisher("/v1/routes/next",target.clone()).await.1["route"].is_null());
    let result = format!("/v1/routes/{request}/result");
    let status = format!("/api/characters/1/routes/calculations/{request}");
    let report = |script: &str| json!({"server":"Legion","name":"Blade","status":"ready","script":script});
    assert_eq!(publisher(&result,report("walk,0,0,0\nteleport,West,East\nwalk,3,4,0")).await.0,400);
    assert_eq!(publisher(&result,report("walk,0,0,0\nstart_bot\nwalk,3,4,0")).await.0,400);
    let path = "walk,0,0,0\nwalk,3,4,0";
    for _ in 0..2 {
        assert_eq!(publisher(&result,report(path)).await.0,204);
    }
    let ready = authenticated(&status,None).await.1;
    assert_eq!(ready["script"],path);
    assert_eq!(ready["status"],"ready");
    assert_eq!(ready["preview"]["distance"],5.);
    assert_eq!(ready["preview"]["estimated_gold"], 0);

    for prices in [json!([{"gold":5000,"source_name":"West","destination_name":"East"},{"gold":0}]),
                   json!([{"gold":5000},null]), Value::Null] {
        app.db(|db| {
            db.execute("UPDATE native_route_requests SET dispatched=unixepoch()-6", [])?;
            Ok(())
        }).await.unwrap();
        let request = Uuid::new_v4();
        data["request_id"] = json!(request);
        data["mode"] = json!("allow_teleports");
        assert_eq!(authenticated(calculate,Some(data.clone())).await.0,202);
        assert_eq!(publisher("/v1/routes/next",target.clone()).await.1["route"]["id"],request.to_string());
        let result = format!("/v1/routes/{request}/result");
        let status = format!("/api/characters/1/routes/calculations/{request}");
        let mut quoted = report("walk,0,0,0\nteleport,GATE_WC,GATE_CH\nwalk,3,4,0\nteleport,GATE_CH,GATE_X\nwalk,30,40,0");
        quoted["teleport_fares"] = json!([{"gold":1}]);
        assert_eq!(publisher(&result, quoted.clone()).await.0,400);
        quoted["teleport_fares"] = json!([null,{"gold":0,"destination_name":"bad\nlabel"}]);
        assert_eq!(publisher(&result, quoted.clone()).await.0,400);
        quoted["teleport_fares"] = prices.clone();
        for _ in 0..2 {
            assert_eq!(publisher(&result, quoted.clone()).await.0,204);
        }
        let result_preview = authenticated(&status,None).await.1["preview"].clone();
        assert_eq!(result_preview["estimated_gold"], if prices[1].is_null() { Value::Null } else { json!(5000) });
        assert_eq!(result_preview["teleport_steps"][0]["line"], 2);
        assert_eq!(result_preview["teleport_steps"][0]["source"], "GATE_WC");
        assert_eq!(result_preview["teleport_steps"][0]["fare"], prices[0]);
        assert_eq!(result_preview["teleport_steps"][1]["fare"], prices[1]);
        quoted["teleport_fares"] = json!([{"gold":9000},null]);
        assert_eq!(publisher(&result, quoted).await.0,404);
    }
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(authenticated(&status,None).await.0,404);
    assert_eq!(publisher(&result,report(path)).await.0,404);
    assert_eq!(authenticated(calculate,Some(data)).await.0,404);
}
