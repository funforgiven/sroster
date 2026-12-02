use super::*;
use crate::{router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::Request};
use futures_util::{SinkExt, StreamExt};
use std::time::Duration;
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{Message, client::IntoClientRequest},
};
use tower::ServiceExt;

async fn inventory_view(socket: &mut WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>) -> Value {
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let message = socket.next().await.unwrap().unwrap();
            if let Message::Text(text) = message {
                let frame: Value = serde_json::from_str(text.as_str()).unwrap();
                if frame["type"] == "view" && frame["view"]["topic"] == "stall_inventory" {
                    return frame;
                }
            }
        }
    }).await.unwrap()
}

#[tokio::test]
async fn stall_inventory_joins_exact_native_bag_identity_and_preserves_access_boundaries() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let public = auth::random();
    let public_hash = auth::digest(&public);
    let at = chrono::Utc::now().timestamp() - 2;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        db.execute(r#"INSERT INTO sroster_publiclink(character_id,digest,label,sections,created_at)
            VALUES(1,?1,'Guest','["inventory"]',CURRENT_TIMESTAMP)"#, [public_hash])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let publish = async |path: &str, payload: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}")).header("content-type", "application/json")
        .body(Body::from(payload.to_string())).unwrap()).await.unwrap().status();
    let read = async |suffix: &str| {
        let response = api.clone().oneshot(Request::get(format!("/api/characters/1/stall-inventory{suffix}"))
            .header("cookie", format!("sroster_session={friend}")).body(Body::empty()).unwrap()).await.unwrap();
        let status = response.status();
        let body = serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 16384).await.unwrap()).unwrap();
        (status, body)
    };
    let queue_edit = async |revision: &str| api.clone().oneshot(Request::post("/api/characters/1/commands")
        .header("cookie", format!("sroster_session={friend}")).header("x-csrf-token", "fixture-csrf")
        .header("content-type", "application/json")
        .body(Body::from(json!({"action":"edit_stall_rules","request_id":uuid::Uuid::new_v4(),"parameters":{
            "expected_revision":revision,"item_ids":[16],"changes":{"stall_price":"9007199254740994"}
        }}).to_string())).unwrap()).await.unwrap().status();
    let unobserved = read("").await.1;
    assert!(unobserved["rows"].is_null());
    assert!(unobserved["total"].is_null());
    assert_eq!(unobserved["rules_editable"], false);
    let revision = "a".repeat(64);
    let session = "b".repeat(32);
    let bag = json!([
        {"slot":12,"name":"Fixture equipped","model":16,"code":"ITEM_A_16"},
        {"slot":13,"name":"Fixture tonic","model":16,"code":"ITEM_A_16","quantity":0},
        {"slot":14,"name":"Fixture tonic","model":16,"code":"ITEM_A_16","quantity":21},
        {"slot":15,"name":"Fixture tonic","model":16,"code":"ITEM_a_16","quantity":1},
        {"slot":16,"name":"Legacy item","model":16,"quantity":1},
        {"slot":17,"name":"Unqualified item","model":16,"code":"ITEM_A_16\n"},
        {"slot":18,"name":"Missing model","code":"ITEM_A_16"},
        {"slot":19,"name":"Ébène tonic","model":17,"code":"ITEM_OTHER_16","quantity":2}
    ]);
    let report = |at, revision: &str, inventory: Value| json!({"version":1,"server":"Legion","name":"Blade",
        "level":114,"at":at,"profile":"Hunt","inventory":inventory,"stall_rules_revision":revision,
        "game_session":session,"bot_controls":true,"stall_rules_edit":true,
        "stall_empty_item_maps":["items","unknown-private-value","items"]});
    assert_eq!(publish("/v1/report", report(at, &revision, bag.clone())).await, 204);
    let waiting = read("").await.1;
    assert_eq!(waiting["rules_status"], "waiting");
    assert_eq!(waiting["rules_revision"], revision.as_str());
    assert_eq!(waiting["rules_editable"], false);
    assert_eq!(waiting["rows"].as_array().unwrap().len(), 7);
    assert!(waiting["rows"][0]["filter_rule"].is_null());

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut handshake = format!("ws://{address}/api/live").into_client_request().unwrap();
    handshake.headers_mut().insert("origin", "http://localhost:8000".parse().unwrap());
    handshake.headers_mut().insert("cookie", format!("sroster_session={friend}").parse().unwrap());
    let (mut socket, _) = connect_async(handshake).await.unwrap();
    let view = json!({"topic":"stall_inventory","character":1,"filter":{"q":"tonic","sort":"quantity","descending":true}});
    let query = "?q=tonic&sort=quantity&descending=true";
    socket.send(Message::Text(json!({"type":"subscribe","views":[view]}).to_string().into())).await.unwrap();
    let initial = inventory_view(&mut socket).await;
    assert_eq!(initial["view"], view);
    assert_eq!(initial["data"], read(query).await.1);

    let rules = json!([
        {"id":16,"code":"ITEM_A_16","name":"Fixture tonic","stall":true,"stall_price":"9007199254740993",
         "consignment":false,"consignment_price":"0","quantity":1},
        {"id":17,"code":"ITEM_OTHER_16","name":"Different model","stall":false,"stall_price":"9007199254740992",
         "consignment":true,"consignment_price":"1"}
    ]);
    assert_eq!(publish("/v1/stall-rules", json!({"server":"Legion","name":"Blade","at":at,"revision":revision,
        "rows":rules})).await, 204);
    let ready = inventory_view(&mut socket).await;
    assert_eq!(ready["data"]["rules_status"], "ready");
    assert_eq!(ready["data"], read(query).await.1);
    let snapshot = read("").await.1;
    assert_eq!(snapshot["status"], "ready");
    assert_eq!(snapshot["rules_status"], "ready");
    assert_eq!(snapshot["rules_at"], at);
    assert_eq!(snapshot["rules_editable"], false);
    assert_eq!(snapshot["profile"], "Hunt");
    assert_eq!(snapshot["item_settings"], json!({"stall":"empty","consignment":"unavailable"}));
    assert_eq!(snapshot["rows"][0]["item"]["quantity"], 0);
    assert_eq!(snapshot["rows"][1]["item"]["quantity"], 21);
    assert_eq!(snapshot["rows"][0]["filter_rule"]["stall_price"], "9007199254740993");
    assert_eq!(snapshot["rows"][1]["filter_rule"]["consignment_price"], "0");
    for index in 2..6 {
        assert!(snapshot["rows"][index]["filter_rule"].is_null());
    }
    assert!(snapshot["rows"][5]["item"]["code"].is_null());
    let slots = |body: Value| body["rows"].as_array().unwrap().iter()
        .map(|row| row["item"]["slot"].as_u64().unwrap()).collect::<Vec<_>>();
    let found = read("?q=%C3%89B%C3%88NE").await.1;
    assert_eq!(found["total"], 7);
    assert_eq!(slots(found), [19]);
    assert_eq!(slots(read("?q=item_other_16").await.1), [19]);
    assert_eq!(slots(read("?q=17").await.1), [19]);
    assert_eq!(slots(read("?q=tonic&sort=name&descending=true").await.1), [19, 13, 14, 15]);
    assert_eq!(slots(read("?sort=slot&descending=true").await.1), [19, 18, 17, 16, 15, 14, 13]);
    assert_eq!(slots(read("?sort=quantity&descending=true").await.1), [14, 19, 15, 16, 13, 17, 18]);
    assert_eq!(slots(read("?sort=stall").await.1), [19, 13, 14, 15, 16, 17, 18]);
    assert_eq!(slots(read("?sort=consignment").await.1), [13, 14, 19, 15, 16, 17, 18]);
    assert_eq!(slots(read("?sort=stall_price").await.1), [19, 13, 14, 15, 16, 17, 18]);
    assert_eq!(slots(read("?sort=stall_price&descending=true").await.1), [13, 14, 19, 15, 16, 17, 18]);
    assert_eq!(slots(read("?sort=consignment_price").await.1), [13, 14, 19, 15, 16, 17, 18]);
    let unmatched = read("?q=nothing_matches").await.1;
    assert_eq!(unmatched["total"], 7);
    assert_eq!(unmatched["rows"], json!([]));
    assert_eq!(read("?q=a%0Ab").await.0, 400);
    let selected = api.clone().oneshot(Request::get("/api/characters/1/stall-rules?q=16")
        .header("cookie", format!("sroster_session={friend}")).body(Body::empty()).unwrap()).await.unwrap();
    let selected: Value = serde_json::from_slice(&to_bytes(selected.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(selected["total"], 1);
    assert_eq!(selected["rows"][0]["id"], 16);

    let live_bag = json!({"size":25,"items":[
        {"slot":14,"name":"Fixture tonic","model":16,"code":"ITEM_A_16","quantity":1},
        {"slot":24,"name":"Fixture tonic","model":16,"code":"ITEM_A_16","quantity":33}
    ]});
    assert_eq!(publish("/v1/telemetry/inventory", json!({"server":"Legion","name":"Blade","at":at,
        "game_session":session,"sequence":1,"carried":live_bag,"equipment":{"size":13,"items":[]}})).await, 204);
    let live = inventory_view(&mut socket).await;
    assert_eq!(live["data"]["live"], true);
    assert_eq!(live["data"]["report_at"], at);
    assert_eq!(live["data"]["rows"][0]["filter_rule"]["stall_price"], "9007199254740993");
    assert_eq!(slots(live["data"].clone()), [24, 14]);
    assert_eq!(live["data"], read(query).await.1);
    app.db(|db| {
        db.execute("UPDATE live_inventory_frames SET at=unixepoch()-7", [])?;
        Ok(())
    }).await.unwrap();
    let fallback = inventory_view(&mut socket).await;
    assert_eq!(fallback["data"], ready["data"]);
    assert_eq!(fallback["data"], read(query).await.1);

    assert_eq!(queue_edit(&revision).await, 404);
    app.db(|db| {
        db.execute(r#"UPDATE sroster_friendgrant SET permissions='["economy_settings"]' WHERE character_id=1"#, [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    let writable = inventory_view(&mut socket).await;
    assert_eq!(writable["data"]["rules_editable"], true);
    assert_eq!(writable["data"], read(query).await.1);
    assert_eq!(queue_edit(&revision).await, 202);
    app.db(|db| {
        db.execute(r#"UPDATE sroster_friendgrant SET permissions='["attack"]' WHERE character_id=1"#, [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    assert_eq!(inventory_view(&mut socket).await["data"], ready["data"]);
    assert_eq!(queue_edit(&revision).await, 404);

    let anonymous = api.clone().oneshot(Request::get("/api/public/profile")
        .header("authorization", format!("Bearer {public}")).body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(anonymous.status(), 200);
    let profile: Value = serde_json::from_slice(&to_bytes(anonymous.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(profile["sections"]["inventory"][0], json!({"slot":13,"name":"Fixture tonic","quantity":0}));
    assert!(profile["sections"].get("item_settings").is_none());

    assert_eq!(publish("/v1/report", report(at + 1, &"b".repeat(64), json!([]))).await, 204);
    let empty = read("?q=tonic&sort=quantity").await.1;
    assert_eq!(empty["status"], "ready");
    assert_eq!(empty["rules_status"], "waiting");
    assert_eq!(empty["rules_revision"], "b".repeat(64));
    assert_eq!(empty["rules_editable"], false);
    assert_eq!(empty["total"], 0);
    assert_eq!(empty["rows"], json!([]));
    assert_eq!(inventory_view(&mut socket).await["data"], read(query).await.1);
    app.db(|db| {
        db.execute("UPDATE sroster_installation SET revoked_at=CURRENT_TIMESTAMP WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read("").await.1["status"], "unavailable");
    app.notify();
    assert_eq!(inventory_view(&mut socket).await["data"]["status"], "unavailable");
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    assert_eq!(read("?q=tonic&sort=quantity").await.0, 404);
    assert!(inventory_view(&mut socket).await["data"].is_null());
    server.abort();
}

#[tokio::test]
async fn stall_inventory_search_follows_the_reporting_game_locale() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 2;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let items = json!([
        {"slot":13,"model":905,"code":"ITEM_FIXTURE_BLADE","name":"IŞIK Blade","quantity":1},
        {"slot":14,"model":906,"code":"ITEM_FIXTURE_SILK","name":"İpek Blade","quantity":2},
        {"slot":15,"model":907,"code":"ITEM_FIXTURE_PEARL","name":"I\u{0307}NCİ Blade","quantity":3}
    ]);
    let publish = async |at: i64, game_locale: Option<i64>| {
        let mut report = json!({"version":1,"server":"Legion","name":"Blade","level":114,"at":at,"inventory":items});
        if let Some(locale) = game_locale { report["game_locale"] = json!(locale); }
        let response = api.clone().oneshot(Request::post("/v1/report")
            .header("authorization", format!("Bearer {token}")).header("content-type", "application/json")
            .body(Body::from(report.to_string())).unwrap()).await.unwrap();
        assert_eq!(response.status(), 204);
    };
    let read = async |query: &str| {
        let query: String = url::form_urlencoded::Serializer::new(String::new()).append_pair("q", query).finish();
        let response = api.clone().oneshot(Request::get(format!("/api/characters/1/stall-inventory?{query}"))
            .header("cookie", format!("sroster_session={friend}")).body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 16384).await.unwrap()).unwrap()
    };
    publish(at, None).await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut handshake = format!("ws://{address}/api/live").into_client_request().unwrap();
    handshake.headers_mut().insert("origin", app.origin.parse().unwrap());
    handshake.headers_mut().insert("cookie", format!("sroster_session={friend}").parse().unwrap());
    let (mut socket, _) = connect_async(handshake).await.unwrap();
    let view = json!({"topic":"stall_inventory","character":1,"filter":{"q":"ışık","sort":"slot","descending":false}});
    socket.send(Message::Text(json!({"type":"subscribe","views":[view]}).to_string().into())).await.unwrap();
    let original = inventory_view(&mut socket).await;
    assert_eq!(original["data"], read("ışık").await);
    assert_eq!(original["data"]["search_locale"], Value::Null);
    assert_eq!(original["data"]["rows"], json!([]));

    publish(at + 1, Some(crate::native_labels::TRSRO_LOCALE)).await;
    let turkish = inventory_view(&mut socket).await;
    assert_eq!(turkish["data"], read("ışık").await);
    assert_eq!(turkish["data"]["search_locale"], "tr");
    assert_eq!(turkish["data"]["total"], 3);
    assert_eq!(turkish["data"]["rows"][0]["item"]["name"], "IŞIK Blade");
    assert_eq!(read("işik").await["rows"], json!([]));
    assert_eq!(read("ipek").await["rows"][0]["item"]["slot"], 14);
    assert_eq!(read("inci").await["rows"][0]["item"]["slot"], 15);
    assert_eq!(read("item_fixture_blade").await["rows"][0]["item"]["model"], 905);
    assert_eq!(read("906").await["rows"][0]["item"]["model"], 906);
    server.abort();
}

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
