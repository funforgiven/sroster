use crate::{auth, router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::Request};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{Message, client::IntoClientRequest}};
use tower::ServiceExt;

async fn listing_frame(socket: &mut WebSocketStream<MaybeTlsStream<TcpStream>>) -> Value {
    tokio::time::timeout(Duration::from_secs(3), async {
        while let Some(message) = socket.next().await {
            if let Message::Text(text) = message.unwrap() {
                let wire: Value = serde_json::from_str(text.as_str()).unwrap();
                if wire["type"] == "view" {
                    assert_eq!(wire["view"], json!({"topic":"consignment","character":1}));
                    return wire["data"].clone();
                }
            }
        }
        panic!("Consignment subscription closed");
    }).await.unwrap()
}

#[tokio::test]
async fn native_updates_reach_open_view_and_cannot_restore_a_withdrawn_list() {
    let (_tmp, app, friend) = fixture().await;
    let bearer = format!("sroster_{}", auth::random());
    let digest = auth::digest(&bearer);
    let at = chrono::Utc::now().timestamp() - 10;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let post = async |path: &str, payload: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {bearer}"))
        .header("content-type", "application/json")
        .body(Body::from(payload.to_string())).unwrap()).await.unwrap().status();
    let old = "a".repeat(32);
    let new = "b".repeat(32);
    let for_report = |offset: i64, session: &str, revision, enabled: bool, observation: Value| json!({
        "version":1,"name":"Blade","server":"Legion","level":114,"at":at+offset,
        "game_account_id":17,"game_session":session,"consignment_observation":enabled,
        "consignment_revision":revision,"consignment":observation
    });
    let for_live = |offset: i64, session: &str, revision, observation: Value| json!({
        "name":"Blade","server":"Legion","at":at+offset,"game_session":session,
        "revision":revision,"observation":observation
    });
    let list = json!({"game_session":old,"observed_at":at+1,"items":[{
        "id":2,"model":731,"name":"Native listing","state":1,"quantity":1,"price":"18446744073709551615"}]});
    let live_path = "/v1/telemetry/consignment";
    assert_eq!(post("/v1/report", for_report(0, &old, 0, true, Value::Null)).await, 204);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut req = format!("ws://{address}/api/live").into_client_request().unwrap();
    req.headers_mut().insert("origin", app.origin.parse().unwrap());
    req.headers_mut().insert("cookie", format!("sroster_session={friend}").parse().unwrap());
    let (mut socket, _) = connect_async(req).await.unwrap();
    socket.send(Message::Text(json!({"type":"subscribe","views":[
        {"topic":"consignment","character":1}]}).to_string().into())).await.unwrap();
    let waiting = listing_frame(&mut socket).await;
    assert_eq!(waiting["status"], "waiting");

    assert_eq!(post(live_path, for_live(0, &new, 2, Value::Null)).await, 409);
    let mut detailed = for_live(0, &old, 2, list.clone());
    detailed["details"] = json!([
        {"id":2,"model":731,"code":"ITEM_NATIVE_GEAR","tid1":1,"tid2":6,"plus":7,
            "facts":{"degree":12},"roll_source":{"family":6,"variance":31,"blue_options":0}},
        {"id":3,"model":731,"code":"UNLISTED","tid1":1,"tid2":6,"plus":12}
    ]);
    assert_eq!(post(live_path, detailed).await, 204);
    let sold = listing_frame(&mut socket).await;
    assert_eq!(sold["items"][0]["state"], "sold");
    assert_eq!(sold["items"][0]["price"], "18446744073709551615");
    assert_eq!(sold["observed_at"], at+1);
    assert!(sold.get("game_session").is_none());
    assert_eq!(sold["items"][0]["details"]["plus"], 7);
    assert_eq!(sold["items"][0]["details"]["facts"]["degree"], 12);
    assert_eq!(sold["items"][0]["details"]["blue_options"], 0);
    assert!(sold["items"][0]["details"].get("roll_source").is_none());
    let card = async |listing| {
        let response = api.clone().oneshot(Request::get(format!("/api/characters/1/cards/consignment/{listing}"))
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 8192).await.unwrap();
        (status, serde_json::from_slice::<Value>(&bytes).unwrap())
    };
    let (status, saved_card) = card(2).await;
    assert_eq!(status, 200);
    assert_eq!(saved_card["item"]["plus"], 7);
    assert_eq!(saved_card["item"]["total_gold"], "18446744073709551615");
    assert_eq!(saved_card["can_share"], false);
    assert!(saved_card.get("game_session").is_none());
    assert_eq!(card(3).await.0, 404);

    let read = async || {
        let response = api.clone().oneshot(Request::get("/api/characters/1/consignment")
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap()
    };
    assert_eq!(sold, read().await);
    assert_eq!(post("/v1/report", for_report(1, &old, 0, true, Value::Null)).await, 204);
    assert_eq!(sold, read().await); // Full report started before the fast own-list read.
    assert_eq!(post(live_path, for_live(0, &old, 3, Value::Null)).await, 409);
    assert_eq!(post(live_path, for_live(1, &old, 3, Value::Null)).await, 204);
    assert_eq!(listing_frame(&mut socket).await, waiting);
    assert_eq!(card(2).await.0, 404);
    assert_eq!(post(live_path, for_live(1, &old, 2, list.clone())).await, 204);
    assert_eq!(post(live_path, for_live(1, &old, 3, list.clone())).await, 204);
    assert_eq!(post("/v1/report", for_report(2, &old, 2, true, list)).await, 204);
    assert_eq!(read().await, waiting);

    let empty = json!({"game_session":new,"observed_at":at+3,"items":[]});
    assert_eq!(post("/v1/report", for_report(3, &new, 1, true, Value::Null)).await, 204);
    assert_eq!(post(live_path, for_live(3, &old, 5, Value::Null)).await, 409);
    assert_eq!(post(live_path, for_live(3, &new, 2, empty)).await, 204);
    assert_eq!(listing_frame(&mut socket).await,
        json!({"status":"ready","observed_at":at+3,"fresh":true,"items":[],"cards":true}));
    assert_eq!(post("/v1/report", for_report(4, &new, 0, false, Value::Null)).await, 204);
    assert_eq!(listing_frame(&mut socket).await["status"], "unavailable");
    assert_eq!(post(live_path, for_live(4, &new, 3, Value::Null)).await, 409);

    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    assert!(listing_frame(&mut socket).await.is_null());
    server.abort();
}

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
    assert_eq!(read().await, json!({"status":"ready","observed_at":at,"fresh":true,"items":[],"cards":true}));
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
    let last = read().await;
    assert_eq!(last["items"].as_array().unwrap().len(), 3);
    let native = async |path: &str, body: Value| {
        api.clone().oneshot(Request::post(path).header("authorization", format!("Bearer {bearer}"))
            .header("content-type", "application/json").body(Body::from(body.to_string())).unwrap())
            .await.unwrap().status()
    };
    assert_eq!(native("/v1/events", json!({"server":"Legion","name":"Blade","at":at+5,"events":[
        {"id":uuid::Uuid::new_v4(),"kind":"game_disconnect","at":at+6,"disconnect_session":second}
    ]})).await, 204);
    assert_eq!(read().await["fresh"], false);
    assert_eq!(native("/v1/telemetry/consignment", json!({"server":"Legion","name":"Blade","at":at+5,
        "game_session":second,"revision":1,"observation":frame(&second, json!([]))})).await, 409);
    post(6, 17, &second, true, frame(&second, json!([]))).await;
    let stale = read().await;
    assert_eq!(stale["fresh"], false);
    assert_eq!(stale["items"], last["items"]);
    post(7, 18, &"c".repeat(32), false, Value::Null).await;
    assert_eq!(read().await["status"], "unavailable");
    post(8, 18, &"c".repeat(32), true, frame(&"c".repeat(32), items)).await;
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(get(endpoint, &friend).await.0, 404);
}
