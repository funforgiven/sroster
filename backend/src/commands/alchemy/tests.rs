use axum::{body::{Body, to_bytes}, http::Request};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::net::TcpStream;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::{Message, client::IntoClientRequest}};
use tower::ServiceExt;
use uuid::Uuid;

use crate::{auth, router, tests::fixture};

#[tokio::test]
async fn plus_jobs_follow_current_gear_and_attempts_are_scoped_and_deduplicated() {
    let (_tmp, app, viewer) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let revision = "a".repeat(64);
    let start = "b".repeat(64);
    let report = json!({"bot_controls":true,"alchemy_plus_items":{"13":revision,"012":revision},
        "alchemy_start_revision":start,"inventory":[{"slot":13,"name":"Blade","model":14,"plus":3},
            {"slot":14,"name":"Carried potion fixture","model":98,"plus":0},
            {"slot":15,"name":"Blade","model":14,"plus":3}],
        "alchemy_queue":[{"slot":15,"name":"Blade","target":5,"ready":true}]});
    let latest = crate::telemetry::clean(114, report.as_object().unwrap());
    assert_eq!(latest["alchemy_plus_items"], json!({"13":revision}));
    let at: i64 = app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
        db.execute("UPDATE sroster_character SET latest=?1 WHERE id=1", [json!(latest).to_string()])?;
        Ok(db.query_row("SELECT reported_at FROM sroster_character WHERE id=1", [], |r| r.get(0))?)
    }).await.unwrap();
    let service = router(app.clone());
    let queue_request = async |action: &str, parameters: Value| {
        service.clone().oneshot(Request::post("/api/characters/1/commands")
            .header("cookie", format!("sroster_session={viewer}"))
            .header("x-csrf-token", "fixture-csrf").header("content-type", "application/json")
            .body(Body::from(json!({"action":action,"request_id":Uuid::new_v4(),"parameters":parameters}).to_string())).unwrap())
            .await.unwrap()
    };
    let queue = async |action: &str, parameters: Value| queue_request(action, parameters).await.status();
    let publisher = async |path: &str, payload: Value| {
        service.clone().oneshot(Request::post(path).header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json").body(Body::from(payload.to_string())).unwrap()).await.unwrap()
    };
    let read = async |path: &str| {
        service.clone().oneshot(Request::get(path).header("cookie", format!("sroster_session={viewer}"))
            .body(Body::empty()).unwrap()).await.unwrap()
    };
    let arguments = |target| json!({"slot":13,"expected_revision":revision,"target":target,
        "success_ms":2000,"failure_ms":5000,"attempts":100,"skip_failure":false,"stop_destroyed":true});
    assert_eq!(queue("add_alchemy_plus", arguments(5)).await, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(queue("add_alchemy_plus", arguments(3)).await, 409);
    let detail = read("/api/characters/1").await;
    let detail: Value = serde_json::from_slice(&to_bytes(detail.into_body(), 8192).await.unwrap()).unwrap();
    assert_eq!(detail["character"]["inventory"][1]["name"], "Carried potion fixture");
    assert!(detail["character"]["alchemy_plus_items"].get("14").is_none());
    let mut viewing_only = arguments(5);
    viewing_only["slot"] = json!(14);
    assert_eq!(queue("add_alchemy_plus", viewing_only).await, 409);
    let mut malformed = arguments(5);
    malformed["attempts"] = json!(0);
    assert_eq!(queue("add_alchemy_plus", malformed).await, 400);
    let queued = queue_request("add_alchemy_plus", arguments(5)).await;
    assert_eq!(queued.status(), 202);
    let queued: Value = serde_json::from_slice(&to_bytes(queued.into_body(), 8192).await.unwrap()).unwrap();
    let receipt_id = queued["id"].as_str().unwrap();
    let receipt_path = format!("/api/characters/1/commands?id={receipt_id}");
    assert_eq!(queue("start_alchemy", json!({"expected_revision":revision})).await, 409);
    assert_eq!(queue("start_alchemy", json!({"expected_revision":start})).await, 202);
    let receipt = read(&receipt_path).await;
    assert_eq!(receipt.status(), 200);
    let receipt: Value = serde_json::from_slice(&to_bytes(receipt.into_body(), 8192).await.unwrap()).unwrap();
    assert_eq!(receipt["commands"].as_array().unwrap().len(), 1);
    assert_eq!(receipt["commands"][0]["id"], receipt_id);
    assert_eq!(receipt["commands"][0]["action"], "add_alchemy_plus");
    assert_eq!(receipt["commands"][0]["parameters"]["expected_revision"], revision);
    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_set(json_remove(latest,'$.alchemy_start_revision'),
            '$.alchemy_plus_items',json(?1),'$.alchemy_queue',json(?2)) WHERE id=1", [
                json!({"13":"c".repeat(64)}).to_string(),
                json!([{"slot":15,"name":"Blade","target":5,"ready":false}]).to_string(),
            ])?;
        Ok(())
    }).await.unwrap();
    let claimed = publisher("/v1/commands/next", json!({"server":"Legion","name":"Blade"})).await;
    assert_eq!(claimed.status(), 200);
    let claimed: Value = serde_json::from_slice(&to_bytes(claimed.into_body(), 8192).await.unwrap()).unwrap();
    assert!(claimed["command"].is_null());
    assert_eq!(queue("add_alchemy_plus", arguments(5)).await, 409);
    assert_eq!(queue("start_alchemy", json!({"expected_revision":start})).await, 409);
    let detail: Value = serde_json::from_slice(&to_bytes(read("/api/characters/1").await.into_body(), 8192).await.unwrap()).unwrap();
    assert_eq!(detail["character"]["alchemy_queue"][0]["ready"], false);
    assert_eq!(detail["character"]["alchemy_plus_items"]["13"], "c".repeat(64));
    assert_eq!(detail["character"]["inventory"][0]["model"], 14);

    let attempt = |plus, success| json!({"id":Uuid::new_v4(),"at":at,"kind":"alchemy_attempt",
        "label":"Blade","amount":plus,"alchemy_attempt":{"slot":13,"success":success}});
    let named_model = |name: &str, model, plus: Value| {
        let mut event = attempt(0, true);
        event["label"] = json!(name);
        event["amount"] = plus;
        event["alchemy_attempt"]["model"] = json!(model);
        event
    };
    let invalid = json!({"server":"Legion","name":"Blade","at":at,"events":[named_model("Blade",0,json!(3))]});
    assert_eq!(publisher("/v1/events", invalid).await.status(), 400);
    let events = json!({"server":"Legion","name":"Blade","at":at,"events":[
        attempt(5,true),attempt(0,false),named_model("Old label",14,json!(6)),named_model("Blade",14,Value::Null),
        named_model("Blade",15,json!(3))
    ]});
    for _ in 0..2 {
        assert_eq!(publisher("/v1/events", events.clone()).await.status(), 204);
    }
    let history = read("/api/history?kind=alchemy&character=1").await;
    assert_eq!(history.status(), 200);
    let history: Value = serde_json::from_slice(&to_bytes(history.into_body(), 8192).await.unwrap()).unwrap();
    let history = history["events"].as_array().unwrap();
    assert_eq!(history.len(), 5);
    assert_eq!(history[0]["alchemy_attempt"], json!({"slot":13,"success":true,"model":15}));
    assert_eq!(history[3]["alchemy_attempt"], json!({"slot":13,"success":false}));
    let summary = async || {
        let response = read("/api/characters/1/alchemy").await;
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap()
    };
    let result = summary().await;
    assert_eq!(result["items"], json!([
        {"name":"Blade","slot":13,"attempts":1,"best":3,"latest_plus":3,"model":15,
            "latest_event_id":history[0]["id"],"current_plus":null},
        {"name":"Blade","slot":13,"attempts":2,"best":6,"latest_plus":null,"model":14,
            "latest_event_id":history[1]["id"],"current_plus":null},
        {"name":"Blade","slot":13,"attempts":2,"best":5,"latest_plus":0,"model":null,
            "latest_event_id":history[3]["id"],"current_plus":null}
    ]));
    let stone = json!({"kind":"attribute","model":1411,"name":"Native Stone of Luck"});
    let mut stone_event = named_model("Blade", 15, json!(8));
    stone_event["alchemy_attempt"]["stone"] = stone.clone();
    let batch = |event| json!({"server":"Legion","name":"Blade","at":at,"events":[event]});
    let mut invalid = stone_event.clone();
    invalid["alchemy_attempt"]["success"] = json!(false);
    assert_eq!(publisher("/v1/events", batch(invalid)).await.status(), 400);
    for _ in 0..2 {
        assert_eq!(publisher("/v1/events", batch(stone_event.clone())).await.status(), 204);
    }
    let response = read("/api/history?kind=alchemy&character=1&q=stone%20of%20luck").await;
    assert_eq!(response.status(), 200);
    let matches: Value = serde_json::from_slice(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap();
    assert_eq!(matches["events"].as_array().unwrap().len(), 1);
    assert_eq!(matches["events"][0]["alchemy_attempt"]["stone"], stone);
    assert_eq!(summary().await, result);
    app.db(|db| {
        db.execute("UPDATE sroster_character SET reported_at=reported_at+1 WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    let current = summary().await;
    assert_eq!(current["items"][1]["current_plus"], 3);
    assert!(current["items"][0]["current_plus"].is_null());
    assert!(current["items"][2]["current_plus"].is_null());
    app.db(|db| {
        db.execute("UPDATE sroster_character SET received_at=datetime('now','-91 seconds') WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert!(summary().await["items"][1]["current_plus"].is_null());
    app.db(|db| {
        db.execute_batch("INSERT INTO sroster_gameaccount(id,server,number,owner_id) VALUES (1,'Legion',99,1);
            UPDATE sroster_character SET account_id=1,received_at=CURRENT_TIMESTAMP WHERE id=1;")?;
        Ok(())
    }).await.unwrap();
    assert_eq!(summary().await["items"], json!([]));
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read("/api/characters/1/alchemy").await.status(), 404);
}

async fn next_view(socket: &mut WebSocketStream<MaybeTlsStream<TcpStream>>) -> Value {
    tokio::time::timeout(Duration::from_secs(3), async {
        while let Some(message) = socket.next().await {
            let message = message.unwrap();
            if let Message::Text(body) = message {
                let value: Value = serde_json::from_str(body.as_str()).unwrap();
                if value["type"] == "view" { return value; }
            }
        }
        panic!("dashboard socket closed before its view update");
    }).await.unwrap()
}

#[tokio::test]
async fn committed_attempts_update_open_alchemy_views_and_revocation_clears_them() {
    let (_tmp, app, viewer) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let at = chrono::Utc::now().timestamp() - 4;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let api = router(app.clone());
    let upload = async |path: &str, data: Value| {
        let response = api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(data.to_string())).unwrap()).await.unwrap();
        assert_eq!(response.status(), 204);
        if path == "/v1/report" {
            assert_eq!(response.headers()["x-sroster-live-alchemy-attempts"].to_str().unwrap(), "1");
        }
    };
    let login = "a".repeat(32);
    let item = |model, plus| json!({"slot":13,"model":model,"name":"Native Blade","quantity":1,"plus":plus});
    upload("/v1/report", json!({"version":1,"server":"Legion","name":"Blade","level":114,
        "at":at,"game_account_id":17,"game_session":login,"inventory":[item(14, 4)]})).await;
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut request = format!("ws://{addr}/api/live").into_client_request().unwrap();
    request.headers_mut().insert("origin", "http://localhost:8000".parse().unwrap());
    request.headers_mut().insert("cookie", format!("sroster_session={viewer}").parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    let initial: Value = serde_json::from_str(socket.next().await.unwrap().unwrap().to_text().unwrap()).unwrap();
    assert!(initial["view_topics"].as_array().unwrap().contains(&json!("alchemy_summary")));
    assert!(initial["view_topics"].as_array().unwrap().contains(&json!("alchemy_history")));
    let summary = json!({"topic":"alchemy_summary","character":1});
    let history = json!({"topic":"alchemy_history","character":1,"range":"7d"});
    let week = 7 * 86_400;
    socket.send(Message::Text(json!({"type":"subscribe","views":[summary,history]}).to_string().into())).await.unwrap();
    assert_eq!(next_view(&mut socket).await, json!({"type":"view","view":summary,"data":{"items":[]}}));
    assert_eq!(next_view(&mut socket).await, json!({"type":"view","view":history,"data":{
        "count":0,"latest_id":null,"expires_at":null
    }}));

    let publish = async |event: &Value| {
        let batch = json!({"at":at,"server":"Legion","name":"Blade","events":[event]});
        let response = api.clone().oneshot(Request::post("/v1/events")
            .header("authorization", format!("Bearer {credential}")).header("content-type", "application/json")
            .body(Body::from(batch.to_string())).unwrap()).await.unwrap();
        response.status().as_u16()
    };
    let elixir = json!({"id":Uuid::new_v4(),"at":at+1,"kind":"alchemy_attempt","alchemy_session":login,
        "label":"Native Blade","amount":5,
        "alchemy_attempt":{"slot":13,"success":true,"model":14}});
    let mut unbound = elixir.clone();
    unbound["id"] = json!(Uuid::new_v4());
    unbound["alchemy_session"] = json!("invalid");
    assert_eq!(publish(&unbound).await, 400);
    unbound["alchemy_session"] = json!("b".repeat(32));
    assert_eq!(publish(&unbound).await, 204);
    assert!(tokio::time::timeout(Duration::from_millis(150), socket.next()).await.is_err());
    assert_eq!(publish(&elixir).await, 204);
    let updated = next_view(&mut socket).await;
    assert_eq!(updated["view"], summary);
    let http = api.clone().oneshot(Request::get("/api/characters/1/alchemy")
        .header("cookie", format!("sroster_session={viewer}"))
        .body(Body::empty()).unwrap()).await.unwrap();
    let http: Value = serde_json::from_slice(&to_bytes(http.into_body(), 8192).await.unwrap()).unwrap();
    assert_eq!(updated["data"], http);
    assert_eq!(updated["data"]["items"][0]["attempts"], 1);
    assert!(http["items"][0]["current_plus"].is_null());
    assert_eq!(next_view(&mut socket).await, json!({"type":"view","view":history,"data":{
        "count":1,"latest_id":http["items"][0]["latest_event_id"],"expires_at":at + 1 + week + 1
    }}));

    assert_eq!(publish(&elixir).await, 204);
    let stone = json!({"id":Uuid::new_v4(),"at":at-1,"kind":"alchemy_attempt","alchemy_session":login,
        "label":"Native Blade","amount":5,
        "alchemy_attempt":{"slot":13,"success":true,"model":14,"stone":{"kind":"attribute","model":123,"name":"Native Stone"}}});
    assert_eq!(publish(&stone).await, 204);
    let changed = next_view(&mut socket).await;
    assert_eq!(changed["view"], history);
    assert_eq!(changed["data"]["count"], 2);
    assert_ne!(changed["data"]["latest_id"], http["items"][0]["latest_event_id"]);
    assert_eq!(changed["data"]["expires_at"], at - 1 + week + 1);

    let fast = |sequence, observed_at: Option<i64>, items: Value| json!({"server":"Legion","name":"Blade",
        "at":at,"game_session":login,"sequence":sequence,"observed_at":observed_at,
        "carried":{"size":16,"items":items},"equipment":{"size":13,"items":[]}});
    let path = "/v1/telemetry/inventory";
    upload(path, fast(1, None, json!([item(14, 5)]))).await;
    upload(path, fast(2, Some(at + 1), json!([item(14, 5)]))).await;
    upload(path, fast(3, Some(at + 300), json!([item(14, 5)]))).await;
    assert!(tokio::time::timeout(Duration::from_millis(150), socket.next()).await.is_err());
    upload(path, fast(4, Some(at + 2), json!([item(14, 5)]))).await;
    let live = next_view(&mut socket).await;
    assert_eq!(live["view"], summary);
    assert_eq!(live["data"]["items"][0]["current_plus"], 5);
    assert_eq!(live["data"]["items"][0]["latest_plus"], 5);
    upload(path, fast(3, Some(at + 2), json!([item(14, 3)]))).await;
    assert!(tokio::time::timeout(Duration::from_millis(150), socket.next()).await.is_err());
    upload(path, fast(5, Some(at + 2), json!([item(15, 4)]))).await;
    assert!(next_view(&mut socket).await["data"]["items"][0]["current_plus"].is_null());
    upload(path, fast(6, Some(at + 2), json!([item(14, 0)]))).await;
    assert_eq!(next_view(&mut socket).await["data"]["items"][0]["current_plus"], 0);
    app.db(|db| {
        db.execute("UPDATE live_inventory_frames SET at=unixepoch()-7", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(next_view(&mut socket).await["data"], http);

    app.db(|db| { db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?; Ok(()) }).await.unwrap();
    app.notify();
    assert_eq!(next_view(&mut socket).await, json!({"type":"view","view":summary,"data":null}));
    assert_eq!(next_view(&mut socket).await, json!({"type":"view","view":history,"data":null}));
    server.abort();
}
