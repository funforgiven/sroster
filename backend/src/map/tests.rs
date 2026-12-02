use crate::{auth, router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use serde_json::{Value, json};
use tower::ServiceExt;

#[tokio::test]
async fn focused_cave_map_rejects_observations_from_the_previous_floor() {
    let (temp, mut app, session) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let hash = auth::digest(&credential);
    let at = chrono::Utc::now().timestamp() - 1;
    let game_session = "d".repeat(32);
    let manifest = json!({"version":1,"tiles":[
        {"server":"Legion","id":"lower","region":32769,"bounds":{"left":0,"bottom":0,"right":192,"top":192},
         "altitude":{"min":-7.17,"max":10}},
        {"server":"Legion","id":"upper","region":32769,"bounds":{"left":0,"bottom":0,"right":192,"top":192},
         "altitude":{"min":8,"max":20}}
    ]});
    std::fs::write(temp.path().join("manifest.json"), manifest.to_string()).unwrap();
    app.terrain = Some(std::sync::Arc::new(super::terrain::Terrain::load(temp.path()).unwrap()));
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let publish = async |path: &str, payload: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {credential}")).header("content-type", "application/json")
        .body(Body::from(payload.to_string())).unwrap()).await.unwrap().status();
    let read = async |path: &str| {
        let response = api.clone().oneshot(Request::get(path).header("cookie", format!("sroster_session={session}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        let status = response.status();
        let data = to_bytes(response.into_body(), 8192).await.unwrap();
        (status, serde_json::from_slice::<Value>(&data).unwrap())
    };
    let nearby = "/api/characters/1/nearby";
    let telemetry = "/v1/telemetry/live";
    let focused = "/api/telemetry?focus=1";
    let training_map = "/api/characters/1/training/area-map?profile=Hunt&area=Upper";
    let point = |z: f64| json!({"region":32769,"x":20,"y":30,"z":z});
    let live = |sequence, z, observed_z| json!({"server":"Legion","name":"Blade","at":at,
        "game_session":game_session,"sequence":sequence,"teleport":1,"position":point(z),
        "map_observer":point(observed_z),"nearby_objects":{"npcs":[]},
        "nearby":{"region":32769,"x":20,"y":30,"monsters":[
            {"name":"Upper","region":32769,"x":20,"y":30,"z":13}
        ]}});
    assert_eq!(publish("/v1/report", json!({"version":1,"server":"Legion","name":"Blade","at":at,
        "level":114,"profile":"Hunt","game_session":game_session,"region":32769,"x":20,"y":30,"z":-10,"camp_z":-10})).await, 204);
    assert_eq!(publish("/v1/training", json!({"server":"Legion","name":"Blade","at":at,"profile":"Hunt","areas":[
        {"name":"Upper","enabled":false,"radius_based":true,"region":32769,"x":20,"y":30,"z":12,"radius":5}
    ]})).await, 204);
    let monsters = [("Lower", Some(-9.0)), ("Upper", Some(13.0)), ("Overlap", Some(8.0)), ("Unknown", None)]
        .map(|(name, z)| json!({"name":name,"region":32769,"x":20,"y":30,"z":z}));
    assert_eq!(publish("/v1/map", json!({"server":"Legion","name":"Blade","at":at,
        "layers":{"monsters":monsters}})).await, 204);
    let lower = read(nearby).await.1;
    assert_eq!(lower["cave"]["region"], 32769);
    let monsters = lower["layers"]["monsters"].as_array().unwrap();
    assert_eq!(monsters.iter().map(|row| row["name"].as_str().unwrap()).collect::<Vec<_>>(), ["Lower", "Unknown"]);
    assert_eq!(read("/api/characters/1").await.1["character"]["camp_z"], -10.0);

    let mut invalid = live(1, 12.0, -10.0);
    invalid["map_observer"]["region"] = json!(32770);
    assert_eq!(publish(telemetry, invalid).await, 400);
    assert_eq!(publish(telemetry, live(1, 12.0, -10.0)).await, 204);
    let upper = read(nearby).await.1;
    assert_eq!(upper["cave"]["floor"]["reusable_heights"], json!([10.0,20.0]));
    assert!(upper["layers"].is_null());
    let fast = read(focused).await.1;
    assert_eq!(fast[0]["position"]["z"], 12.0);
    assert_eq!(fast[0]["map_observer"]["z"], -10.0);
    assert!(read(training_map).await.1["monsters"].is_null());
    assert_eq!(publish(telemetry, live(2, 12.0, 12.0)).await, 204);
    assert_eq!(read(focused).await.1[0]["map_observer"]["z"], 12.0);
    assert_eq!(read(training_map).await.1["monsters"]["nearby"], 1);
    assert_eq!(publish(telemetry, live(3, 9.0, 12.0)).await, 204);
    assert!(read(nearby).await.1["cave"]["floor"]["bounds"].is_null());

    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read(nearby).await.0, 404);
    assert_eq!(read(focused).await.1, json!([]));
}

#[tokio::test]
async fn saved_training_map_counts_only_fresh_same_region_monsters_from_the_scoped_character() {
    let (_temp, app, session) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let hash = auth::digest(&credential);
    let at = chrono::Utc::now().timestamp() - 3;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let publish = async |path: &str, payload: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {credential}")).header("content-type", "application/json")
        .body(Body::from(payload.to_string())).unwrap()).await.unwrap().status();
    let read = async |profile: &str, area: &str| {
        let response = api.clone().oneshot(Request::get(format!("/api/characters/1/training/area-map?profile={profile}&area={area}"))
            .header("cookie", format!("sroster_session={session}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        let status = response.status();
        let payload: Value = serde_json::from_slice(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap();
        (status, payload)
    };
    let report = |time| json!({"version":1,"server":"Legion","name":"Blade","at":time,"level":114,"profile":"Hunt",
        "region":32775,"x":3.0,"y":6.0});
    assert_eq!(publish("/v1/report", report(at)).await, 204);
    let areas = json!([
        {"name":"Circle","enabled":false,"radius_based":true,"region":32775,"x":0,"y":0,"radius":5,"pick_radius":8},
        {"name":"Other","enabled":false,"radius_based":true,"region":32776,"x":0,"y":0,"radius":40},
        {"name":"Unknown","enabled":false,"region":32775,"x":0,"y":0,"radius":20},
        {"name":"Unset","enabled":false},
    ]);
    assert_eq!(publish("/v1/training", json!({"server":"Legion","name":"Blade","at":at,"profile":"Hunt","areas":areas})).await, 204);
    let layers = json!({"monsters":[
        {"name":"Wolf","level":31,"region":32775,"x":3,"y":4,"npc_id":"private-fixture"},
        {"name":"Wolf","level":31,"region":32775,"x":6,"y":0},
        {"name":"Wolf","level":31,"region":32776,"x":0,"y":0},
        {"name":"Bear","region":32775,"x":0,"y":0},
    ]});
    assert_eq!(publish("/v1/map", json!({"server":"Legion","name":"Blade","at":at,"layers":layers})).await, 204);
    let (status, preview) = read("Hunt", "Circle").await;
    assert_eq!(status, 200);
    assert_eq!(preview["center"], json!({"region":32775,"x":0.0,"y":0.0}));
    assert_eq!(preview["pick_radius"], 8.0);
    assert_eq!(preview["live"]["x"], 3.0);
    assert_eq!(preview["live_on_map"], true);
    assert_eq!(preview["monsters"]["nearby"], 3);
    assert_eq!(preview["monsters"]["unknown_floor"], 0);
    assert_eq!(preview["monsters"]["in_radius"], 2);
    assert_eq!(preview["monsters"]["species"][0], json!({"name":"Wolf","level":31,"nearby":2,"in_radius":1}));
    assert_eq!(preview["monsters"]["species"][1]["level"], Value::Null);
    assert_eq!(preview["monsters"]["sightings"][0]["in_radius"], true);
    assert!(!preview.to_string().contains("private-fixture"));

    assert!(read("Hunt", "Other").await.1["monsters"].is_null());
    assert!(read("Hunt", "Unknown").await.1["monsters"]["in_radius"].is_null());
    assert!(read("Hunt", "Unset").await.1["center"].is_null());
    assert_eq!(read("Wrong", "Circle").await.0, 404);
    assert_eq!(read("Hunt", "Missing").await.0, 404);
    assert_eq!(publish("/v1/report", report(at + 1)).await, 204);
    assert!(read("Hunt", "Circle").await.1["monsters"].is_null());
    let close_species = json!({"monsters":[
        {"name":"Wolf","model":30,"level":31,"region":32775,"x":3,"y":4},
        {"name":"Renamed Wolf","model":30,"level":31,"region":32775,"x":12,"y":12},
        {"name":"Wolf","model":45,"level":31,"region":32775,"x":0,"y":0},
        {"name":"Wolf","level":31,"region":32775,"x":0,"y":0}
    ]});
    assert_eq!(publish("/v1/map", json!({"server":"Legion","name":"Blade","at":at+1,"layers":close_species})).await, 204);
    let next = read("Hunt", "Circle").await.1;
    let species = next["monsters"]["species"].as_array().unwrap();
    assert_eq!(species.len(), 3);
    assert_eq!(species[0], json!({"name":"Wolf","model":30,"level":31,"nearby":2,"in_radius":1}));
    assert!(species.contains(&json!({"name":"Wolf","model":45,"level":31,"nearby":1,"in_radius":1})));
    assert!(species.contains(&json!({"name":"Wolf","level":31,"nearby":1,"in_radius":1})));
    assert_eq!(next["monsters"]["sightings"][1]["name"], "Renamed Wolf");
    assert_eq!(publish("/v1/report", report(at + 2)).await, 204);
    assert_eq!(publish("/v1/map", json!({"server":"Legion","name":"Blade","at":at+2,"layers":{"monsters":[]}})).await, 204);
    assert_eq!(read("Hunt", "Circle").await.1["monsters"]["nearby"], 0);
    app.db(|db| {
        db.execute("UPDATE sroster_character SET received_at=datetime('now','-91 seconds') WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert!(read("Hunt", "Circle").await.1["live"].is_null());
    assert!(read("Hunt", "Circle").await.1["monsters"].is_null());
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read("Hunt", "Circle").await.0, 404);
}

#[tokio::test]
async fn saved_training_map_stream_uses_current_native_positions_and_sightings() {
    use futures_util::{SinkExt, StreamExt};
    use std::time::Duration;
    use tokio::net::{TcpListener, TcpStream};
    use tokio_tungstenite::{
        MaybeTlsStream, WebSocketStream, connect_async,
        tungstenite::{Message, client::IntoClientRequest},
    };

    type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
    async fn area_frame(socket: &mut Socket, view: &Value) -> Value {
        tokio::time::timeout(Duration::from_secs(4), async {
            while let Some(message) = socket.next().await {
                if let Message::Text(text) = message.unwrap() {
                    let frame: Value = serde_json::from_str(text.as_str()).unwrap();
                    if frame["type"] == "view" {
                        assert_eq!(&frame["view"], view);
                        return frame["data"].clone();
                    }
                }
            }
            panic!("Training map subscription closed");
        }).await.unwrap()
    }

    let (_temp, app, friend) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let hash = auth::digest(&credential);
    let at = chrono::Utc::now().timestamp() - 5;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let publish = async |path: &str, payload: Value| {
        let response = api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {credential}")).header("content-type", "application/json")
            .body(Body::from(payload.to_string())).unwrap()).await.unwrap();
        assert_eq!(response.status(), 204);
    };
    let read = async || {
        let response = api.clone().oneshot(Request::get("/api/characters/1/training/area-map?profile=&area=Circle")
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        let status = response.status();
        let data: Value = serde_json::from_slice(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap();
        (status, data)
    };
    let session = "a".repeat(32);
    let report = |at| json!({"version":1,"server":"Legion","name":"Blade","at":at,"level":114,"profile":"",
        "game_session":session,"game_account_id":17,"region":32775,"x":3,"y":0,"z":0});
    publish("/v1/report", report(at)).await;
    let areas = json!([{"name":"Circle","enabled":true,"radius_based":true,
        "region":32775,"x":0,"y":0,"z":0,"radius":6}]);
    publish("/v1/training", json!({"server":"Legion","name":"Blade","at":at,"profile":"","areas":areas})).await;
    publish("/v1/map", json!({"server":"Legion","name":"Blade","at":at,"layers":{
        "monsters":[{"name":"Earlier","model":12,"region":32775,"x":1,"y":0}]
    }})).await;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
    request.headers_mut().insert("origin", app.origin.parse().unwrap());
    request.headers_mut().insert("cookie", format!("sroster_session={friend}").parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    let view = json!({"topic":"training_area_map","character":1,"selection":{"profile":"","area":"Circle"}});
    socket.send(Message::Text(json!({"type":"subscribe","views":[view]}).to_string().into())).await.unwrap();
    let first = area_frame(&mut socket, &view).await;
    assert_eq!(first, read().await.1);
    assert_eq!(first["live_fast"], false);
    assert_eq!(first["monsters"]["species"][0]["name"], "Earlier");

    let live = |sequence, region, x, monsters| json!({
        "server":"Legion","name":"Blade","at":at,"game_session":session,"sequence":sequence,
        "teleport":0,"observed_at":at+sequence,"position":{"region":region,"x":x,"y":0,"z":0},
        "nearby":{"region":region,"x":x,"y":0,"monsters":monsters}
    });
    publish("/v1/telemetry/live", live(1, 32775, 4, json!([
        {"name":"Wolf","model":15,"region":32775,"x":5,"y":0,"z":0},
        {"name":"Bear","model":16,"region":32776,"x":5,"y":0,"z":0}
    ]))).await;
    let current = area_frame(&mut socket, &view).await;
    assert_eq!(current, read().await.1);
    assert_eq!(current["live_fast"], true);
    assert_eq!(current["live"]["x"], 4.0);
    assert_eq!(current["monsters"]["at"], at + 1);
    assert_eq!(current["monsters"]["nearby"], 1);
    assert_eq!(current["monsters"]["species"][0]["model"], 15);
    publish("/v1/telemetry/live", live(2, 32775, 5, json!([]))).await;
    let empty = area_frame(&mut socket, &view).await;
    assert_eq!(empty["monsters"]["nearby"], 0);
    publish("/v1/telemetry/live", live(3, 32776, 5, json!([]))).await;
    let elsewhere = area_frame(&mut socket, &view).await;
    assert_eq!(elsewhere["live_on_map"], false);
    assert!(elsewhere["monsters"].is_null());
    publish("/v1/report", report(at + 4)).await;
    let next = area_frame(&mut socket, &view).await;
    assert_eq!(next["live_fast"], false);
    assert_eq!(next["live"]["x"], 3.0);
    assert!(next["monsters"].is_null());
    publish("/v1/map", json!({"server":"Legion","name":"Blade","at":at+4,"layers":{
        "monsters":[{"name":"Last nearby monster","model":12,"region":32775,"x":1,"y":0}]
    }})).await;
    assert_eq!(area_frame(&mut socket, &view).await["monsters"]["nearby"], 1);
    publish("/v1/events", json!({"server":"Legion","name":"Blade","at":at+4,"events":[
        {"id":uuid::Uuid::new_v4(),"at":at+5,"kind":"game_disconnect","disconnect_session":session}
    ]})).await;
    let disconnected = area_frame(&mut socket, &view).await;
    assert_eq!(disconnected, read().await.1);
    assert!(disconnected["live"].is_null());
    assert_eq!(disconnected["live_on_map"], false);
    assert!(disconnected["monsters"].is_null());
    assert_eq!(disconnected["center"], first["center"]);
    assert_eq!(disconnected["radius"], first["radius"]);

    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    assert!(area_frame(&mut socket, &view).await.is_null());
    assert_eq!(read().await.0, 404);
    server.abort();
}

#[tokio::test]
async fn routes_preview_checks_visibility_and_never_queues_gameplay() {
    let (_tmp, app, reader) = fixture().await;
    let service = router(app.clone());
    let preview = async |session: &str, csrf: &str, script: &str| {
        let request = Request::post("/api/characters/1/routes/preview")
            .header("cookie", format!("sroster_session={session}"))
            .header("content-type", "application/json")
            .header("x-csrf-token", csrf)
            .body(Body::from(json!({"script":script}).to_string()))
            .unwrap();
        let reply = service.clone().oneshot(request).await.unwrap();
        let status = reply.status();
        let body: Value =
            serde_json::from_slice(&to_bytes(reply.into_body(), 8192).await.unwrap()).unwrap();
        (status, body)
    };
    let mixed = "\u{feff}walk,6434,1096,-32\r\nwait,1000\r\nwalk,168,97,988,1195,-32\nteleport,Alpha,Beta\nwalk,6444,1106,-32\nunhandled,example";
    assert_eq!(preview("", "bad", mixed).await.0, 401);
    assert_eq!(preview(&reader, "bad", mixed).await.0, 403);
    app.db(|db| {
        db.execute(
            "INSERT INTO dashboard_pins(player,encoded) VALUES(2,'test')",
            [],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    let (status, result) = preview(&reader, "fixture-csrf", mixed).await;
    assert_eq!(status, 200);
    assert_eq!(result["legs"][0][1]["x"], 6434.8);
    assert_eq!(result["legs"][0][1]["y"], 1079.5);
    assert_eq!(result["legs"][1][0]["line"], 5);
    assert_eq!(result["distance"].as_f64().unwrap().round(), 17.);
    assert_eq!(result["estimated_seconds"].as_f64().unwrap().round(), 19.);
    assert_eq!(result["teleports"], 1);
    assert_eq!(result["teleport_steps"], json!([{"line":4,"source":"Alpha","destination":"Beta","fare":null}]));
    assert!(result["estimated_gold"].is_null());
    assert_eq!(result["skipped_lines"], json!([6]));
    assert!(!result.to_string().contains("unhandled"));
    for invalid in [
        "wait,50",
        "walk,NaN,0,0",
        "walk,256,97,0,0,0",
        "walk,0,0,0\nwait,-1",
        "walk,0,0,0\nteleport,a,",
        "walk,0,1e100,5",
    ] {
        assert_eq!(preview(&reader, "fixture-csrf", invalid).await.0, 400);
    }
    assert_eq!(
        preview(&reader, "fixture-csrf", &"walk,0,0,0\n".repeat(1025))
            .await
            .0,
        400
    );
    let (_, simple) = preview(
        &reader,
        "fixture-csrf",
        "walk,0,0,1\nwait,5000\nwalk,30,40,900",
    )
    .await;
    assert_eq!(simple["distance"], 50.);
    assert_eq!(simple["estimated_seconds"], 15.);
    assert_eq!(simple["estimated_gold"], 0);
    assert_eq!(simple["teleport_steps"], json!([]));
    let (_, caves) = preview(&reader, "fixture-csrf", "walk,32775,0,0,1\nwalk,-32761,30,40,0\nwalk,32776,500,600,0").await;
    assert_eq!(caves["distance"], 50.);
    assert_eq!(caves["legs"][0][1]["region"], 32775);
    assert_eq!(caves["legs"][1][0]["region"], 32776);
    app.db(|db| {
        assert!(!db.prepare("SELECT 1 FROM gameplay_commands")?.exists([])?);
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(preview(&reader, "fixture-csrf", mixed).await.0, 404);
}

#[tokio::test]
async fn waypoint_drafts_preserve_order_and_preview_training_without_mutations() {
    let (_tmp, app, friend) = fixture().await;
    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_object('region',32775,'radius',42) WHERE id=1", [])?;
        db.execute("INSERT INTO dashboard_pins(player,encoded) VALUES(2,'test')", [])?;
        Ok(())
    }).await.unwrap();
    let service = router(app.clone());
    let send = async |body: Value, csrf: &str| {
        let reply = service.clone().oneshot(Request::post("/api/characters/1/routes/draft")
            .header("cookie", format!("sroster_session={friend}"))
            .header("content-type", "application/json")
            .header("x-csrf-token", csrf).body(Body::from(body.to_string())).unwrap()).await.unwrap();
        let status = reply.status();
        let result: Value = serde_json::from_slice(&to_bytes(reply.into_body(), 16_000).await.unwrap()).unwrap();
        (status, result)
    };
    let mut draft = json!({"region":32775,"training":{"radius":null},"points":[
        {"x":0,"y":0,"z":0},{"x":30,"y":40,"z":1},{"x":60,"y":80,"z":9},
    ]});
    assert_eq!(send(draft.clone(),"wrong").await.0,403);
    let (status, result) = send(draft.clone(),"fixture-csrf").await;
    assert_eq!(status,200);
    assert_eq!(result["script"], "walk,32775,0,0,0\nwalk,32775,30,40,1\nwalk,32775,60,80,9");
    assert_eq!(result["preview"]["distance"], 100.0);
    assert_eq!(result["preview"]["training"], json!({"x":60.0,"y":80.0,"radius":42.0}));
    draft["points"].as_array_mut().unwrap().reverse();
    draft["training"]["radius"] = json!(0);
    let reverse = send(draft.clone(),"fixture-csrf").await.1;
    assert_eq!(reverse["script"], "walk,32775,60,80,9\nwalk,32775,30,40,1\nwalk,32775,0,0,0");
    assert_eq!(reverse["preview"]["training"], json!({"x":0.0,"y":0.0,"radius":0.0}));
    draft["training"]["radius"] = json!(1001);
    assert_eq!(send(draft.clone(),"fixture-csrf").await.0,400);
    draft["training"] = Value::Null;
    draft["region"] = json!(25000);
    assert_eq!(send(draft.clone(),"fixture-csrf").await.0,409);
    draft["region"] = json!(32775);
    app.db(|db| {
        assert!(!db.prepare("SELECT 1 FROM gameplay_commands")?.exists([])?);
        assert!(!db.prepare("SELECT 1 FROM native_route_requests")?.exists([])?);
        assert!(!db.prepare("SELECT 1 FROM saved_route_scripts")?.exists([])?);
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(send(draft,"fixture-csrf").await.0,404);
}

#[tokio::test]
async fn monster_area_catalog_uses_native_models_and_only_visible_same_owner_server_locations() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let second_token = format!("sroster_{}", auth::random());
    let second_hash = auth::digest(&second_token);
    let owner = auth::random();
    let session_hash = auth::digest(&owner);
    let at = chrono::Utc::now().timestamp() - 5;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1,latest='{\"region\":32775,\"zone\":\"Fixture cave\"}'", [at])?;
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [session_hash])?;
        db.execute("INSERT INTO sroster_installation(id,name,credential_digest,created_at,owner_id)
            VALUES(2,'Other PC',?1,CURRENT_TIMESTAMP,2)", [second_hash])?;
        db.execute("INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES(2,'Bard','Legion',1,1,CURRENT_TIMESTAMP,?1,'{}','[]'),
                  (3,'Wizard','Other realm',1,1,CURRENT_TIMESTAMP,?1,'{}','[]'),
                  (4,'Other owner','Legion',2,2,CURRENT_TIMESTAMP,?1,'{}','[]')", [at+2])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let marker = |model, x, z| json!({"name":"Wolf","model":model,"level":31,"region":32775,"x":x,"y":9.0,"z":z});
    let publish = async |token: &str, name: &str, server: &str, at, layers: Value| {
        api.clone().oneshot(Request::post("/v1/map").header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json").body(Body::from(json!({"server":server,"name":name,"at":at,"layers":layers}).to_string())).unwrap())
            .await.unwrap().status()
    };
    let path = "/api/characters/1/training/monster-areas";
    let read = async |session: &str, query: &str| {
        let res = api.clone().oneshot(Request::get(format!("{path}{query}"))
            .header("cookie", format!("sroster_session={session}")).body(Body::empty()).unwrap()).await.unwrap();
        let status = res.status();
        let data: Value = serde_json::from_slice(&to_bytes(res.into_body(), 24_000).await.unwrap()).unwrap();
        (status, data)
    };

    assert_eq!(publish(&token,"Blade","Legion",at,json!({"monsters":[{"name":"Old wolf","region":32775,"x":3,"y":4,"level":31}]})).await, 204);
    assert_eq!(read(&friend,"?level=31").await.1["status"], "unavailable");
    app.db(move |db| { db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at+1])?; Ok(()) }).await.unwrap();
    assert_eq!(publish(&token,"Blade","Legion",at+1,json!({"monster_models":true,"monsters":[]})).await, 204);
    let empty = read(&friend,"?level=31").await.1;
    assert_eq!(empty["status"], "ready");
    assert_eq!(empty["monsters"], json!([]));
    app.db(move |db| { db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at+2])?; Ok(()) }).await.unwrap();
    let layers = |rows| json!({"monster_models":true,"monsters":rows});
    assert_eq!(publish(&token,"Blade","Legion",at+2,layers(json!([
        marker(1933,-1.0,Some(-7.0)),marker(1933,-15.0,Some(-8.0)),marker(1933,1.0,None),marker(1934,3.0,None)
    ]))).await, 204);
    assert_eq!(publish(&token,"Blade","Legion",at+2,layers(json!([marker(1933,700.0,None)]))).await, 204);
    assert_eq!(publish(&token,"Bard","Legion",at+2,layers(json!([marker(1933,80.0,None)]))).await, 204);
    assert_eq!(publish(&token,"Wizard","Other realm",at+2,layers(json!([marker(1933,160.0,None)]))).await, 204);
    assert_eq!(publish(&second_token,"Other owner","Legion",at+2,layers(json!([marker(1933,240.0,None)]))).await, 204);

    let visible = read(&friend,"?level=31&model=1933").await.1;
    assert_eq!(visible["monsters"], json!([{"model":1933,"name":"Wolf","area_count":3},{"model":1934,"name":"Wolf","area_count":1}]));
    let mut locations = visible["areas"].clone();
    for row in locations.as_array_mut().unwrap() {
        assert!(row.as_object_mut().unwrap().remove("sighting_id").unwrap().is_string());
    }
    assert_eq!(locations, json!([
        {"region":32775,"x":-15.0,"y":9.0,"z":-8.0,"floor":null,"zone":"Fixture cave","seen_at":at+2},
        {"region":32775,"x":-1.0,"y":9.0,"z":-7.0,"floor":null,"zone":"Fixture cave","seen_at":at+2},
        {"region":32775,"x":1.0,"y":9.0,"z":null,"floor":null,"zone":"Fixture cave","seen_at":at+2}
    ]));
    assert_eq!(read(&owner,"?level=31&model=1933").await.1["monsters"][0]["area_count"], 4);
    let remaining = read(&owner,"?level=31&model=1933&offset=1").await.1;
    assert_eq!(remaining["areas"].as_array().unwrap().len(), 3);
    assert_eq!(remaining["previous_offset"], 0);
    assert!(remaining["next_offset"].is_null());
    assert_eq!(read(&owner,"?level=30").await.1["monsters"], json!([]));
    assert_eq!(read(&owner,"?level=31&model=800").await.1["areas"], json!([]));
    assert_eq!(read(&owner,"?level=0").await.0, 400);
    assert_eq!(read(&owner,"?level=31&model=0").await.0, 400);
    app.db(move |db| {
        db.execute("INSERT INTO sroster_friendgrant(access,character_id,grantee_id) VALUES('read',2,2)", [])?;
        Ok(())
    }).await.unwrap();
    let shared = read(&friend,"?level=31&model=1933").await.1;
    assert_eq!(shared["monsters"][0]["area_count"], 4);
    let bard = shared["areas"].as_array().unwrap().iter().find(|area| area["x"] == 80.).unwrap();
    let bard_terrain = format!("/terrain?source=sightings&level=31&model=1933&location={}&seen_at={}&left=0&bottom=0&right=192&top=192",
        bard["sighting_id"].as_str().unwrap(), bard["seen_at"].as_i64().unwrap());
    assert_eq!(read(&friend, &bard_terrain).await.0, 200);
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE character_id=2 AND grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read(&friend, &bard_terrain).await.0, 404);
    assert_eq!(read(&owner, &bard_terrain).await.0, 200);
    app.db(|db| {
        db.execute("INSERT INTO sroster_friendgrant(access,character_id,grantee_id) VALUES('read',2,2)", [])?;
        db.execute("INSERT INTO sroster_gameaccount(id,server,number,owner_id) VALUES(7,'Legion',7,1)", [])?;
        db.execute("UPDATE sroster_character SET account_id=7 WHERE id=2", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read(&friend, &bard_terrain).await.0, 404);
    assert_eq!(read(&friend,"?level=31&model=1933").await.1["monsters"][0]["area_count"], 3);
    app.db(|db| {
        db.execute("UPDATE monster_area_sightings SET seen_at=unixepoch()-2592001 WHERE character=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read(&owner,"?level=31&model=1933").await.1["areas"], json!([]));
    app.db(|db| { db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?; Ok(()) }).await.unwrap();
    assert_eq!(read(&friend,"?level=31").await.0, 404);
}

#[tokio::test]
async fn map_frame_belongs_to_one_matching_report_and_current_grant() {
    let (_temp, app, session) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let hash = auth::digest(&credential);
    let at = chrono::Utc::now().timestamp();
    app.db(move |db| {
        db.execute(
            "UPDATE sroster_installation SET credential_digest=?1 WHERE id=1",
            [hash],
        )?;
        db.execute(
            "UPDATE sroster_character SET reported_at=?1 WHERE id=1",
            [at],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    let api = router(app.clone());
    let publish = |at, name, layers| {
        Request::post("/v1/map")
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(
                json!({"at":at,"server":"Legion","name":name,"layers":layers}).to_string(),
            ))
            .unwrap()
    };
    let read = || {
        Request::get("/api/characters/1/nearby")
            .header("cookie", format!("sroster_session={session}"))
            .body(Body::empty())
            .unwrap()
    };
    let marker = json!({"name":"Wolf","region":1,"x":3,"y":4,"debug":"private fixture"});
    let actor = json!({"name":"Visitor","region":23943,"x":8,"y":210,"estimated":true,"items":"private fixture"});
    let drop = json!({"name":"Fixture bow","region":65519,"x":8,"y":-3,"model":4188,
        "plus":0,"blue":true,"can_pick":false,"pick_id":56720,"unrecognized":"private fixture"});
    let layers = json!({"monsters":[marker],"npcs":null,"drops":[drop],"party":[],"players":[actor]});
    for request in [
        publish(at - 1, "Blade", layers.clone()),
        publish(at, "Other", layers.clone()),
    ] {
        assert_eq!(api.clone().oneshot(request).await.unwrap().status(), 409);
    }
    assert_eq!(
        api.clone()
            .oneshot(publish(at, "Blade", json!({"monsters":vec![marker;129]})))
            .await
            .unwrap()
            .status(),
        400
    );
    for key in ["players", "party", "drops"] {
        let mut oversized = json!({});
        oversized[key] = json!(vec![actor.clone();129]);
        assert_eq!(api.clone().oneshot(publish(at, "Blade", oversized)).await.unwrap().status(), 400);
    }
    let mut outside = actor.clone();
    outside["region"] = json!(65519);
    for invalid in [json!({"players":[outside]}), json!({"party":[actor]})] {
        assert_eq!(api.clone().oneshot(publish(at, "Blade", invalid)).await.unwrap().status(), 400);
    }
    assert_eq!(
        api.clone()
            .oneshot(publish(at, "Blade", layers))
            .await
            .unwrap()
            .status(),
        204
    );
    assert_eq!(
        api.clone()
            .oneshot(publish(at, "Blade", json!({"monsters":[]})))
            .await
            .unwrap()
            .status(),
        204
    );
    let reply = api.clone().oneshot(read()).await.unwrap();
    let frame: Value =
        serde_json::from_slice(&to_bytes(reply.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(frame["layers"]["monsters"][0]["name"], "Wolf");
    assert!(!frame.to_string().contains("private fixture"));
    assert_eq!(frame["layers"]["drops"], json!([{
        "name":"Fixture bow","region":65519,"x":8.0,"y":-3.0,"model":4188,"plus":0,
        "blue":true,"can_pick":false
    }]));
    assert!(frame["layers"]["npcs"].is_null());
    assert_eq!(frame["layers"]["party"], json!([]));
    assert_eq!(frame["layers"]["players"],
        json!([{"name":"Visitor","region":23943,"x":8.0,"y":210.0,"estimated":true}]));
    app.db(|db| {
        db.execute("UPDATE sroster_character SET received_at=datetime('now','-91 seconds') WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    let reply = api.clone().oneshot(read()).await.unwrap();
    let frame: Value = serde_json::from_slice(&to_bytes(reply.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(frame, json!({"at":null,"layers":null}));
    app.db(|db| {
        db.execute("UPDATE sroster_character SET received_at=CURRENT_TIMESTAMP,reported_at=reported_at+1", [])?;
        Ok(())
    })
    .await
    .unwrap();
    let reply = api.clone().oneshot(read()).await.unwrap();
    let frame: Value =
        serde_json::from_slice(&to_bytes(reply.into_body(), 4096).await.unwrap()).unwrap();
    assert!(frame["layers"].is_null());
    let legacy = json!({"monsters":[],"npcs":null,"drops":null});
    assert_eq!(api.clone().oneshot(publish(at + 1, "Blade", legacy)).await.unwrap().status(), 204);
    let reply = api.clone().oneshot(read()).await.unwrap();
    let frame: Value = serde_json::from_slice(&to_bytes(reply.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(frame["layers"]["monsters"], json!([]));
    assert!(frame["layers"]["party"].is_null());
    assert!(frame["layers"]["players"].is_null());
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(api.oneshot(read()).await.unwrap().status(), 404);
}

#[tokio::test]
async fn personal_map_layers_merge_independent_changes_and_require_an_unlocked_writer() {
    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let owner_hash = auth::digest(&owner);
    app.db(move |db| {
        db.execute(
            "INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)",
            [owner_hash],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    let api = router(app.clone());
    let get = async |session: &str| {
        let reply = api
            .clone()
            .oneshot(
                Request::get("/api/map/preferences")
                    .header("cookie", format!("sroster_session={session}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = reply.status();
        let body: Value =
            serde_json::from_slice(&to_bytes(reply.into_body(), 4096).await.unwrap()).unwrap();
        (status, body)
    };
    let set = async |layer: &str, visible: bool, csrf: &str| {
        api.clone()
            .oneshot(
                Request::put(format!("/api/map/preferences/{layer}"))
                    .header("cookie", format!("sroster_session={friend}"))
                    .header("x-csrf-token", csrf)
                    .header("content-type", "application/json")
                    .body(Body::from(json!({"visible":visible}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap()
            .status()
    };
    let set_idle = async |minutes: u8, csrf: &str| {
        api.clone().oneshot(
            Request::put("/api/map/preferences/idle")
                .header("cookie", format!("sroster_session={friend}"))
                .header("x-csrf-token", csrf)
                .header("content-type", "application/json")
                .body(Body::from(json!({"minutes":minutes}).to_string())).unwrap(),
        ).await.unwrap().status()
    };
    assert_eq!(get("").await.0, 401);
    assert_eq!(get(&friend).await.1["hidden"], json!([]));
    assert_eq!(get(&friend).await.1["idle"], json!({"minutes":15,"choices":[5,15,30,60]}));
    assert_eq!(set_idle(5, "bad").await, 403);
    assert_eq!(set_idle(0, "fixture-csrf").await, 400);
    assert_eq!(set("monsters", false, "bad").await, 403);
    assert_eq!(set("unknown", false, "fixture-csrf").await, 400);
    let (a, b, idle) = tokio::join!(
        set("monsters", false, "fixture-csrf"),
        set("names", false, "fixture-csrf"),
        set_idle(5, "fixture-csrf"),
    );
    assert_eq!(a, 200);
    assert_eq!(b, 200);
    assert_eq!(idle, 200);
    assert_eq!(set("names", false, "fixture-csrf").await, 200);
    assert_eq!(get(&friend).await.1["hidden"], json!(["monsters", "names"]));
    assert_eq!(get(&friend).await.1["idle"]["minutes"], 5);
    assert_eq!(get(&owner).await.1["idle"]["minutes"], 15);
    assert_eq!(get(&owner).await.1["hidden"], json!([]));
    assert_eq!(set("monsters", true, "fixture-csrf").await, 200);
    assert_eq!(set("players", false, "fixture-csrf").await, 200);
    assert_eq!(set("party", false, "fixture-csrf").await, 200);
    assert_eq!(set("players", true, "fixture-csrf").await, 200);
    assert_eq!(get(&friend).await.1["hidden"], json!(["names", "party"]));
    assert_eq!(get(&owner).await.1["hidden"], json!([]));
    app.db(|db| {
        db.execute(
            "INSERT INTO dashboard_pins(player,encoded) VALUES(2,'test')",
            [],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(get(&friend).await.0, 200);
    assert_eq!(set("names", true, "fixture-csrf").await, 423);
}

#[tokio::test]
async fn open_map_preferences_follow_committed_writes_for_the_same_player() {
    use futures_util::{SinkExt, StreamExt};
    use std::time::Duration;
    use tokio::net::TcpListener;
    use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::{Message, client::IntoClientRequest}};

    type Socket = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;

    async fn next_preferences(socket: &mut Socket) -> Value {
        while let Some(message) = socket.next().await {
            if let Message::Text(message) = message.unwrap() {
                let frame: Value = serde_json::from_str(message.as_str()).unwrap();
                if frame["type"] == "view" {
                    assert_eq!(frame["view"], json!({"topic":"map_preferences"}));
                    return frame["data"].clone();
                }
            }
        }
        panic!("map preference subscription ended before an update");
    }

    let (_tmp, app, reader) = fixture().await;
    let writer = auth::random();
    let other = auth::random();
    let digests = [auth::digest(&writer), auth::digest(&other)];
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,2,'fixture-csrf',unixepoch()+600),
            (?2,1,'fixture-csrf',unixepoch()+600)", digests)?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let open = async |session: &str| {
        let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
        request.headers_mut().insert("origin", app.origin.parse().unwrap());
        request.headers_mut().insert("cookie", format!("sroster_session={session}").parse().unwrap());
        let (mut socket, _) = connect_async(request).await.unwrap();
        socket.send(Message::Text(json!({"type":"subscribe","views":[{"topic":"map_preferences"}]})
            .to_string().into())).await.unwrap();
        socket
    };
    let call = async |session: &str, change: Option<(&str, Value)>| {
        let (method, path, body) = match change {
            Some((field, value)) => ("PUT", format!("/api/map/preferences/{field}"), Body::from(value.to_string())),
            None => ("GET", "/api/map/preferences".into(), Body::empty()),
        };
        let response = api.clone().oneshot(Request::builder().method(method).uri(path)
            .header("cookie", format!("sroster_session={session}"))
            .header("content-type", "application/json").header("x-csrf-token", "fixture-csrf")
            .body(body).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        let data = to_bytes(response.into_body(), 4096).await.unwrap();
        serde_json::from_slice::<Value>(&data).unwrap()
    };
    let expect = async |socket: &mut Socket, session: &str| {
        let projection = tokio::time::timeout(Duration::from_secs(2), next_preferences(socket)).await.unwrap();
        assert_eq!(projection, call(session, None).await);
        projection
    };

    let mut watch = open(&reader).await;
    let mut unrelated = open(&other).await;
    let defaults = expect(&mut unrelated, &other).await;
    assert_eq!(expect(&mut watch, &reader).await, defaults);

    let layers = call(&writer, Some(("monsters", json!({"visible":false})))).await;
    assert_eq!(layers["hidden"], json!(["monsters"]));
    assert_eq!(expect(&mut watch, &reader).await, layers);
    let events = call(&writer, Some(("events", json!({"visible":true,"hours":6})))).await;
    assert_eq!(events["events"]["hours"], 6);
    assert_eq!(events["events"]["visible"], true);
    assert_eq!(events["hidden"], layers["hidden"]);
    assert_eq!(expect(&mut watch, &reader).await, events);
    let idle = call(&writer, Some(("idle", json!({"minutes":5})))).await;
    assert_eq!(idle["idle"]["minutes"], 5);
    assert_eq!(idle["events"], events["events"]);
    assert_eq!(expect(&mut watch, &reader).await, idle);

    assert_eq!(call(&writer, Some(("idle", json!({"minutes":5})))).await, idle);
    assert!(tokio::time::timeout(Duration::from_millis(150), next_preferences(&mut watch)).await.is_err());
    assert!(tokio::time::timeout(Duration::from_millis(150), next_preferences(&mut unrelated)).await.is_err());
    assert_eq!(call(&other, None).await, defaults);

    drop(watch);
    let latest = call(&writer, Some(("monsters", json!({"visible":true})))).await;
    assert_eq!(latest["hidden"], json!([]));
    let mut resumed = open(&reader).await;
    assert_eq!(expect(&mut resumed, &reader).await, latest);
    server.abort();
}
