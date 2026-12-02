use crate::{auth, db::App, router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::Request};
use rusqlite::params;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

async fn read(app: &App, session: &str, path: &str) -> (u16, Value) {
    let response = router(app.clone()).oneshot(Request::get(path)
        .header("cookie", format!("sroster_session={session}"))
        .body(Body::empty()).unwrap()).await.unwrap();
    let status = response.status().as_u16();
    let body = to_bytes(response.into_body(), 128_000).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

const MARKERS: &str = "/api/characters/1/map/events";

#[tokio::test]
async fn map_events_follow_the_current_cave_floor_and_recheck_reporter_grants() {
    use futures_util::{SinkExt, StreamExt};
    use std::time::Duration;
    use tokio::net::{TcpListener, TcpStream};
    use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async,
        tungstenite::{Message, client::IntoClientRequest}};

    type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
    async fn next_view(socket: &mut Socket) -> Value {
        tokio::time::timeout(Duration::from_secs(2), async {
            while let Some(Ok(message)) = socket.next().await {
                if let Message::Text(text) = message {
                    let frame: Value = serde_json::from_str(text.as_str()).unwrap();
                    if frame["type"] == "view" { return frame; }
                }
            }
            panic!("map event subscription closed");
        }).await.unwrap()
    }

    let (temp, mut app, friend) = fixture().await;
    let terrain = json!({"version":1,"tiles":[
        {"server":"Legion","id":"lower","region":32775,"bounds":{"left":0,"bottom":0,"right":192,"top":192},
         "altitude":{"min":-7.17,"max":10}},
        {"server":"Legion","id":"upper","region":32775,"bounds":{"left":0,"bottom":0,"right":192,"top":192},
         "altitude":{"min":8,"max":20}}
    ]});
    std::fs::write(temp.path().join("manifest.json"), terrain.to_string()).unwrap();
    app.terrain = Some(std::sync::Arc::new(super::super::terrain::Terrain::load(temp.path()).unwrap()));
    let token = format!("sroster_{}", auth::random());
    let digest = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 3;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        db.execute("INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES(2,'Bard','Legion',1,1,CURRENT_TIMESTAMP,?1,'{\"region\":32775}','[]')", [at])?;
        db.execute("INSERT INTO sroster_friendgrant(access,character_id,grantee_id) VALUES('read',2,2)", [])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let publish = async |path: &str, body: Value| {
        let response = api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap();
        assert_eq!(response.status(), 204);
    };
    let events = |name: &str, z: Option<f64>, label: &str| json!({
        "server":"Legion","name":name,"at":at,
        "events":[{"id":Uuid::new_v4(),"kind":"rare_drop","at":at,"label":label,
            "position":{"region":32775,"x":25,"y":40},"position_zone":label,"position_z":z}]
    });
    let session = "a".repeat(32);
    publish("/v1/report", json!({"version":1,"at":at,"server":"Legion","name":"Blade","level":114,
        "game_session":session,"region":32775,"x":20,"y":40,"z":-10})).await;
    let live = |sequence, height| json!({"server":"Legion","name":"Blade","at":at,
        "game_session":session,"sequence":sequence,"teleport":1,
        "position":{"region":32775,"x":20,"y":40,"z":height}});
    publish("/v1/telemetry/live", live(1, -10.0)).await;
    publish("/v1/events", events("Bard", Some(12.0), "Bard's floor")).await;
    publish("/v1/events", events("Bard", Some(9.0), "Ambiguous floor")).await;
    publish("/v1/events", events("Bard", None, "Unknown floor")).await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
    request.headers_mut().insert("origin", app.origin.parse().unwrap());
    request.headers_mut().insert("cookie", format!("sroster_session={friend}").parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    let first = socket.next().await.unwrap().unwrap();
    let roster: Value = serde_json::from_str(first.to_text().unwrap()).unwrap();
    assert!(roster["view_topics"].as_array().unwrap().contains(&json!("map_events")));
    let topic = json!({"topic":"map_events","character":1,"filter":{"hours":1,"deaths":false,"rares":true,"equipment":false}});
    socket.send(Message::Text(json!({"type":"subscribe","views":[topic]}).to_string().into())).await.unwrap();
    let initial = next_view(&mut socket).await;
    assert_eq!(initial["view"], topic);
    assert_eq!(initial["data"]["region"], 32775);
    assert!(initial["data"]["floor_calibrated"] == true);
    assert_eq!(initial["data"]["markers"], json!([]));

    let drop = events("Blade", Some(-10.0), "Blade's floor");
    publish("/v1/events", drop.clone()).await;
    let pinned = next_view(&mut socket).await;
    assert_eq!(pinned["data"]["markers"][0]["zone"], "Blade's floor");
    assert_eq!(pinned["data"]["markers"][0]["z"], -10.0);
    publish("/v1/events", drop).await;
    publish("/v1/telemetry/live", live(2, -9.0)).await;
    assert!(tokio::time::timeout(Duration::from_millis(150), socket.next()).await.is_err());

    publish("/v1/telemetry/live", live(3, 12.0)).await;
    let moved = next_view(&mut socket).await;
    let (status, http) = read(&app,&friend,&format!("{MARKERS}?deaths=false&equipment=false")).await;
    assert_eq!(status, 200);
    assert_eq!(http["region"], 32775);
    assert_eq!(http["height_range"], json!([10.0, 20.0]));
    assert_eq!(moved["data"]["markers"], http["markers"]);
    assert_eq!(http["markers"].as_array().unwrap().len(), 1);
    assert_eq!(http["markers"][0]["zone"], "Bard's floor");
    assert_eq!(http["markers"][0]["x"].as_f64(), Some(25.0));
    publish("/v1/telemetry/live", live(4, 9.0)).await;
    let ambiguous = next_view(&mut socket).await;
    assert!(ambiguous["data"]["height_range"].is_null());
    assert_eq!(ambiguous["data"]["markers"], json!([]));
    publish("/v1/telemetry/live", live(5, 12.0)).await;
    assert_eq!(next_view(&mut socket).await["data"]["markers"].as_array().unwrap().len(), 1);

    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE character_id=2", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    let revoked = next_view(&mut socket).await;
    assert_eq!(revoked["data"]["region"], 32775);
    assert_eq!(revoked["data"]["markers"], json!([]));
    server.abort();
}

#[tokio::test]
async fn event_positions_keep_the_original_point_and_current_viewer_scope() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let digest = auth::digest(&token);
    let now = chrono::Utc::now().timestamp();
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1",[digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1,latest=json_object('region',12) WHERE id=1",[now])?;
        db.execute("INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples) VALUES
            (2,'Bard','Legion',1,1,CURRENT_TIMESTAMP,?1,'{\"region\":13}','[]'),
            (3,'Cleric','Legion',1,1,CURRENT_TIMESTAMP,?1,'{\"region\":12}','[]'),
            (4,'Blade','Another server',1,1,CURRENT_TIMESTAMP,?1,'{\"region\":12}','[]')", [now])?;
        db.execute_batch("INSERT INTO sroster_friendgrant(access,character_id,grantee_id) VALUES('read',2,2),('read',4,2);
            INSERT INTO sroster_gameaccount(id,server,number,owner_id) VALUES(10,'Legion',15,1);")?;
        Ok(())
    }).await.unwrap();
    let service = router(app.clone());
    let publish = async |name: &str, server: &str, events: Vec<Value>| {
        service.clone().oneshot(Request::post("/v1/events")
            .header("authorization",format!("Bearer {token}")).header("content-type","application/json")
            .body(Body::from(json!({"name":name,"server":server,"at":now,"events":events}).to_string()))
            .unwrap()).await.unwrap().status()
    };
    let event = |kind:&str, time:i64, region:u16, x:f64| json!({
        "id":Uuid::new_v4(),"kind":kind,"at":time,"position":{"region":region,"x":x,"y":40},
    });
    let mut death = event("death",now-10,12,22.5);
    death["position_zone"] = json!("Original cave");
    death["position_z"] = json!(-5.5);
    let mut retry = death.clone();
    retry["position"]["x"] = json!(999);
    retry["position_zone"] = json!("Wrong cave");
    retry["position_z"] = json!(12.25);
    assert_eq!(publish("Blade","Legion",vec![death,event("drop",now-3610,12,32.0),
        event("drop",now-10,14,31.0)]).await,204);
    assert_eq!(publish("Blade","Legion",vec![retry]).await,204);
    assert_eq!(publish("Bard","Legion",vec![event("rare_drop",now-12,12,17.0)]).await,204);
    assert_eq!(publish("Cleric","Legion",vec![event("death",now-12,12,900.0)]).await,204);
    assert_eq!(publish("Blade","Another server",vec![event("death",now-12,12,901.0)]).await,204);
    assert_eq!(publish("Blade","Legion",vec![event("attack",now-12,12,77.0)]).await,400);
    assert_eq!(publish("Blade","Legion",vec![event("death",now-12,12,1_000_001.0)]).await,400);
    let legacy = json!({"id":Uuid::new_v4(),"kind":"death","at":now-12});
    assert_eq!(publish("Blade","Legion",vec![legacy.clone()]).await,204);
    let mut unbound_height = legacy.clone();
    unbound_height["position_z"] = json!(0);
    assert_eq!(publish("Blade","Legion",vec![unbound_height]).await,400);
    let mut bad_height = event("death",now-12,12,21.0);
    bad_height["position_z"] = json!(1_000_001);
    assert_eq!(publish("Blade","Legion",vec![bad_height]).await,400);
    let mut missing_position = legacy;
    missing_position["position_zone"] = json!("No point");
    assert_eq!(publish("Blade","Legion",vec![missing_position]).await,400);
    let mut bad_zone = event("death",now-12,12,21.0);
    bad_zone["position_zone"] = json!("Bad\nzone");
    assert_eq!(publish("Blade","Legion",vec![bad_zone]).await,400);

    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.zone','Later live name') WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();

    assert_eq!(read(&app,"",MARKERS).await.0,401);
    assert_eq!(read(&app,&friend,"/api/characters/3/map/events").await.0,404);
    assert_eq!(read(&app,&friend,&format!("{MARKERS}?hours=2")).await.0,400);
    let initial = read(&app,&friend,MARKERS).await.1;
    assert_eq!((initial["server"].as_str(),initial["region"].as_u64()),(Some("Legion"),Some(12)));
    assert_eq!(initial["markers"].as_array().unwrap().len(),2);
    assert_eq!(initial["markers"][0]["x"],22.5);
    assert_eq!(initial["markers"][0]["region"],12);
    assert_eq!(initial["markers"][0]["zone"],"Original cave");
    assert_eq!(initial["markers"][0]["z"],-5.5);
    assert_eq!(initial["markers"][1]["character"],"Bard");
    assert_eq!(initial["markers"][1]["x"],17.0);
    assert!(initial["markers"][1]["zone"].is_null());
    assert!(initial["markers"][1]["z"].is_null());
    assert!(initial["markers"][1]["account"].is_null());
    let equipment = read(&app,&friend,&format!("{MARKERS}?hours=6&deaths=false&rares=false")).await.1;
    assert_eq!(equipment["markers"].as_array().unwrap().len(),1);
    assert_eq!(equipment["markers"][0]["kind"],"drop");

    app.db(move |db| {
        db.execute("UPDATE sroster_character SET account_id=10 WHERE id=2", [])?;
        db.execute("INSERT INTO character_events(character,event_key,at,kind) VALUES(1,'expired-map',?1,'death')", [now-86401])?;
        db.execute("INSERT INTO map_event_positions(event,installation,region,x,y) VALUES(?1,1,12,10,11)",[db.last_insert_rowid()])?;
        super::prune(db, now)?;
        assert_eq!(db.query_row("SELECT count(*) FROM character_events WHERE event_key='expired-map'",[],|r|r.get::<_,i64>(0))?,1);
        assert_eq!(db.query_row("SELECT count(*) FROM map_event_positions WHERE event IN (
            SELECT id FROM character_events WHERE event_key='expired-map')",[],|r|r.get::<_,i64>(0))?,0);
        Ok(())
    }).await.unwrap();
    assert_eq!(read(&app,&friend,MARKERS).await.1["markers"].as_array().unwrap().len(),1);
    app.db(|db| { db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?; Ok(()) }).await.unwrap();
    assert_eq!(read(&app,&friend,MARKERS).await.0,404);
}

#[tokio::test]
async fn event_markers_cross_only_verified_outdoor_boundaries() {
    let (_tmp, app, friend) = fixture().await;
    let now = chrono::Utc::now().timestamp();
    app.db(move |db| {
        db.execute("UPDATE sroster_character SET latest=json_object('region',25000,'x',6527.9,'y',1095) WHERE id=1", [])?;
        for (key, region, x, y) in [
            ("same", 25000, 6527.9, 1095.0),
            ("adjacent", 25001, 6528.0, 1095.0),
            ("wrong column", 25001, 6527.9, 1095.0),
            ("wrong row", 25001, 6528.0, 1152.0),
            ("distant", 25002, 6720.0, 1095.0),
            ("cave", 32775, 6528.0, 1095.0),
        ] {
            db.execute("INSERT INTO character_events(character,event_key,at,kind,label) VALUES(1,?1,?2,'death',?1)",
                params![key,now])?;
            db.execute("INSERT INTO map_event_positions(event,installation,region,x,y) VALUES(?1,1,?2,?3,?4)",
                params![db.last_insert_rowid(),region,x,y])?;
        }
        Ok(())
    }).await.unwrap();
    let (status, result) = read(&app, &friend, MARKERS).await;
    assert_eq!(status, 200);
    assert_eq!(result["region"], 25000);
    let markers = result["markers"].as_array().unwrap();
    assert_eq!(markers.len(), 2);
    assert_eq!(markers[0]["label"], "adjacent");
    assert_eq!(markers[0]["region"], 25001);
    assert_eq!(markers[1]["label"], "same");

    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_object('region',25000) WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    let (_, result) = read(&app, &friend, MARKERS).await;
    let markers = result["markers"].as_array().unwrap();
    assert_eq!(markers.len(), 1);
    assert_eq!(markers[0]["label"], "same");
}

#[tokio::test]
async fn event_filters_are_personal_and_independent() {
    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let hash = auth::digest(&owner);
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", params![hash])?;
        Ok(())
    }).await.unwrap();
    let initial = read(&app,&friend,"/api/map/preferences").await.1;
    assert_eq!(initial["events"],json!({"visible":false,"hours":1,"deaths":true,"rares":true,"equipment":true}));
    let put = async |change: Value, csrf: &str| router(app.clone()).oneshot(Request::put("/api/map/preferences/events")
        .header("cookie",format!("sroster_session={friend}")).header("content-type","application/json").header("x-csrf-token",csrf)
        .body(Body::from(change.to_string())).unwrap()).await.unwrap().status();
    assert_eq!(put(json!({"hours":1}),"incorrect").await,403);
    assert_eq!(put(json!({"hours":2}),"fixture-csrf").await,400);
    assert_eq!(put(json!({}),"fixture-csrf").await,400);
    let (a,b) = tokio::join!(put(json!({"visible":true,"hours":12}),"fixture-csrf"),put(json!({"deaths":false}),"fixture-csrf"));
    assert_eq!((a.as_u16(),b.as_u16()),(200,200));
    assert_eq!(read(&app,&friend,"/api/map/preferences").await.1["events"],
        json!({"visible":true,"hours":12,"deaths":false,"rares":true,"equipment":true}));
    assert_eq!(read(&app,&owner,"/api/map/preferences").await.1,initial);
    app.db(|db| { db.execute("INSERT INTO dashboard_pins(player,encoded) VALUES(2,'test')", [])?; Ok(()) }).await.unwrap();
    assert_eq!(put(json!({"equipment":false}),"fixture-csrf").await,423);
}
