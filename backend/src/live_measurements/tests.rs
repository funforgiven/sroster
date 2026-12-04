use super::*;
use crate::{router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::Request};
use futures_util::StreamExt;
use serde_json::{Value, json};
use tokio_tungstenite::{connect_async, tungstenite::client::IntoClientRequest};
use tower::ServiceExt;

#[tokio::test]
async fn same_region_teleport_withdraws_stored_nearby_and_group_observations() {
    use futures_util::SinkExt;
    use tokio_tungstenite::tungstenite::Message;
    use uuid::Uuid;

    let (_temp, app, viewer) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let group = Uuid::new_v4();
    let at = chrono::Utc::now().timestamp() - 3;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        db.execute("INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES(2,'Scout','Legion',1,1,CURRENT_TIMESTAMP,?1,'{}','[]')", [at - 1])?;
        db.execute("INSERT INTO sroster_friendgrant(access,character_id,grantee_id) VALUES('read',2,2)", [])?;
        db.execute("INSERT INTO roster_organization VALUES(2,1,?1)", [json!({"revision":1,"order":[],"groups":[
            {"id":group,"name":"Party","members":[1,2],"collapsed":false}
        ]}).to_string()])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let call = async |path: &str, body: Option<Value>, publisher: bool| {
        let request = if body.is_some() { Request::post(path) } else { Request::get(path) };
        let request = if publisher { request.header("authorization", format!("Bearer {credential}")) }
            else { request.header("cookie", format!("sroster_session={viewer}")).header("x-csrf-token", "fixture-csrf") };
        let response = api.clone().oneshot(request.header("content-type", "application/json")
            .body(body.map_or_else(Body::empty, |value| Body::from(value.to_string()))).unwrap()).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 32_768).await.unwrap();
        (status, serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null))
    };
    let login = "a".repeat(32);
    let target = |name: &str, anchor: i64| json!({"server":"Legion","name":name,"at":anchor});
    let full = |name: &str, anchor: i64, epoch: u32| json!({"version":1,"server":"Legion","name":name,"at":anchor,
        "game_session":login,"game_account_id":17,"level":114,"location_epoch":epoch,"radar_sampling":true,
        "region":25000,"x":6525,"y":1095,"z":0});
    let movement = |sequence: u64, epoch: u32, x: f64| json!({"server":"Legion","name":"Blade","at":at,
        "game_session":login,"sequence":sequence,"teleport":epoch,
        "position":{"region":25000,"x":x,"y":1095,"z":0},"values":{}});
    let layers = |name: &str| json!({"npcs":[{"name":name,"region":25000,"x":6525,"y":1095}]});
    let map = |name: &str, anchor: i64, npc: &str| {
        let mut frame = target(name, anchor);
        frame["layers"] = layers(npc);
        frame
    };
    let nearby = "/api/characters/1/nearby";
    let radar = format!("/api/characters/1/map/radar/{group}");
    let request = "/api/characters/1/map/radar/request";
    let next = "/v1/map/radar/next";
    let result = "/v1/map/radar/result";

    for (name, npc) in [("Blade", "Before teleport"), ("Scout", "Other reporter")] {
        assert_eq!(call("/v1/report", Some(full(name, at, 0)), true).await.0, 204);
        assert_eq!(call("/v1/map", Some(map(name, at, npc)), true).await.0, 204);
    }
    assert_eq!(call(nearby, None, false).await.1["layers"]["npcs"][0]["name"], "Before teleport");
    assert_eq!(call("/v1/telemetry/live", Some(movement(1, 0, 6526.0)), true).await.0, 204);
    assert_eq!(call(request, Some(json!({"group":group})), false).await.1["requested"], 2);
    let mut old = map("Blade", at, "Old radar");
    old["claim"] = call(next, Some(target("Blade", at)), true).await.1["claim"].clone();
    old["location_epoch"] = json!(0);
    assert_eq!(call(result, Some(old), true).await.0, 204);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut connect = format!("ws://{address}/api/live").into_client_request().unwrap();
    connect.headers_mut().insert("origin", app.origin.parse().unwrap());
    connect.headers_mut().insert("cookie", format!("sroster_session={viewer}").parse().unwrap());
    let (mut socket, _) = connect_async(connect).await.unwrap();
    socket.send(Message::Text(json!({"type":"subscribe","views":[
        {"topic":"nearby","character":1},{"topic":"radar","character":1,"group":group}
    ]}).to_string().into())).await.unwrap();

    for (phase, expected_count) in [("initial", 2), ("after teleport", 1)] {
        if phase == "after teleport" {
            assert_eq!(call("/v1/telemetry/live", Some(movement(2, 1, 6530.0)), true).await.0, 204);
        }
        let focused = call(nearby, None, false).await.1;
        let combined = call(&radar, None, false).await.1;
        assert_eq!(combined["reporters"].as_array().unwrap().len(), expected_count, "{phase}");
        if phase == "initial" {
            assert_eq!(focused["layers"]["npcs"][0]["name"], "Old radar");
            assert_eq!(focused["position_motion"], position_motion(&login, 0));
        } else {
            assert_eq!(focused, json!({"at":null,"layers":null}));
            assert_eq!(combined["reporters"][0]["name"], "Scout");
        }
        tokio::time::timeout(Duration::from_secs(3), async {
            let (mut saw_nearby, mut saw_radar) = (false, false);
            while !saw_nearby || !saw_radar {
                let message = socket.next().await.unwrap().unwrap();
                let Ok(text) = message.to_text() else { continue };
                let message: Value = serde_json::from_str(text).unwrap();
                match message["view"]["topic"].as_str() {
                    Some("nearby") => saw_nearby |= message["data"] == focused,
                    Some("radar") => saw_radar |= message["data"] == combined,
                    _ => (),
                }
            }
        }).await.unwrap();
    }
    app.live_measurements.latest.lock().unwrap().get_mut(&1).unwrap().received = Instant::now() - MAX_AGE;
    assert_eq!(call(nearby, None, false).await.1, json!({"at":null,"layers":null}));
    assert_eq!(call(&radar, None, false).await.1["reporters"].as_array().unwrap().len(), 1);

    // Move the previous claim back to exercise the next request without waiting.
    app.db(|db| {
        db.execute("UPDATE map_radar_demands SET claimed_at=unixepoch()-11 WHERE character=1", [])?;
        db.execute("UPDATE map_radar_frames SET claim=unixepoch()-11 WHERE character=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(call(request, Some(json!({})), false).await.1["requested"], 1);
    let mut fresh = map("Blade", at, "New radar");
    fresh["claim"] = call(next, Some(target("Blade", at)), true).await.1["claim"].clone();
    fresh["location_epoch"] = json!(1);
    assert_eq!(call(result, Some(fresh), true).await.0, 204);
    let focused = call(nearby, None, false).await.1;
    assert_eq!(focused["layers"]["npcs"][0]["name"], "New radar");
    assert_eq!(focused["position_motion"], position_motion(&login, 1));
    assert!(focused.get("location_epoch").is_none());
    let combined = call(&radar, None, false).await.1;
    assert_eq!(combined["reporters"][0]["position_motion"], focused["position_motion"]);
    assert_eq!(call("/v1/report", Some(full("Blade", at + 1, 1)), true).await.0, 204);
    assert_eq!(call("/v1/map", Some(map("Blade", at + 1, "New regular")), true).await.0, 204);
    assert_eq!(call(nearby, None, false).await.1["layers"]["npcs"][0]["name"], "New regular");
    server.abort();
}

#[tokio::test]
async fn continuous_snapshots_keep_map_and_inventory_stable_across_the_next_report() {
    let (_temp, app, viewer) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 33;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, body: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}")).header("content-type", "application/json")
        .body(Body::from(body.to_string())).unwrap()).await.unwrap().status();
    let read = async |path: &str| {
        let response = api.clone().oneshot(Request::get(path)
            .header("cookie", format!("sroster_session={viewer}")).body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 32_768).await.unwrap()).unwrap()
    };
    let session = "a".repeat(32);
    let report = |offset: i64, session: &str, epoch: u32, x: f64| json!({
        "version":1,"server":"Legion","name":"Blade","at":at+offset,"level":114,
        "game_account_id":17,"game_session":session,"region":25000,"x":x,"y":1080.0,"z":0.0,
        "continuous_snapshot":true,"location_epoch":epoch
    });
    let movement = |offset: i64, sequence: u64, teleport: u64, x: f64| json!({
        "server":"Legion","name":"Blade","at":at+offset,"game_session":session,
        "sequence":sequence,"teleport":teleport,"observed_at":at+offset,
        "position":{"region":25000,"x":x,"y":1080.0,"z":0.0},"values":{"hp":13}
    });
    assert_eq!(send("/v1/report", report(0, &session, 0, 6500.0)).await, 204);
    let carried = json!({"server":"Legion","name":"Blade","at":at,"game_session":session,
        "sequence":1,"observed_at":at,
        "carried":{"size":16,"items":[{"slot":13,"name":"Native potion","model":21,"quantity":1,"plus":0}]},
        "equipment":{"size":13,"items":[]}});
    assert_eq!(send("/v1/telemetry/live", movement(0, 1, 0, 6501.0)).await, 204);
    assert_eq!(send("/v1/telemetry/inventory", carried).await, 204);
    assert_eq!(send("/v1/containers", json!({"server":"Legion","name":"Blade","at":at,
        "storage_observation":{"at":at,"game_session":session,"guild":null},
        "containers":{"storage":{"size":4,"items":[],"bank_gold":123}}})).await, 204);
    assert_eq!(read("/api/characters/1").await["character"]["bank_gold"], 123);
    let telemetry = "/api/telemetry?focus=1";
    let inventory = "/api/characters/1/containers?carried_and_worn=true";
    let original_motion = read(telemetry).await[0]["position"]["motion"].clone();
    let original_character = read("/api/characters/1").await;
    assert_eq!(original_character["character"]["position_motion"], original_motion);
    assert!(original_character["character"].get("location_epoch").is_none());
    let original_bag = read(inventory).await["containers"]["carried"]["contents"].clone();
    assert_eq!(original_bag["items"][0]["name"], "Native potion");
    assert_eq!(send("/v1/report", report(30, &session, 0, 6501.0)).await, 204);
    let bridged = read(telemetry).await;
    assert_eq!(bridged[0]["position"]["motion"], original_motion);
    assert_eq!(bridged[0]["reported_at"], at + 30);
    assert_eq!(bridged[0]["position_snapshot_at"], at);
    assert_eq!(bridged[0]["values"], json!({}));
    assert_eq!(read(inventory).await["containers"]["carried"]["contents"], original_bag);
    assert_eq!(send("/v1/telemetry/live", movement(30, 2, 0, 6502.0)).await, 204);
    assert_eq!(send("/v1/report", report(31, &session, 1, 6510.0)).await, 204);
    let teleported = read("/api/characters/1").await;
    assert_eq!(teleported["character"]["previous_snapshot_at"], at + 30);
    assert_ne!(teleported["character"]["position_motion"], original_motion);
    assert_eq!(read(telemetry).await, json!([]));

    assert_eq!(send("/v1/telemetry/live", movement(31, 3, 1, 6511.0)).await, 204);
    assert_eq!(read(telemetry).await[0]["position"]["motion"], teleported["character"]["position_motion"]);
    assert_eq!(send("/v1/telemetry/live", movement(31, 4, 2, 6520.0)).await, 204);
    let live_first = read(telemetry).await;
    assert_ne!(live_first[0]["position"]["motion"], teleported["character"]["position_motion"]);
    assert_eq!(send("/v1/report", report(32, &session, 2, 6520.0)).await, 204);
    let already_teleported = read(telemetry).await;
    assert_eq!(already_teleported[0]["position"], live_first[0]["position"]);
    assert_eq!(already_teleported[0]["position_snapshot_at"], at + 31);

    assert_eq!(send("/v1/report", report(33, &"b".repeat(32), 2, 6520.0)).await, 204);
    assert_eq!(read(telemetry).await, json!([]));
    assert_ne!(read(inventory).await["containers"]["carried"]["contents"], original_bag);

    let mut replacement = movement(33, 5, 2, 6520.0);
    replacement["game_session"] = json!("b".repeat(32));
    assert_eq!(send("/v1/telemetry/live", replacement).await, 204);
    assert_eq!(read(telemetry).await[0]["values"]["hp"], 13);
    assert_eq!(send("/v1/report", report(79, &"b".repeat(32), 2, 6520.0)).await, 204);
    assert!(read("/api/characters/1").await["character"].get("previous_snapshot_at").is_none());
    assert_eq!(read(telemetry).await, json!([]));
}

#[tokio::test]
async fn botting_time_follows_ordered_phbot_state_and_the_current_game_login() {
    let (_temp, app, viewer) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let base = chrono::Utc::now().timestamp() - 8;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [base - 31])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, body: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}")).header("content-type", "application/json")
        .body(Body::from(body.to_string())).unwrap()).await.unwrap().status();
    let read = async |path: &str| {
        let response = api.clone().oneshot(Request::get(path)
            .header("cookie", format!("sroster_session={viewer}")).body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 16_384).await.unwrap()).unwrap()
    };
    let first = "a".repeat(32);
    let second = "b".repeat(32);
    let report = |offset: i64, session: &str| json!({"version":1,"server":"Legion","name":"Blade",
        "at":base+offset,"level":114,"game_account_id":17,"game_session":session,"botting":true});
    let live = |offset: i64, seq: u64, values: Value| json!({"server":"Legion","name":"Blade",
        "at":base,"game_session":first,"sequence":seq,"teleport":0,"observed_at":base+offset,"values":values});
    let upload = "/v1/telemetry/live";
    let telemetry = "/api/telemetry?focus=1";
    let detail = "/api/characters/1";

    assert_eq!(send("/v1/report", report(-30, &first)).await, 204);
    assert_eq!(send("/v1/report", report(0, &first)).await, 204);
    assert_eq!(read(detail).await["character"]["botting_seconds"], 30);
    assert_eq!(send(upload, live(1, 1, json!({"botting":true,"botting_seconds":100000}))).await, 204);
    assert_eq!(read(telemetry).await[0]["values"]["botting_seconds"], 31);
    assert_eq!(send(upload, live(2, 2, json!({"botting":false}))).await, 204);
    let stopped = read(telemetry).await;
    assert_eq!(stopped[0]["values"]["botting"], false);
    assert_eq!(stopped[0]["values"].get("botting_seconds"), Some(&Value::Null));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let socket_router = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, socket_router).await.unwrap() });
    let mut request = format!("ws://{address}/api/telemetry/live?focus=1").into_client_request().unwrap();
    request.headers_mut().insert("cookie", format!("sroster_session={viewer}").parse().unwrap());
    request.headers_mut().insert("origin", app.origin.parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    let message = tokio::time::timeout(Duration::from_secs(2), socket.next()).await.unwrap().unwrap().unwrap();
    assert_eq!(serde_json::from_str::<Value>(message.to_text().unwrap()).unwrap(), stopped);
    drop(socket);
    server.abort();

    assert_eq!(send(upload, live(1, 3, json!({"botting":true}))).await, 204);
    assert_eq!(read(telemetry).await[0]["values"]["botting"], false);
    assert_eq!(send(upload, live(3, 4, json!({"botting":true}))).await, 204);
    assert_eq!(read(telemetry).await[0]["values"]["botting_seconds"], 0);
    assert_eq!(send(upload, live(4, 5, json!({"hp":100}))).await, 204);
    assert_eq!(read(telemetry).await[0]["values"]["botting_seconds"], 0);
    assert_eq!(send(upload, live(5, 6, json!({"botting":true}))).await, 204);
    assert_eq!(read(telemetry).await[0]["values"]["botting_seconds"], 2);
    app.live_measurements.latest.lock().unwrap().get_mut(&1).unwrap().received = Instant::now() - MAX_AGE;
    assert_eq!(read(telemetry).await, json!([]));
    assert_eq!(send("/v1/report", report(6, &first)).await, 204);
    assert_eq!(read(detail).await["character"]["botting_seconds"], 3);
    assert_eq!(send("/v1/report", report(7, &second)).await, 204);
    assert_eq!(read(detail).await["character"]["botting_seconds"], 0);
    assert_eq!(send(upload, live(5, 7, json!({"botting":true}))).await, 409);

    let second_stop = json!({"server":"Legion","name":"Blade","at":base+7,"events":[{
        "kind":"game_disconnect","id":uuid::Uuid::new_v4(),"at":base+8,"disconnect_session":second,
    }]});
    assert_eq!(send("/v1/events", second_stop).await, 204);
    assert!(read(detail).await["character"].get("botting_seconds").is_none());

    let third = "c".repeat(32);
    assert_eq!(send("/v1/report", report(9, &third)).await, 204);
    let new_run = json!({"server":"Legion","name":"Blade","at":base+9,"game_session":third,
        "sequence":1,"teleport":0,"observed_at":base+10,"values":{"botting":true}});
    assert_eq!(send(upload, new_run).await, 204);
    assert_eq!(read(telemetry).await[0]["values"]["botting_seconds"], 1);
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read(telemetry).await, json!([]));
}

#[tokio::test]
async fn job_suit_moves_use_the_live_native_choice_through_dispatch() {
    let (_temp, app, viewer) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let at = chrono::Utc::now().timestamp() - 3;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, payload: Value| {
        let request = Request::post(path).header("content-type", "application/json");
        let request = if path.starts_with("/v1/") {
            request.header("authorization", format!("Bearer {credential}"))
        } else {
            request.header("cookie", format!("sroster_session={viewer}")).header("x-csrf-token", "fixture-csrf")
        };
        let response = api.clone().oneshot(request.body(Body::from(payload.to_string())).unwrap()).await.unwrap();
        let status = response.status().as_u16();
        let body = to_bytes(response.into_body(), 8192).await.unwrap();
        let data = serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null);
        (status, data)
    };
    let read = async || {
        let response = api.clone().oneshot(Request::get("/api/telemetry?focus=1")
            .header("cookie", format!("sroster_session={viewer}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap()
    };
    let session = "a".repeat(32);
    let report_revision = "b".repeat(64);
    let equip = "c".repeat(64);
    let unequip = "d".repeat(64);
    let report = |time, live| json!({"version":1,"server":"Legion","name":"Blade","at":time,"game_locale":22,
        "game_session":session,"game_account_id":17,"level":114,"dead":false,"bot_controls":true,
        "job_suit_live":live,"job_suit_worn":false,"job_suit_on_revision":report_revision});
    let sample = |time, sequence, values: Value| json!({"server":"Legion","name":"Blade","at":time,
        "game_session":session,"sequence":sequence,"teleport":0,"observed_at":chrono::Utc::now().timestamp(),"values":values});
    let request = |action: &str, revision: &str| json!({"action":action,"request_id":uuid::Uuid::new_v4(),
        "parameters":{"expected_revision":revision}});
    let on_state = json!({"job_suit_worn":false,"job_suit_name":"Carried suit","job_suit_on_revision":equip,
        "job_suit_off_revision":unequip});
    let off_state = json!({"job_suit_worn":true,"job_suit_name":"Worn suit","job_suit_off_revision":unequip});
    let claim = json!({"server":"Legion","name":"Blade","game_session":session,"authorize_dispatch":true});
    let target = json!({"server":"Legion","name":"Blade","game_session":session});
    let queue = "/api/characters/1/commands";
    let upload = "/v1/telemetry/live";
    let next = "/v1/commands/next";

    assert_eq!(send("/v1/report", report(at, true)).await.0, 204);
    assert_eq!(send(queue, request("job_suit_on", &report_revision)).await.0, 409);
    assert_eq!(send(upload, sample(at, 1, on_state.clone())).await.0, 204);
    let observed = read().await;
    assert_eq!(observed[0]["values"]["job_suit_on_revision"], equip);
    assert!(observed[0]["values"].get("job_suit_off_revision").is_none());
    assert_eq!(send(queue, request("job_suit_on", &equip)).await.0, 202);
    assert_eq!(send(upload, sample(at, 2, off_state.clone())).await.0, 204);
    assert!(send(next, claim.clone()).await.1["command"].is_null());
    assert_eq!(read().await[0]["values"]["job_suit_name"], "Worn suit");

    assert_eq!(send(queue, request("job_suit_off", &unequip)).await.0, 202);
    let command = send(next, claim.clone()).await.1["command"]["id"].as_str().unwrap().to_owned();
    assert_eq!(send(upload, sample(at, 3, json!({"hp":100}))).await.0, 204);
    assert_eq!(send(&format!("/v1/commands/{command}/authorize"), target).await.0, 403);
    assert_eq!(send(upload, sample(at, 2, off_state)).await.0, 204);
    assert!(read().await[0]["values"].get("job_suit_worn").is_none());
    assert_eq!(send(upload, sample(at, 4, on_state.clone())).await.0, 204);
    app.live_measurements.latest.lock().unwrap().get_mut(&1).unwrap().received = Instant::now() - MAX_AGE;
    assert_eq!(send(queue, request("job_suit_on", &equip)).await.0, 409);

    assert_eq!(send("/v1/report", report(at + 1, false)).await.0, 204);
    assert_eq!(send(upload, sample(at + 1, 5, on_state)).await.0, 204);
    assert!(read().await[0]["values"].get("job_suit_worn").is_none());
    assert_eq!(send(queue, request("job_suit_on", &report_revision)).await.0, 202);
}

#[tokio::test]
async fn trace_choices_follow_current_native_visibility_at_queue_claim_and_dispatch() {
    let (_temp, app, viewer) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let at = chrono::Utc::now().timestamp() - 3;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, payload: Value| {
        let request = Request::post(path).header("content-type", "application/json");
        let request = if path.starts_with("/v1/") {
            request.header("authorization", format!("Bearer {credential}"))
        } else {
            request.header("cookie", format!("sroster_session={viewer}")).header("x-csrf-token", "fixture-csrf")
        };
        let response = api.clone().oneshot(request.body(Body::from(payload.to_string())).unwrap()).await.unwrap();
        let status = response.status().as_u16();
        let body = to_bytes(response.into_body(), 8192).await.unwrap();
        let data = if status == 200 || status == 202 { serde_json::from_slice(&body).unwrap() } else { Value::Null };
        (status, data)
    };
    let read = async || {
        let response = api.clone().oneshot(Request::get("/api/telemetry?focus=1")
            .header("cookie", format!("sroster_session={viewer}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap()
    };
    let session = "a".repeat(32);
    let report = |time, live| json!({"version":1,"server":"Legion","name":"Blade","at":time,
        "game_session":session,"game_account_id":17,"level":114,"dead":false,"bot_controls":true,
        "trace_targets_live":live,"trace_targets":["Bard"],"trace_targets_source":"party","stop_trace_controls":true
    });
    let sample = |time, sequence, targets: Value, dead| json!({"server":"Legion","name":"Blade","at":time,
        "game_session":session,"sequence":sequence,"teleport":0,"observed_at":chrono::Utc::now().timestamp(),
        "values":{"trace_targets":targets,"trace_targets_source":"spawns","dead":dead}
    });
    let start = |player: &str| json!({"action":"start_trace","parameters":{"player":player},"request_id":uuid::Uuid::new_v4()});
    let stop = || json!({"action":"stop_trace","request_id":uuid::Uuid::new_v4()});
    let target = json!({"server":"Legion","name":"Blade","game_session":session});
    let claim = json!({"server":"Legion","name":"Blade","game_session":session,"authorize_dispatch":true});
    let queue = "/api/characters/1/commands";
    let upload = "/v1/telemetry/live";
    let next = "/v1/commands/next";

    assert_eq!(send("/v1/report", report(at, true)).await.0, 204);
    let mut same_second = sample(at, 1, json!(["Scout"]), false);
    same_second["observed_at"] = json!(at);
    assert_eq!(send(upload, same_second).await.0, 204);
    assert_eq!(read().await[0]["values"]["trace_targets"], json!(["Scout"]));
    assert_eq!(send(queue, start("Scout")).await.0, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(send(queue, start("scout")).await.0, 409);
    assert_eq!(send(queue, start("Bard")).await.0, 409);
    assert_eq!(send("/api/commands/batch", json!({"action":"start_trace","targets":[{
        "character":1,"request_id":uuid::Uuid::new_v4(),"parameters":{"player":"Scout"}
    }]})).await.0, 202);
    assert_eq!(send(upload, sample(at, 2, json!([]), false)).await.0, 204);
    assert_eq!(read().await[0]["values"]["trace_targets"], json!([]));
    assert!(send(next, claim.clone()).await.1["command"].is_null());

    assert_eq!(send(upload, sample(at, 3, json!(["Scout"]), false)).await.0, 204);
    let (status, receipt) = send(queue, start("Scout")).await;
    assert_eq!(status, 202);
    assert_eq!(send(next, claim.clone()).await.1["command"]["id"], receipt["id"]);
    assert_eq!(send(upload, sample(at, 4, Value::Null, false)).await.0, 204);
    let unavailable = read().await;
    assert_eq!(unavailable[0]["values"].get("trace_targets"), Some(&Value::Null));
    assert!(unavailable[0]["values"].get("trace_targets_source").is_none());
    let authorize = format!("/v1/commands/{}/authorize", receipt["id"].as_str().unwrap());
    assert_eq!(send(&authorize, target.clone()).await.0, 403);
    assert_eq!(send(upload, sample(at, 3, json!(["Scout"]), false)).await.0, 204);
    assert_eq!(read().await, unavailable);
    assert_eq!(send(upload, sample(at, 5, json!(["Scout", "scout"]), false)).await.0, 204);
    assert!(read().await[0]["values"].get("trace_targets").is_none());
    assert_eq!(send(upload, sample(at, 6, json!(["Scout"]), true)).await.0, 204);
    assert_eq!(send(queue, start("Scout")).await.0, 409);
    assert_eq!(send(queue, stop()).await.0, 202);
    let receipt = send(next, claim.clone()).await.1["command"]["id"].as_str().unwrap().to_owned();
    assert_eq!(send(&format!("/v1/commands/{receipt}/authorize"), target).await.0, 204);

    assert_eq!(send(upload, sample(at, 7, json!(["Scout"]), false)).await.0, 204);
    app.live_measurements.latest.lock().unwrap().get_mut(&1).unwrap().received = Instant::now() - MAX_AGE;
    assert_eq!(send(queue, start("Scout")).await.0, 409);
    assert_eq!(send(queue, start("Bard")).await.0, 409);
    assert_eq!(send("/v1/report", report(at + 1, false)).await.0, 204);
    assert_eq!(send(upload, sample(at + 1, 8, json!(["Scout"]), false)).await.0, 204);
    assert!(read().await[0]["values"].get("trace_targets").is_none());
    assert_eq!(send(queue, start("Bard")).await.0, 202);

    assert_eq!(send("/v1/report", report(at + 2, true)).await.0, 204);
    assert_eq!(send(upload, sample(at + 1, 9, json!(["Retired choice"]), false)).await.0, 409);
    assert_eq!(send(upload, sample(at + 2, 10, json!(["Scout"]), false)).await.0, 204);
    assert_eq!(read().await[0]["values"]["trace_targets_source"], "spawns");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(axum::serve(listener, api.clone()).into_future());
    let mut request = format!("ws://127.0.0.1:{port}/api/telemetry/live?focus=1").into_client_request().unwrap();
    request.headers_mut().insert("origin", app.origin.parse().unwrap());
    request.headers_mut().insert("cookie", format!("sroster_session={viewer}").parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    let mut frame = async || {
        let message = tokio::time::timeout(Duration::from_secs(3), socket.next()).await.unwrap().unwrap().unwrap();
        serde_json::from_str::<Value>(message.to_text().unwrap()).unwrap()
    };
    assert_eq!(frame().await, read().await);
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    assert_eq!(frame().await, json!([]));
    assert_eq!(read().await, json!([]));
    assert_eq!(send(queue, start("Scout")).await.0, 404);
    server.abort();
}

#[tokio::test]
async fn reverse_return_requires_current_live_scrolls_and_party_choices_at_each_stage() {
    let (_temp, app, viewer) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let at = chrono::Utc::now().timestamp() - 2;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, payload: Value| {
        let request = Request::post(path).header("content-type", "application/json");
        let request = if path.starts_with("/v1/") {
            request.header("authorization", format!("Bearer {credential}"))
        } else {
            request.header("cookie", format!("sroster_session={viewer}")).header("x-csrf-token", "fixture-csrf")
        };
        let response = api.clone().oneshot(request.body(Body::from(payload.to_string())).unwrap()).await.unwrap();
        let status = response.status().as_u16();
        let body = to_bytes(response.into_body(), 8192).await.unwrap();
        (status, serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null))
    };
    let read = async || {
        let response = api.clone().oneshot(Request::get("/api/telemetry?focus=1")
            .header("cookie", format!("sroster_session={viewer}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap()
    };
    let session = "a".repeat(32);
    let report = |time, session: &str, live| json!({"version":1,"server":"Legion","name":"Blade","at":time,
        "game_session":session,"game_account_id":17,"level":114,"bot_controls":true,"dead":false,
        "reverse_controls_live":live,"reverse_scrolls":3,"reverse_busy":false,
        "reverse_party_targets":["Bard"],"reverse_places":["Hotan"]});
    let sample = |time, session: &str, sequence, values: Value| json!({"server":"Legion","name":"Blade","at":time,
        "game_session":session,"sequence":sequence,"teleport":0,"observed_at":chrono::Utc::now().timestamp(),"values":values});
    let reading = |count, busy, names: Value| json!({"hp":100,"reverse_scrolls":count,"reverse_busy":busy,
        "reverse_party_targets":names,"reverse_places":["Unreported place"]});
    let travel = |mode: &str, target: &str, count| json!({"action":"reverse_return","request_id":uuid::Uuid::new_v4(),
        "parameters":{"mode":mode,"target":target,"expected_scrolls":count}});
    let target = json!({"server":"Legion","name":"Blade","game_session":session});
    let claim = json!({"server":"Legion","name":"Blade","game_session":session,"authorize_dispatch":true});
    let queue = "/api/characters/1/commands";
    let upload = "/v1/telemetry/live";
    let next = "/v1/commands/next";

    assert_eq!(send("/v1/report", report(at, &session, true)).await.0, 204);
    assert_eq!(send(queue, travel("party_member", "Bard", 3)).await.0, 409);
    assert_eq!(send(upload, sample(at, &session, 1, reading(2, false, json!(["Scout"])))).await.0, 204);
    let current = read().await;
    assert_eq!(current[0]["values"]["reverse_scrolls"], 2);
    assert_eq!(current[0]["values"]["reverse_party_targets"], json!(["Scout"]));
    assert!(current[0]["values"].get("reverse_places").is_none());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(axum::serve(listener, api.clone()).into_future());
    let mut request = format!("ws://127.0.0.1:{port}/api/telemetry/live?focus=1").into_client_request().unwrap();
    request.headers_mut().insert("origin", app.origin.parse().unwrap());
    request.headers_mut().insert("cookie", format!("sroster_session={viewer}").parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    let message = tokio::time::timeout(Duration::from_secs(2), socket.next()).await.unwrap().unwrap().unwrap();
    assert_eq!(serde_json::from_str::<Value>(message.to_text().unwrap()).unwrap(), current);
    drop(socket);
    server.abort();

    assert_eq!(send(queue, travel("party_member", "Scout", 3)).await.0, 409);
    assert_eq!(send(queue, travel("place", "Unreported place", 2)).await.0, 409);
    assert_eq!(send(queue, travel("party_member", "Scout", 2)).await.0, 202);
    assert_eq!(send(upload, sample(at, &session, 2, reading(2, false, json!([])))).await.0, 204);
    assert_eq!(read().await[0]["values"]["reverse_party_targets"], json!([]));
    assert!(send(next, claim.clone()).await.1["command"].is_null());

    let (status, receipt) = send(queue, travel("place", "Hotan", 2)).await;
    assert_eq!(status, 202);
    assert_eq!(send(next, claim.clone()).await.1["command"]["id"], receipt["id"]);
    assert_eq!(send(upload, sample(at, &session, 3, reading(2, true, json!(["Scout", "scout"])))).await.0, 204);
    assert!(read().await[0]["values"].get("reverse_party_targets").is_none());
    let authorize = format!("/v1/commands/{}/authorize", receipt["id"].as_str().unwrap());
    assert_eq!(send(&authorize, target).await.0, 403);
    assert_eq!(send(upload, sample(at, &session, 4, reading(0, false, Value::Null))).await.0, 204);
    assert_eq!(read().await[0]["values"]["reverse_scrolls"], 0);
    assert_eq!(send(queue, travel("place", "Hotan", 2)).await.0, 409);
    assert_eq!(send(upload, sample(at, &session, 5, reading(2, false, json!(["Scout"])))).await.0, 204);
    assert_eq!(send(upload, sample(at, &session, 6, json!({"hp":100,"reverse_scrolls":2}))).await.0, 204);
    assert!(read().await[0]["values"].get("reverse_scrolls").is_none());
    assert_eq!(send(queue, travel("party_member", "Scout", 2)).await.0, 409);
    assert_eq!(send(upload, sample(at, &session, 7, reading(2, false, json!(["Scout"])))).await.0, 204);
    app.live_measurements.latest.lock().unwrap().get_mut(&1).unwrap().received = Instant::now() - MAX_AGE;
    assert_eq!(send(queue, travel("party_member", "Scout", 2)).await.0, 409);

    let new_session = "b".repeat(32);
    assert_eq!(send("/v1/report", report(at + 1, &new_session, true)).await.0, 204);
    assert_eq!(send(upload, sample(at, &session, 8, reading(2, false, json!(["Scout"])))).await.0, 409);
    assert_eq!(send(queue, travel("party_member", "Bard", 3)).await.0, 409);
    assert_eq!(send("/v1/report", report(at + 2, &new_session, false)).await.0, 204);
    assert_eq!(send(upload, sample(at + 2, &new_session, 1, reading(2, false, json!(["Scout"])))).await.0, 204);
    assert!(read().await[0]["values"].get("reverse_scrolls").is_none());
    assert_eq!(send(queue, travel("party_member", "Bard", 3)).await.0, 202);
}

#[tokio::test]
async fn trade_commands_recheck_live_activity_at_queue_claim_and_dispatch() {
    let (_temp, app, viewer) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let at = chrono::Utc::now().timestamp() - 10;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, payload: Value| {
        let request = Request::post(path).header("content-type", "application/json");
        let request = if path.starts_with("/v1/") {
            request.header("authorization", format!("Bearer {credential}"))
        } else {
            request.header("cookie", format!("sroster_session={viewer}")).header("x-csrf-token", "fixture-csrf")
        };
        let response = api.clone().oneshot(request.body(Body::from(payload.to_string())).unwrap()).await.unwrap();
        let status = response.status().as_u16();
        let bytes = to_bytes(response.into_body(), 4096).await.unwrap();
        let data = if bytes.is_empty() { Value::Null } else { serde_json::from_slice(&bytes).unwrap() };
        (status, data)
    };
    let session = "a".repeat(32);
    let revision = "b".repeat(64);
    let report = |at, session: &str| json!({"version":1,"server":"Legion","name":"Blade","at":at,
        "game_session":session,"game_account_id":17,"level":114,"profile":"Trade","dead":false,
        "botting":true,"trading":false,"bot_controls":true,"start_trade_controls":true,"stop_trade_controls":true,
        "trade_loop":{"runs":2,"revision":revision}
    });
    let sample = |sequence, values: Value| json!({"server":"Legion","name":"Blade","at":at,
        "game_session":session,"sequence":sequence,"teleport":0,"observed_at":at + 1,"values":values
    });
    let command = |action: &str, parameters: Value| json!({
        "action":action,"parameters":parameters,"request_id":uuid::Uuid::new_v4()
    });
    let target = json!({"server":"Legion","name":"Blade","game_session":session});
    let claim = json!({"server":"Legion","name":"Blade","game_session":session,"authorize_dispatch":true});
    let start = || command("start_trade", json!({"expected_profile":"Trade","expected_loop_revision":revision}));
    let stop = || command("stop_trade", json!({}));
    let queue = "/api/characters/1/commands";
    let upload = "/v1/telemetry/live";
    let next = "/v1/commands/next";
    assert_eq!(send("/v1/report", report(at, &session)).await.0, 204);
    assert_eq!(send(queue, stop()).await.0, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(send(queue, stop()).await.0, 409);
    let (accepted, start_receipt) = send(queue, start()).await;
    assert_eq!(accepted, 202);

    assert_eq!(send(upload, sample(1, json!({"trading":true}))).await.0, 204);
    assert_eq!(send(queue, start()).await.0, 409);
    let (status, claimed) = send(next, claim.clone()).await;
    assert_eq!(status, 200);
    assert!(claimed["command"].is_null());
    let start_id = start_receipt["id"].as_str().unwrap().to_owned();
    app.db(move |db| {
        let status: String = db.query_row("SELECT status FROM gameplay_commands WHERE id=?1", [start_id], |r| r.get(0))?;
        assert_eq!(status, "cancelled");
        Ok(())
    }).await.unwrap();

    let (accepted, stop_receipt) = send(queue, stop()).await;
    assert_eq!(accepted, 202);
    assert_eq!(send(next, claim.clone()).await.1["command"]["id"], stop_receipt["id"]);
    assert_eq!(send(upload, sample(2, json!({"trading":false,"dead":true}))).await.0, 204);
    let authorize = format!("/v1/commands/{}/authorize", stop_receipt["id"].as_str().unwrap());
    assert_eq!(send(&authorize, target.clone()).await.0, 403);
    assert_eq!(send(queue, start()).await.0, 409);

    assert_eq!(send(upload, sample(3, json!({"trading":true,"dead":false}))).await.0, 204);
    let retry = stop();
    let (accepted, stop_receipt) = send(queue, retry.clone()).await;
    assert_eq!(accepted, 202);
    assert_eq!(send(next, claim).await.1["command"]["id"], stop_receipt["id"]);
    let authorize = format!("/v1/commands/{}/authorize", stop_receipt["id"].as_str().unwrap());
    assert_eq!(send(&authorize, target).await.0, 204);

    app.live_measurements.latest.lock().unwrap().get_mut(&1).unwrap().received = Instant::now() - MAX_AGE;
    assert_eq!(send(queue, stop()).await.0, 409);
    assert_eq!(send(queue, retry).await, (202, stop_receipt));
    assert_eq!(send(upload, sample(4, json!({"trading":true}))).await.0, 204);
    assert_eq!(send("/v1/report", report(at + 1, &session)).await.0, 204);
    assert_eq!(send(queue, stop()).await.0, 409);
}

#[tokio::test]
async fn party_roster_stream_and_http_share_live_members_and_the_scoped_saved_fallback() {
    use futures_util::SinkExt;
    use tokio_tungstenite::tungstenite::Message;

    let (_temp, app, viewer) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let at = chrono::Utc::now().timestamp() - 10;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, payload: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {credential}")).header("content-type", "application/json")
        .body(Body::from(payload.to_string())).unwrap()).await.unwrap().status().as_u16();
    let read = async |path: &str| {
        let response = api.clone().oneshot(Request::get(path).header("cookie", format!("sroster_session={viewer}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        let status = response.status().as_u16();
        let bytes = to_bytes(response.into_body(), 32_768).await.unwrap();
        (status, serde_json::from_slice::<Value>(&bytes).unwrap())
    };
    let first = "a".repeat(32);
    let report = |time, login: &str| json!({"version":1,"server":"Legion","name":"Blade","at":time,
        "game_session":login,"game_account_id":17,"guild":"Native guild","level":114,"game_locale":22});
    let regular = |time| json!({"server":"Legion","name":"Blade","at":time,"game_session":first,"observations":{
        "game_locale":22,"party":[{"name":"Scout","hp":8,"mp":7}],"guild":[{"name":"Guild member"}],
        "academy":[{"name":"Blade","member_type":0}],"taxi":[{"name":"Passenger","remaining":70}],
        "players":{"source":"nearby","rows":[{"name":"Visitor"}]}
    }});
    let live = |time, login: &str, sequence, party: Value| json!({"server":"Legion","name":"Blade","at":time,
        "game_session":login,"sequence":sequence,"teleport":0,"observed_at":time+1,
        "values":{"hp":500},"party_members":party});
    let member = json!({"name":"Scout","hp":0,"mp":9,"nearby":false,"remote_region":32769,"zone":"Native cave","leader":false});
    let full = "/api/characters/1/social";
    let party = "/api/characters/1/social?party_only=true";
    let upload = "/v1/telemetry/live";
    assert_eq!(send("/v1/report", report(at, &first)).await, 204);
    assert_eq!(send("/v1/social", regular(at)).await, 204);
    assert_eq!(read("/api/characters/1/social?party_only=true&guild_only=true").await.0, 400);
    let fallback = read(party).await.1;
    assert_eq!(fallback["observations"].as_object().unwrap().len(), 1);
    assert_eq!(fallback["observations"]["party"][0]["hp"], 8);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(axum::serve(listener, api.clone()).into_future());
    let mut request = format!("ws://127.0.0.1:{port}/api/live").into_client_request().unwrap();
    request.headers_mut().insert("origin", app.origin.parse().unwrap());
    request.headers_mut().insert("cookie", format!("sroster_session={viewer}").parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    socket.send(Message::Text(r#"{"type":"subscribe","views":[{"topic":"party_roster","character":1}]}"#.into())).await.unwrap();
    let mut next = async || tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let message = socket.next().await.unwrap().unwrap();
            if let Message::Text(text) = message {
                let frame: Value = serde_json::from_str(text.as_str()).unwrap();
                if frame["view"]["topic"] == "party_roster" {
                    return frame["data"].clone();
                }
            }
        }
    }).await.unwrap();
    assert_eq!(next().await["observations"], fallback["observations"]);

    assert_eq!(send(upload, live(at, &first, 1, json!([member,{"name":"Blade","leader":true}]))).await, 204);
    let current = next().await;
    assert_eq!(current["party_live"], true);
    assert_eq!(current["at"], at + 1);
    assert_eq!(current["observations"]["party"][0]["hp"], 0);
    assert_eq!(current["observations"]["party"][0]["remote_region"], 32769);
    assert_eq!(read(party).await.1["observations"], current["observations"]);
    assert_eq!(read(full).await.1["observations"]["party"][0]["hp"], 8);

    let mut leader = member.clone();
    leader["leader"] = json!(true);
    assert_eq!(send(upload, live(at, &first, 2, json!([leader,{"name":"Blade","leader":false}]))).await, 204);
    let changed = next().await;
    assert_eq!(changed["observations"]["party"][0]["leader"], true);
    assert_eq!(changed["observations"]["party"][1]["leader"], false);
    assert_eq!(read(party).await.1["observations"], changed["observations"]);

    assert_eq!(send(upload, live(at, &first, 3, json!([]))).await, 204);
    let cleared = next().await;
    assert_eq!(cleared["observations"]["party"], json!([]));
    assert_eq!(send(upload, live(at, &first, 1, json!([member]))).await, 204);
    assert_eq!(read(party).await.1["observations"], cleared["observations"]);
    assert_eq!(send(upload, live(at, &first, 4, Value::Null)).await, 204);
    assert_eq!(next().await["observations"], fallback["observations"]);

    assert_eq!(send(upload, live(at, &first, 5, json!([member]))).await, 204);
    assert_eq!(next().await["party_live"], true);
    app.live_measurements.latest.lock().unwrap().get_mut(&1).unwrap().received = Instant::now() - MAX_AGE;
    let expired = next().await;
    assert!(expired.get("party_live").is_none());
    assert_eq!(expired["observations"], fallback["observations"]);
    assert_eq!(send(upload, live(at, &first, 6, json!([member]))).await, 204);
    assert_eq!(next().await["party_live"], true);

    assert_eq!(send("/v1/events", json!({"server":"Legion","name":"Blade","at":at,"events":[
        {"id":uuid::Uuid::new_v4(),"at":at+2,"kind":"game_disconnect","disconnect_session":first}
    ]})).await, 204);
    let disconnected = next().await;
    assert_eq!(disconnected["fresh"], false);
    assert!(disconnected.get("party_live").is_none());
    assert_eq!(disconnected["observations"], fallback["observations"]);
    assert_eq!(read(party).await.1["observations"], disconnected["observations"]);
    let saved = read(full).await.1;
    assert_eq!(saved["fresh"], false);
    assert!(saved["observations"]["players"].is_null());
    assert!(saved["observations"]["taxi"].is_null());
    for (path, key) in [("players_only", "players"), ("taxi_only", "taxi")] {
        let frame = read(&format!("{full}?{path}=true")).await.1;
        assert_eq!(frame["fresh"], false);
        assert!(frame["observations"][key].is_null());
    }
    for (path, key, name) in [("guild_only", "guild", "Guild member"), ("academy_only", "academy", "Blade")] {
        let frame = read(&format!("{full}?{path}=true")).await.1;
        assert_eq!(frame["fresh"], false);
        assert_eq!(frame["observations"][key][0]["name"], name);
    }
    assert_eq!(send("/v1/report", report(at + 1, &first)).await, 204);
    assert_eq!(send("/v1/social", regular(at + 1)).await, 409);
    assert_eq!(send(upload, live(at + 1, &first, 6, json!([]))).await, 409);
    let new = "b".repeat(32);
    assert_eq!(send("/v1/report", report(at + 3, &new)).await, 204);
    assert!(next().await["observations"].is_null());
    assert_eq!(send(upload, live(at + 3, &new, 1, json!([member]))).await, 204);
    assert_eq!(next().await["party_live"], true);

    app.db(|db| { db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?; Ok(()) }).await.unwrap();
    app.notify();
    assert!(next().await.is_null());
    assert_eq!(read(party).await.0, 404);
    server.abort();
}

#[test]
fn live_percentage_requires_a_complete_bounded_experience_pair() {
    for (xp, max, percentage) in [
        (json!(0), json!(500), Some(0.0)),
        (json!(500), json!(500), Some(100.0)),
        (json!(501), json!(500), None),
        (json!(0), json!(0), None),
        (Value::Null, json!(500), None),
        (json!(0), Value::Null, None),
        (json!("unknown"), json!(500), None),
    ] {
        let data = json!({"xp":xp,"max_xp":max,"xp_percent":99});
        let sanitized = values(data.as_object().unwrap().clone());
        assert_eq!(sanitized.get("xp_percent").and_then(Value::as_f64), percentage);
    }
}

#[test]
fn full_and_live_buff_values_preserve_empty_unavailable_and_legacy_omission() {
    for (provided, expected) in [
        (json!(["Bénédiction", "Native ward"]), json!(["Bénédiction", "Native ward"])),
        (json!([]), json!([])),
        (Value::Null, Value::Null),
        (json!(["Native ward", ""]), Value::Null),
        (json!([{"name":"Native ward"}]), Value::Null),
        (json!(vec!["Native ward"; 81]), Value::Null),
    ] {
        let input = json!({"hp":100,"buffs":provided});
        let fields = input.as_object().unwrap();
        for reading in [crate::telemetry::clean(1, fields), values(fields.clone())] {
            assert_eq!(reading.get("buffs"), Some(&expected));
            assert_eq!(reading["hp"], 100);
        }
    }
    let no_buffs = json!({"hp":100}).as_object().unwrap().clone();
    assert!(!values(no_buffs).contains_key("buffs"));
}

#[test]
fn supplies_preserve_measured_zero_and_reject_invalid_counts() {
    let input = json!({"potions":{"hp":19,"mp":0,"vigor":0},"scrolls":0,"free_slots":0,"durability":0});
    let fields = input.as_object().unwrap();
    let normal = crate::telemetry::clean(1, fields);
    for reading in [normal, values(fields.clone())] {
        assert_eq!(reading["potions"], input["potions"]);
        assert_eq!(reading["scrolls"], 0);
        assert_eq!(reading["free_slots"], 0);
        assert_eq!(reading["durability"], 0);
    }
    for bad in [json!(-1), json!(1.5), json!("4"), json!(9_007_199_254_740_992_u64)] {
        let input = json!({"potions":{"hp":19,"vigor":bad},"scrolls":bad});
        let live = values(input.as_object().unwrap().clone());
        assert_eq!(live["potions"], json!({"hp":19}));
        assert!(!live.contains_key("scrolls"));
    }
    let absent = json!({"potions":null,"scrolls":null,"free_slots":null,"durability":null});
    assert_eq!(values(absent.as_object().unwrap().clone()), *absent.as_object().unwrap());
}

#[test]
fn expired_measurements_keep_the_sequence_watermark_until_the_report_expires() {
    let measurements = Measurements::default();
    let reporter = || Reporter { installation: 1, account: None, session: "c".repeat(32), credential: "test".into() };
    let sample = |sequence, received| Sample {
        reporter: reporter(), at: 25, observed_at: Some(26), botting_observation: None, bot_run: None,
        bot_observations: Vec::new(),
        sequence, teleport: 0, received, received_at: 27,
        point: Some(Point { region: 25000, x: 8.0, y: 9.0, z: 0.0 }),
        map_observer: Some(Point { region: 25000, x: 8.0, y: 9.0, z: 0.0 }),
        party: Some(Vec::new()),
        party_members: Some(Vec::new()),
        nearby: Some(serde_json::from_value(json!({"region":25000,"x":8,"y":9,"monsters":[]})).unwrap()),
        nearby_objects: Some(NearbyObjects { npcs: Some(Vec::new()), drops: None }),
        pets: Some(serde_json::from_value(json!({"rows":[]})).unwrap()),
        taxi: Some(serde_json::from_value(json!({"rows":[]})).unwrap()),
        guild: Some(Arc::new(LeasedObservation {
            observed_at: 26, received_at: 27, received,
            frame: serde_json::from_value(json!({"name":null,"observations":{"guild":[],"guild_union":[]}})).unwrap(),
        })),
        academy: Some(Arc::new(LeasedObservation {
            observed_at: 26, received_at: 27, received,
            frame: serde_json::from_value(json!({"academy":[]})).unwrap(),
        })),
        quests: Some(Arc::new(LeasedObservation {
            observed_at: 26, received_at: 27, received,
            frame: serde_json::from_value(json!({"rows":[]})).unwrap(),
        })),
        town_shops: Some(Arc::new(LeasedObservation {
            observed_at: 26, received_at: 27, received,
            frame: serde_json::from_value(json!({"rows":{"shops":[],"limited":false}})).unwrap(),
        })),
        players: Some(Arc::new(LeasedObservation {
            observed_at: 26, received_at: 27, received,
            frame: serde_json::from_value(json!({"players":{"source":"nearby","rows":[]}})).unwrap(),
        })),
        values: values(json!({"hp":38}).as_object().unwrap().clone()),
    };
    measurements.record(1, sample(2, Instant::now() - MAX_AGE));
    let mut changes = measurements.changes.subscribe();
    for sequence in [1, 2] {
        measurements.record(1, sample(sequence, Instant::now()));
    }
    assert!(matches!(changes.try_recv(), Err(broadcast::error::TryRecvError::Empty)));
    {
        let latest = measurements.latest.lock().unwrap();
        assert_eq!(latest[&1].sequence, 2);
        assert!(!latest[&1].current(&reporter(), 25));
        assert!(latest[&1].point.is_none() && latest[&1].values.is_empty());
        assert!(latest[&1].map_observer.is_none());
        assert!(latest[&1].party.is_none());
        assert!(latest[&1].party_members.is_none());
        assert!(latest[&1].nearby.is_none());
        assert!(latest[&1].nearby_objects.is_none());
        assert!(latest[&1].pets.is_none());
        assert!(latest[&1].taxi.is_none());
        assert!(latest[&1].guild.is_none());
        assert!(latest[&1].academy.is_none());
        assert!(latest[&1].quests.is_none());
        assert!(latest[&1].town_shops.is_none());
        assert!(latest[&1].players.is_none());
        assert!(latest[&1].observed_at.is_none());
    }
    measurements.record(1, sample(3, Instant::now()));
    assert_eq!(changes.try_recv().unwrap().character, 1);
    assert!(measurements.latest.lock().unwrap()[&1].current(&reporter(), 25));
    {
        let mut latest = measurements.latest.lock().unwrap();
        let sample = latest.get_mut(&1).unwrap();
        let guild = sample.guild.as_mut().unwrap();
        Arc::get_mut(guild).unwrap().received = Instant::now() - MAX_AGE;
        let academy = sample.academy.as_mut().unwrap();
        Arc::get_mut(academy).unwrap().received = Instant::now() - MAX_AGE;
        let quests = sample.quests.as_mut().unwrap();
        Arc::get_mut(quests).unwrap().received = Instant::now() - MAX_AGE;
        let players = sample.players.as_mut().unwrap();
        Arc::get_mut(players).unwrap().received = Instant::now() - MAX_AGE;
    }
    let mut renewal = sample(4, Instant::now());
    renewal.guild = None;
    renewal.academy = None;
    renewal.quests = None;
    renewal.players = None;
    measurements.record(1, renewal);
    let latest = measurements.latest.lock().unwrap();
    assert!(latest[&1].current(&reporter(), 25));
    assert!(latest[&1].guild.is_none());
    assert!(latest[&1].academy.is_none());
    assert!(latest[&1].quests.is_none());
    assert!(latest[&1].players.is_none());
}

#[tokio::test]
async fn live_threshold_reminders_require_a_new_scoped_sample_and_deliver_once() {
    let (_temp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let session = "c".repeat(32);
    let bound_session = session.clone();
    let report_at = chrono::Utc::now().timestamp() - 20;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1,received_at=datetime(?1,'unixepoch') WHERE id=1", [report_at])?;
        crate::social::bind_report(db, 1, 1, None, None, Some(&bound_session))?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let note = uuid::Uuid::new_v4().to_string();
    let level = uuid::Uuid::new_v4().to_string();
    let gold = uuid::Uuid::new_v4().to_string();
    let later_level = uuid::Uuid::new_v4().to_string();
    let saved = api.clone().oneshot(Request::put(format!("/api/notes/{note}"))
        .header("cookie", format!("sroster_session={friend}"))
        .header("x-csrf-token", "fixture-csrf").header("content-type", "application/json")
        .body(Body::from(json!({"revision":0,"title":"Live thresholds","characters":[1],"reminders":[
            {"id":level,"kind":"level","character":1,"threshold":114},
            {"id":gold,"kind":"gold","character":1,"threshold":100},
            {"id":later_level,"kind":"level","character":1,"threshold":115}
        ]}).to_string())).unwrap()).await.unwrap();
    assert_eq!(saved.status(), 201);
    let armed_at = app.db(move |db| Ok(db.query_row(
        "SELECT min(armed_after) FROM note_reminders WHERE note=?1", [note], |r| r.get::<_, i64>(0),
    )?)).await.unwrap();
    let push = async |sequence, observed_at: Option<i64>, game_session: &str, values: Value| {
        api.clone().oneshot(Request::post("/v1/telemetry/live")
            .header("authorization", format!("Bearer {token}")).header("content-type", "application/json")
            .body(Body::from(json!({"server":"Legion","name":"Blade","at":report_at,"game_session":game_session,
                "sequence":sequence,"teleport":0,"observed_at":observed_at,"values":values}).to_string())).unwrap())
            .await.unwrap().status()
    };
    let inbox = async || -> Value {
        let response = api.clone().oneshot(Request::get("/api/notifications")
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap()
    };
    let both = json!({"level":114,"gold":101});
    assert_eq!(push(1, Some(armed_at), &session, both.clone()).await, 204);
    assert_eq!(push(2, Some(armed_at + 1), &session, json!({"level":113,"gold":100})).await, 204);
    assert_eq!(push(2, Some(armed_at + 1), &session, both.clone()).await, 204);
    assert_eq!(push(3, None, &session, both.clone()).await, 204);
    assert_eq!(push(4, Some(armed_at + 35), &session, both.clone()).await, 204);
    assert_eq!(push(5, Some(armed_at + 1), &"e".repeat(32), both.clone()).await, 409);
    assert_eq!(inbox().await["unread"], 0);

    let mut updates = app.view_changes.subscribe();
    assert_eq!(push(5, Some(armed_at + 1), &session, json!({"level":114,"gold":100})).await, 204);
    assert!(std::iter::from_fn(|| updates.try_recv().ok())
        .any(|change| matches!(change, crate::live::Change::ReminderInbox(None))));
    assert_eq!(inbox().await["notifications"][0]["id"], level);
    assert_eq!(inbox().await["unread"], 1);
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1 AND grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(push(6, Some(armed_at + 1), &session, both.clone()).await, 204);
    assert_eq!(inbox().await["unread"], 0);
    app.db(|db| {
        db.execute("INSERT INTO sroster_friendgrant(access,character_id,grantee_id) VALUES ('read',1,2)", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(inbox().await["unread"], 1);
    assert_eq!(push(7, Some(armed_at + 1), &session, both.clone()).await, 204);
    assert_eq!(push(8, Some(armed_at + 1), &session, both).await, 204);
    let receipts = inbox().await;
    assert_eq!(receipts["unread"], 2);
    assert!(receipts["notifications"].as_array().unwrap().iter().any(|entry| entry["id"] == gold));

    let full_report = api.clone().oneshot(Request::post("/v1/report")
        .header("authorization", format!("Bearer {token}")).header("content-type", "application/json")
        .body(Body::from(json!({"version":1,"server":"Legion","name":"Blade","at":armed_at+2,
            "game_session":session,"level":115,"gold":101}).to_string())).unwrap()).await.unwrap();
    assert_eq!(full_report.status(), 204);
    let receipts = inbox().await;
    assert_eq!(receipts["unread"], 3);
    assert!(receipts["notifications"].as_array().unwrap().iter().any(|entry| entry["id"] == later_level));
}

#[tokio::test]
async fn bot_stop_reminders_follow_the_last_live_state_across_full_reports() {
    let (_temp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let report_at = chrono::Utc::now().timestamp() - 20;
    let session = "c".repeat(32);
    let bound_session = session.clone();
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1,received_at=datetime(?1,'unixepoch'),
            latest=json_set(latest,'$.botting',json('true')) WHERE id=1", [report_at])?;
        crate::social::bind_report(db, 1, 1, None, None, Some(&bound_session))?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let save = async || {
        let note = uuid::Uuid::new_v4().to_string();
        let reminder = uuid::Uuid::new_v4();
        let response = api.clone().oneshot(Request::put(format!("/api/notes/{note}"))
            .header("cookie", format!("sroster_session={friend}")).header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(json!({"revision":0,"title":"Run stopped","characters":[1],"reminders":[
                {"id":reminder,"kind":"bot_stop","character":1}
            ]}).to_string())).unwrap()).await.unwrap();
        assert_eq!(response.status(), 201);
        app.db(move |db| Ok(db.query_row("SELECT armed_after FROM note_reminders WHERE note=?1", [note],
            |row| row.get::<_, i64>(0))?)).await.unwrap()
    };
    let push = async |path: &str, body: Value| {
        let response = api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {token}")).header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap();
        assert_eq!(response.status(), 204);
    };
    let live = async |sequence, observed_at, native_state: Value| {
        push("/v1/telemetry/live", json!({"server":"Legion","name":"Blade","at":report_at,"game_session":session,
            "sequence":sequence,"teleport":0,"observed_at":observed_at,"values":{"level":114,"botting":native_state}})).await;
    };
    let full = async |at, botting, game_session: &str| {
        push("/v1/report", json!({"version":1,"level":114,"server":"Legion","name":"Blade","at":at,
            "game_session":game_session,"botting":botting})).await;
    };
    let unread = async || {
        let response = api.clone().oneshot(Request::get("/api/notifications")
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap()["unread"].as_i64().unwrap()
    };

    let armed_at = save().await;
    live(1, armed_at, json!(false)).await;
    live(2, armed_at + 1, json!(false)).await;
    live(3, armed_at + 1, json!(true)).await;
    live(4, armed_at + 1, Value::Null).await;
    live(5, armed_at + 1, json!(false)).await;
    assert_eq!(unread().await, 0);
    live(6, armed_at + 1, json!(true)).await;
    live(6, armed_at + 2, json!(false)).await;
    assert_eq!(unread().await, 0);
    live(7, armed_at + 2, json!(false)).await;
    live(8, armed_at + 2, json!(false)).await;
    assert_eq!(unread().await, 1);

    let after_stop = save().await.max(armed_at + 2);
    full(after_stop + 1, false, &session).await;
    assert_eq!(unread().await, 1);
    full(after_stop + 2, true, &session).await;
    let new_login = "e".repeat(32);
    full(after_stop + 3, false, &new_login).await;
    assert_eq!(unread().await, 1);
    full(after_stop + 4, true, &new_login).await;
    full(after_stop + 5, false, &new_login).await;
    assert_eq!(unread().await, 2);
}

#[tokio::test]
async fn uncommanded_stops_reach_alerts_before_the_heartbeat_and_survive_replay() {
    let (temp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let anchor = chrono::Utc::now().timestamp() - 2;
    let session = "c".repeat(32);
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [anchor - 1])?;
        db.execute("UPDATE sroster_friendgrant SET permissions='[\"run_bot\"]' WHERE character_id=1", [])?;
        db.execute("INSERT INTO alert_preferences(player,revision,in_app,shared,kinds)
            VALUES(2,1,1,1,'[\"observed_bot_stop\"]')", [])?;
        Ok(())
    }).await.unwrap();
    let post = async |app: &App, path: &str, body: Value| {
        let request = Request::post(path).header("content-type", "application/json");
        let request = if path.starts_with("/v1/") {
            request.header("authorization", format!("Bearer {token}"))
        } else {
            request.header("cookie", format!("sroster_session={friend}"))
                .header("x-csrf-token", "fixture-csrf")
        };
        let response = router(app.clone()).oneshot(request.body(Body::from(body.to_string())).unwrap()).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 8192).await.unwrap();
        (status, serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null))
    };
    let claim_stop = async |app: &App, game_session: &str, authorize_dispatch: bool| {
        let (status, queued) = post(app, "/api/characters/1/commands", json!({
            "action":"stop_bot","request_id":uuid::Uuid::new_v4()
        })).await;
        assert_eq!(status, 202);
        let (status, claimed) = post(app, "/v1/commands/next", json!({"server":"Legion","name":"Blade",
            "game_session":game_session,"authorize_dispatch":authorize_dispatch})).await;
        assert_eq!(status, 200);
        assert_eq!(claimed["command"]["id"], queued["id"]);
        queued["id"].as_str().unwrap().to_string()
    };
    let full = async |app: &App, at, botting, game_session: &str| {
        let (status, _) = post(app, "/v1/report", json!({"version":1,"server":"Legion","name":"Blade","level":114,"at":at,
            "game_account_id":17,"game_session":game_session,"botting":botting,"bot_controls":true})).await;
        assert_eq!(status, 204);
    };
    let live = async |app: &App, at, sequence, botting: bool| {
        let (status, _) = post(app, "/v1/telemetry/live", json!({"server":"Legion","name":"Blade","at":at,"game_session":session,
            "observed_at":at+1,"sequence":sequence,"teleport":0,"values":{"botting":botting}})).await;
        assert_eq!(status, 204);
    };
    let count = async |app: &App| {
        let response = router(app.clone()).oneshot(Request::get("/api/alerts")
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap()["unread"]
            .as_i64().unwrap()
    };

    full(&app, anchor, true, &session).await;
    let mut changes = app.view_changes.subscribe();
    live(&app, anchor, 1, false).await;
    let updates: Vec<_> = std::iter::from_fn(|| changes.try_recv().ok()).collect();
    assert!(updates.iter().any(|change| matches!(change, crate::live::Change::AlertInbox(None))));
    assert!(updates.iter().any(|change| matches!(change, crate::live::Change::HistoryEvents(1))));
    assert_eq!(count(&app).await, 1);
    live(&app, anchor, 1, false).await;
    live(&app, anchor, 2, false).await;
    live(&app, anchor, 3, true).await;
    live(&app, anchor, 4, false).await;
    assert_eq!(count(&app).await, 2);

    let reopened = App::new(temp.path().join("test.db"), "http://localhost:8000".into()).await.unwrap();
    live(&reopened, anchor, 3, true).await;
    live(&reopened, anchor, 5, false).await;
    assert_eq!(count(&reopened).await, 2);
    let current = App::new(temp.path().join("test.db"), "http://localhost:8000".into()).await.unwrap();
    full(&current, anchor + 2, false, &session).await;
    assert_eq!(count(&current).await, 2);

    full(&current, anchor + 3, true, &session).await;
    let pending = claim_stop(&current, &session, true).await;
    live(&current, anchor + 3, 6, false).await;
    assert_eq!(count(&current).await, 3);
    assert_eq!(post(&current, &format!("/v1/commands/{pending}/ack"),
        json!({"server":"Legion","name":"Blade","success":false})).await.0, 204);

    full(&current, anchor + 4, true, &session).await;
    let authorized = claim_stop(&current, &session, true).await;
    assert_eq!(post(&current, &format!("/v1/commands/{authorized}/authorize"),
        json!({"server":"Legion","name":"Blade","game_session":session})).await.0, 204);
    live(&current, anchor + 4, 7, false).await;
    assert_eq!(count(&current).await, 3);

    full(&current, anchor + 5, true, &session).await;
    claim_stop(&current, &session, false).await;
    let next_session = "e".repeat(32);
    full(&current, anchor + 6, false, &next_session).await;
    assert_eq!(count(&current).await, 3);
    full(&current, anchor + 7, true, &next_session).await;
    full(&current, anchor + 8, false, &next_session).await;
    assert_eq!(count(&current).await, 4);

    full(&current, anchor + 9, true, &next_session).await;
    claim_stop(&current, &next_session, false).await;
    full(&current, anchor + 10, false, &next_session).await;
    assert_eq!(count(&current).await, 4);
}

#[tokio::test]
async fn live_positions_require_the_current_report_session_and_character_grant() {
    let (_temp, app, viewer) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let session = "c".repeat(32);
    let observed_session = session.clone();
    let at = chrono::Utc::now().timestamp();
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at])?;
        crate::social::bind_report(db, 1, 1, None, None, Some(&observed_session))?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let push = async |body: Value| api.clone().oneshot(Request::post("/v1/telemetry/live")
        .header("authorization", format!("Bearer {token}")).header("content-type", "application/json")
        .body(Body::from(body.to_string())).unwrap()).await.unwrap().status();
    let read = async |server: &str| {
        let result = api.clone().oneshot(Request::get(format!("/api/telemetry?server={server}"))
            .header("cookie", format!("sroster_session={viewer}")).body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(result.status(), StatusCode::OK);
        serde_json::from_slice::<Value>(&to_bytes(result.into_body(), 4096).await.unwrap()).unwrap()
    };
    let focused = async |focus, server: &str| {
        let result = api.clone().oneshot(Request::get(format!("/api/telemetry?focus={focus}&server={server}"))
            .header("cookie", format!("sroster_session={viewer}")).body(Body::empty()).unwrap()).await.unwrap();
        let status = result.status();
        let body = to_bytes(result.into_body(), 4096).await.unwrap();
        (status, serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null))
    };
    let member = json!({"name":"Scout","guild":null,"level":80,"hp":0,"mp":4,"leader":null,"nearby":false,
        "position":null,"remote_region":32769,"zone":"Native cave"});
    let nearby = json!({"region":25000,"x":6428.2,"y":1086.7,
        "players":[{"name":"Visitor","region":25000,"x":6430.0,"y":1086.7,"estimated":true}],
        "monsters":[{"name":"Mangyang","region":25000,"x":6431.0,"y":1086.7,"model":1933,"level":1},
                    {"name":"Mangyang","region":25000,"x":6432.0,"y":1086.7,"model":1933,"level":1}]});
    let objects = json!({"npcs":[{"name":"Jangan","region":25000,"x":6430.0,"y":1086.0}],
        "drops":[{"name":"Blade","region":25000,"x":6431.0,"y":1086.0,"model":4085,"plus":2,"blue":true,"can_pick":false},
                 {"name":"Blade","region":25000,"x":6432.0,"y":1086.0,"model":4085,"plus":0,"blue":false,"can_pick":true}]});
    let mut point = json!({"server":"Legion","name":"Blade","at":at,"game_session":session,
        "sequence":2,"teleport":3,"position":{"region":25000,"x":6428.2,"y":1086.7,"z":11.0},
        "party":[{"name":"Guard","region":25001,"x":6529.0,"y":1086.7}],
        "party_members":[member],
        "nearby":nearby,
        "nearby_objects":objects,
        "values":{"hp":0,"dead":true,"mp":200,"xp":20,"max_xp":100,"botting":false,"gold_per_loop":-200,
            "native_sp":{"per_hour":15,"private_metadata":"omit"},"potions":{"hp":0,"mp":9,"vigor":7},
            "weapon":"Native blade +7","shield":null,"scrolls":0,"private_metadata":"omit"}});
    assert_eq!(push(json!({})).await, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(push(point.clone()).await, StatusCode::CONFLICT);
    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.game_locale',22) WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    let mut invalid = point.clone();
    invalid["game_session"] = json!("b".repeat(32));
    assert_eq!(push(invalid).await, StatusCode::CONFLICT);
    for rejected in [
        json!([{"name":"Blade","region":25000,"x":1,"y":2}]),
        json!([{"name":"Scout","region":0,"x":1,"y":2}]),
        json!([{"name":"Scout","region":25000,"x":1,"y":2,"estimated":true}]),
        json!([{"name":"Scout","region":25000,"x":1,"y":2},{"name":"scout","region":25000,"x":3,"y":4}]),
    ] {
        let mut invalid = point.clone();
        invalid["party"] = rejected;
        assert_eq!(push(invalid).await, StatusCode::BAD_REQUEST);
    }
    for rejected in [
        json!([{"name":"Scout","hp":11}]),
        json!([{"name":"Scout","mp":11}]),
        json!([{"name":"Scout","nearby":false,"position":{"region":25000,"x":1,"y":2}}]),
        json!([{"name":"Scout","nearby":false,"remote_region":32769,"distance":10}]),
        json!([{"name":"Scout","nearby":true,"remote_region":32769}]),
        json!([{"name":"Scout","nearby":false,"remote_region":0,"zone":"Unknown"}]),
        json!([{"name":"Scout"},{"name":"scout"}]),
        json!((0..33).map(|i| json!({"name":format!("Member{i}")})).collect::<Vec<_>>()),
    ] {
        let mut invalid = point.clone();
        invalid["party_members"] = rejected;
        assert_eq!(push(invalid).await, StatusCode::BAD_REQUEST);
    }
    let mut native_id = point.clone();
    native_id["party_members"][0]["player_id"] = json!(12345);
    assert_eq!(push(native_id).await, StatusCode::UNPROCESSABLE_ENTITY);
    for (field, value) in [
        ("region", json!(32769)),
        ("players", json!([{"name":"Blade","region":25000,"x":6430,"y":1086}])),
        ("players", json!([{"name":"Visitor","region":32769,"x":6430,"y":1086,"estimated":true}])),
        ("monsters", json!([{"name":"Mangyang","region":25000,"x":6430,"y":1086,"model":0}])),
    ] {
        let mut bad = point.clone();
        bad["nearby"][field] = value;
        assert_eq!(push(bad).await, StatusCode::BAD_REQUEST);
    }
    for invalid in [
        json!({}),
        json!({"drops":[{"name":"Blade","region":0,"x":6431.0,"y":1086.0}]}),
        json!({"npcs":[{"name":"Jangan","region":25000,"x":6431.0,"y":1086.0,"estimated":true}]}),
    ] {
        let mut bad = point.clone();
        bad["nearby_objects"] = invalid;
        assert_eq!(push(bad).await, StatusCode::BAD_REQUEST);
    }
    let mut missing_position = point.clone();
    missing_position["position"] = Value::Null;
    assert_eq!(push(missing_position).await, StatusCode::BAD_REQUEST);
    assert_eq!(push(point.clone()).await, StatusCode::NO_CONTENT);
    assert_eq!(read("Legion").await, json!([{"id":1,"reported_at":at,"position":{"motion":position_motion(&session, 3),
        "region":25000,"x":6428.2,"y":1086.7,"z":11.0},
        "party":[{"name":"Guard","region":25001,"x":6529.0,"y":1086.7}],
        "party_members":[member],
        "values":{"hp":0,"dead":true,"mp":200,"xp":20,"max_xp":100,"xp_percent":20.0,"botting":false,"botting_seconds":null,
            "gold_per_loop":-200,"native_sp":{"per_hour":15},"potions":{"hp":0,"mp":9,"vigor":7},"scrolls":0,
            "weapon":"Native blade +7","shield":null}}]));
    assert_eq!(read("Other").await, json!([]));
    assert_eq!(focused(1, "Legion").await.1[0]["nearby"], nearby);
    assert_eq!(focused(1, "Legion").await.1[0]["nearby_objects"], objects);
    assert_eq!(focused(1, "Other").await.1, json!([]));
    assert_eq!(focused(999, "Legion").await.1, json!([]));
    assert_eq!(focused(0, "Legion").await.0, StatusCode::BAD_REQUEST);
    let mut replay = point.clone();
    replay["sequence"] = json!(1);
    replay["position"]["x"] = json!(100.0);
    replay["party"] = json!([]);
    replay["party_members"] = json!([]);
    replay["nearby"]["players"] = json!([]);
    replay["nearby_objects"]["drops"] = json!([]);
    assert_eq!(push(replay).await, StatusCode::NO_CONTENT);
    assert_eq!(read("Legion").await[0]["position"]["x"], 6428.2);
    assert_eq!(read("Legion").await[0]["party"][0]["name"], "Guard");
    assert_eq!(read("Legion").await[0]["party_members"][0], member);
    assert_eq!(focused(1, "Legion").await.1[0]["nearby"], nearby);
    assert_eq!(focused(1, "Legion").await.1[0]["nearby_objects"], objects);

    let mut cleared_stats = point.clone();
    cleared_stats["sequence"] = json!(3);
    cleared_stats["values"] = json!({"exp_ratio":null,"gold_per_loop":null,"native_sp":null,"potions":null,"scrolls":null,
        "hp":0,"botting":false,"received_at":null,"private_metadata":null,"level":115,"xp":0,"max_xp":null,
        "job_type":null,"job_level":null,"job_xp":null,"job_max_xp":null,"xp_percent":99,
        "weapon":{"name":"Invalid weapon"},"shield":"Native arrows"});
    assert_eq!(push(cleared_stats).await, StatusCode::NO_CONTENT);
    assert_eq!(read("Legion").await[0]["values"],
        json!({"hp":0,"botting":false,"botting_seconds":null,"exp_ratio":null,"gold_per_loop":null,"native_sp":null,"potions":null,"scrolls":null,
            "level":115,"xp":0,"max_xp":null,"job_type":null,"job_level":null,"job_xp":null,"job_max_xp":null,
            "shield":"Native arrows"}));
    assert_eq!(push(point.clone()).await, StatusCode::NO_CONTENT);
    assert_eq!(read("Legion").await[0]["values"].get("native_sp"), Some(&Value::Null));

    let terrain = api.clone().oneshot(Request::get("/api/characters/1/map/terrain?left=6300&bottom=1000&right=6500&top=1200")
        .header("cookie", format!("sroster_session={viewer}")).body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(terrain.status(), StatusCode::OK);
    let terrain: Value = serde_json::from_slice(&to_bytes(terrain.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(terrain["region"], 25000);
    assert_eq!(terrain["outdoor"], true);

    let position = app.live_measurements.clone();
    app.db(move |db| {
        assert!(position.current_position(db, 1)?.is_some());
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at + 1])?;
        assert!(position.current_position(db, 1)?.is_none());
        Ok(())
    }).await.unwrap();
    assert_eq!(read("Legion").await, json!([]));
    assert_eq!(push(point.clone()).await, StatusCode::CONFLICT);
    point["at"] = json!(at + 1);
    point["sequence"] = json!(4);
    assert_eq!(push(point.clone()).await, StatusCode::NO_CONTENT);
    let latest = read("Legion").await;
    assert_eq!(latest[0]["reported_at"], at + 1);
    assert_eq!(latest[0]["values"]["hp"], 0);

    let anonymous = api.clone().oneshot(Request::get("/api/telemetry")
        .body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);
    app.db(|db| {
        crate::social::bind_report(db, 1, 1, None, None, Some(&"d".repeat(32)))?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read("Legion").await, json!([]));
    assert_eq!(push(point.clone()).await, StatusCode::CONFLICT);
    let mut next = point;
    next["sequence"] = json!(1);
    next["game_session"] = json!("d".repeat(32));
    next["position"] = Value::Null;
    next.as_object_mut().unwrap().remove("party");
    next.as_object_mut().unwrap().remove("party_members");
    next.as_object_mut().unwrap().remove("nearby");
    assert_eq!(push(next.clone()).await, StatusCode::BAD_REQUEST);
    next.as_object_mut().unwrap().remove("nearby_objects");
    assert_eq!(push(next).await, StatusCode::NO_CONTENT);
    let without_position = read("Legion").await;
    assert!(without_position[0]["position"].is_null());
    assert!(without_position[0].get("party").is_none());
    assert!(without_position[0].get("party_members").is_none());
    assert_eq!(without_position[0]["values"]["hp"], 0);
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read("Legion").await, json!([]));
    assert_eq!(focused(1, "Legion").await.1, json!([]));
}

#[tokio::test]
async fn position_websocket_pushes_movement_without_a_roster_report_and_clears_revoked_access() {
    let (_temp, app, viewer) = fixture().await;
    let session = "a".repeat(32);
    let at = chrono::Utc::now().timestamp();
    app.db(move |db| {
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at])?;
        crate::social::bind_report(db, 1, 1, None, None, Some(&"a".repeat(32)))?;
        Ok(())
    }).await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let api = router(app.clone());
    let server = tokio::spawn(axum::serve(listener, api.clone()).into_future());
    let read = async |path: &str| {
        let response = api.clone().oneshot(Request::get(path)
            .header("cookie", format!("sroster_session={viewer}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap()
    };
    let mut request = format!("ws://127.0.0.1:{port}/api/telemetry/live").into_client_request().unwrap();
    request.headers_mut().insert("origin", app.origin.parse().unwrap());
    request.headers_mut().insert("cookie", format!("sroster_session={viewer}").parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    async fn frame<S>(socket: &mut S, timeout_ms: u64) -> Value
    where S: futures_util::Stream<Item = std::result::Result<tokio_tungstenite::tungstenite::Message, tokio_tungstenite::tungstenite::Error>> + Unpin {
        let message = tokio::time::timeout(Duration::from_millis(timeout_ms), socket.next())
            .await.unwrap().unwrap().unwrap();
        serde_json::from_str(message.to_text().unwrap()).unwrap()
    }
    assert_eq!(frame(&mut socket, 1000).await, json!([]));
    let sample = |sequence, party, hp: Option<u8>| Sample {
        reporter: Reporter { installation: 1, account: None, session: session.clone(), credential: "test".into() },
        at, observed_at: None, botting_observation: None, bot_run: None, bot_observations: Vec::new(),
        sequence, teleport: 0, received: Instant::now(), received_at: at,
        point: Some(Point { region: 25000, x: 8.0, y: 9.0, z: 0.0 }),
        map_observer: None,
        party: Some(serde_json::from_value(party).unwrap()),
        party_members: Some(hp.into_iter().map(|hp| serde_json::from_value(json!({"name":"Scout","hp":hp,"mp":8})).unwrap()).collect()),
        nearby: None,
        nearby_objects: None,
        pets: None,
        taxi: None,
        guild: None,
        academy: None,
        quests: None,
        town_shops: None,
        players: None,
        values: values(json!({"hp":38,"xp":15,"max_xp":100}).as_object().unwrap().clone()),
    };
    let mut first = sample(1, json!([{"name":"Scout","region":25000,"x":2.0,"y":3.0}]), Some(10));
    first.values.extend(values(json!({"native_sp":{"per_hour":0}}).as_object().unwrap().clone()));
    app.live_measurements.record(1, first);
    let updated = frame(&mut socket, 650).await;
    assert_eq!(updated[0]["reported_at"], at);
    assert_eq!(updated[0]["position"]["x"], 8.0);
    assert_eq!(updated[0]["values"]["hp"], 38);
    assert_eq!(updated[0]["values"]["xp_percent"], 15.0);
    assert_eq!(updated[0]["values"]["native_sp"]["per_hour"], 0);
    assert_eq!(updated[0]["party"][0]["x"], 2.0);
    assert_eq!(updated[0]["party_members"][0]["hp"], 10);
    let marker = json!([{"name":"Scout","region":25000,"x":3.0,"y":3.0}]);
    let mut moved = sample(2, marker.clone(), Some(10));
    moved.values.extend(values(json!({"native_sp":null}).as_object().unwrap().clone()));
    app.live_measurements.record(1, moved);
    let updated = frame(&mut socket, 650).await;
    assert_eq!(updated[0]["party"][0]["x"], 3.0);
    assert_eq!(updated[0]["values"].get("native_sp"), Some(&Value::Null));
    app.live_measurements.record(1, sample(3, marker, Some(0)));
    assert_eq!(frame(&mut socket, 650).await[0]["party_members"][0]["hp"], 0);
    app.live_measurements.record(1, sample(4, json!([]), None));
    let empty = frame(&mut socket, 650).await;
    assert_eq!(empty[0]["party"], json!([]));
    assert_eq!(empty[0]["party_members"], json!([]));
    app.live_measurements.record(1, sample(5, json!([]), Some(4)));
    assert_eq!(frame(&mut socket, 650).await[0]["party_members"][0]["hp"], 4);
    let mut swapped = sample(6, json!([]), Some(4));
    swapped.values.extend(values(json!({"weapon":null,"shield":"Native arrows"}).as_object().unwrap().clone()));
    app.live_measurements.record(1, swapped);
    let equipment = frame(&mut socket, 650).await;
    assert_eq!(equipment[0]["reported_at"], at);
    assert_eq!(equipment[0]["values"].get("weapon"), Some(&Value::Null));
    assert_eq!(equipment[0]["values"]["shield"], "Native arrows");
    assert_eq!(read("/api/telemetry").await, equipment);

    let mut request = format!("ws://127.0.0.1:{port}/api/telemetry/live?focus=1").into_client_request().unwrap();
    request.headers_mut().insert("origin", app.origin.parse().unwrap());
    request.headers_mut().insert("cookie", format!("sroster_session={viewer}").parse().unwrap());
    let (mut actors, _) = connect_async(request).await.unwrap();
    assert!(frame(&mut actors, 1000).await[0].get("nearby").is_none());
    let mut moving = sample(7, json!([]), Some(4));
    moving.nearby = Some(serde_json::from_value(json!({"region":25000,"x":8.0,"y":9.0,
        "players":[{"name":"Visitor","region":25000,"x":10.0,"y":9.0}],"monsters":[]})).unwrap());
    app.live_measurements.record(1, moving);
    let focused = frame(&mut actors, 650).await;
    assert_eq!(focused[0]["nearby"]["players"][0]["x"], 10.0);
    assert_eq!(read("/api/telemetry?focus=1").await, focused);
    let compact = read("/api/telemetry?focus=1&actors=false").await;
    assert_eq!(compact[0]["position"], focused[0]["position"]);
    assert_eq!(compact[0]["values"], focused[0]["values"]);
    for omitted in ["party", "party_members", "map_observer", "nearby", "nearby_objects"] {
        assert!(compact[0].get(omitted).is_none());
    }
    let mut request = format!("ws://127.0.0.1:{port}/api/telemetry/live?focus=1&actors=false").into_client_request().unwrap();
    request.headers_mut().insert("origin", app.origin.parse().unwrap());
    request.headers_mut().insert("cookie", format!("sroster_session={viewer}").parse().unwrap());
    let (mut compact_socket, _) = connect_async(request).await.unwrap();
    assert_eq!(frame(&mut compact_socket, 1000).await, compact);

    let general = frame(&mut socket, 650).await;
    assert!(general[0].get("nearby").is_none());
    assert!(general[0]["values"].get("shield").is_none());
    assert_eq!(read("/api/telemetry").await, general);
    let mut empty = sample(8, json!([]), Some(4));
    empty.nearby = Some(serde_json::from_value(json!({"region":25000,"x":8.0,"y":9.0,"players":[]})).unwrap());
    app.live_measurements.record(1, empty);
    let update = frame(&mut actors, 650).await;
    assert_eq!(update[0]["nearby"]["players"], json!([]));
    assert!(update[0]["nearby"].get("monsters").is_none());
    let mut drops = sample(9, json!([]), Some(4));
    drops.nearby_objects = Some(serde_json::from_value(json!({"drops":[{
        "name":"White Silk","region":25000,"x":11.0,"y":9.0,"model":2147,"blue":false,"can_pick":true}]})).unwrap());
    app.live_measurements.record(1, drops);
    assert_eq!(frame(&mut actors, 650).await[0]["nearby_objects"]["drops"][0]["model"], 2147);
    let mut picked_up = sample(10, json!([]), Some(4));
    // Deliver a valid sample whose lease ends shortly, without a later report or event.
    picked_up.received = Instant::now() - MAX_AGE + Duration::from_millis(700);
    picked_up.nearby_objects = Some(NearbyObjects { npcs: None, drops: Some(Vec::new()) });
    app.live_measurements.record(1, picked_up);
    let cleared = frame(&mut actors, 650).await;
    assert_eq!(cleared[0]["nearby_objects"]["drops"], json!([]));
    assert!(cleared[0]["nearby_objects"].get("npcs").is_none());

    assert!(tokio::time::timeout(Duration::from_millis(100), compact_socket.next()).await.is_err());
    assert_eq!(frame(&mut actors, 1500).await, json!([]));
    assert_eq!(frame(&mut socket, 1500).await, json!([]));
    assert_eq!(read("/api/telemetry?focus=1").await, json!([]));
    app.live_measurements.record(1, sample(11, json!([]), Some(4)));
    assert_eq!(frame(&mut socket, 650).await[0]["values"]["hp"], 38);
    assert_eq!(frame(&mut actors, 650).await[0]["values"]["hp"], 38);
    app.db(|db| { db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?; Ok(()) }).await.unwrap();
    app.notify();
    assert_eq!(frame(&mut socket, 1500).await, json!([]));
    assert_eq!(frame(&mut actors, 1500).await, json!([]));
    assert_eq!(read("/api/telemetry").await, json!([]));
    assert_eq!(read("/api/telemetry?focus=1").await, json!([]));
    server.abort();
}
