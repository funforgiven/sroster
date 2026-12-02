use crate::{auth, router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use rusqlite::params;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

#[tokio::test]
async fn native_disconnect_withdraws_the_focused_and_group_radar_views_and_the_sample_claim() {
    use futures_util::{SinkExt, StreamExt};
    use std::time::Duration;
    use tokio::net::{TcpListener, TcpStream};
    use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async,
        tungstenite::{Message, client::IntoClientRequest}};

    async fn views(socket: &mut WebSocketStream<MaybeTlsStream<TcpStream>>) -> (Value, Value) {
        tokio::time::timeout(Duration::from_secs(3), async {
            let (mut nearby, mut radar) = (None, None);
            while let Some(message) = socket.next().await {
                let Message::Text(text) = message.unwrap() else { continue; };
                let frame: Value = serde_json::from_str(text.as_str()).unwrap();
                match frame["view"]["topic"].as_str() {
                    Some("nearby") => nearby = Some(frame["data"].clone()),
                    Some("radar") => radar = Some(frame["data"].clone()),
                    _ => continue,
                }
                if nearby.is_some() && radar.is_some() {
                    return (nearby.unwrap(), radar.unwrap());
                }
            }
            panic!("Map subscriptions closed");
        }).await.unwrap()
    }

    let (_temp, app, viewer) = fixture().await;
    let group = Uuid::new_v4();
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let at = chrono::Utc::now().timestamp() - 8;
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
        let status = response.status().as_u16();
        let data = to_bytes(response.into_body(), 16_384).await.unwrap();
        (status, serde_json::from_slice::<Value>(&data).unwrap_or(Value::Null))
    };
    let first = "a".repeat(32);
    let second = "b".repeat(32);
    let report = |name: &str, time, session: &str| json!({"version":1,"server":"Legion","name":name,"at":time,
        "level":114,"game_account_id":17,"game_session":session,"region":25000,"x":6525,"y":1095,"z":0,
        "radar_sampling":true});
    let target = |name: &str, time| json!({"server":"Legion","name":name,"at":time});
    let layers = |npc: &str| json!({"npcs":[{"name":npc,"region":25000,"x":6525,"y":1095}]});
    let regular = |name: &str, time, npc: &str| {
        let mut frame = target(name, time);
        frame["layers"] = layers(npc);
        frame
    };
    for (name, npc) in [("Blade", "Earlier NPC"), ("Scout", "Scout NPC")] {
        assert_eq!(call("/v1/report", Some(report(name, at, &first)), true).await.0, 204);
        assert_eq!(call("/v1/map", Some(regular(name, at, npc)), true).await.0, 204);
    }
    let request = "/api/characters/1/map/radar/request";
    let next = "/v1/map/radar/next";
    let result = "/v1/map/radar/result";
    let nearby = "/api/characters/1/nearby";
    let radar = format!("/api/characters/1/map/radar/{group}");
    assert_eq!(call(request, Some(json!({"group":group})), false).await.1["requested"], 2);
    let mut sample = regular("Blade", at, "Sampled NPC");
    sample["claim"] = call(next, Some(target("Blade", at)), true).await.1["claim"].clone();
    assert!(sample["claim"].is_i64());
    assert_eq!(call(result, Some(sample.clone()), true).await.0, 204);

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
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
    let (focused, combined) = views(&mut socket).await;
    assert_eq!(focused["layers"]["npcs"][0]["name"], "Sampled NPC");
    assert_eq!(combined["reporters"].as_array().unwrap().len(), 2);

    let disconnect = |anchor| json!({"server":"Legion","name":"Blade","at":anchor,"events":[
        {"id":Uuid::new_v4(),"at":at+2,"kind":"game_disconnect","disconnect_session":first}
    ]});
    assert_eq!(call("/v1/events", Some(disconnect(at)), true).await.0, 204);
    let (focused, combined) = views(&mut socket).await;
    assert_eq!(focused, call(nearby, None, false).await.1);
    assert_eq!(focused, json!({"at":null,"layers":null}));
    assert_eq!(combined, call(&radar, None, false).await.1);
    assert_eq!(combined["reporters"].as_array().unwrap().len(), 1);
    assert_eq!(combined["region"], 25000);
    assert_eq!(combined["reporters"][0]["name"], "Scout");
    assert_eq!(call(request, Some(json!({})), false).await.1["requested"], 0);
    assert_eq!(call(request, Some(json!({"group":group})), false).await.1["requested"], 1);
    assert!(call(next, Some(target("Blade", at)), true).await.1["claim"].is_null());
    assert_eq!(call(result, Some(sample.clone()), true).await.0, 409);

    assert_eq!(call("/v1/report", Some(report("Blade", at + 1, &first)), true).await.0, 204);
    assert_eq!(call("/v1/map", Some(regular("Blade", at + 1, "Delayed NPC")), true).await.0, 204);
    assert!(call(nearby, None, false).await.1["layers"].is_null());
    assert_eq!(call("/v1/report", Some(report("Blade", at + 3, &second)), true).await.0, 204);
    assert!(call(next, Some(target("Blade", at + 3)), true).await.1["claim"].is_null());
    assert_eq!(call("/v1/events", Some(disconnect(at + 3)), true).await.0, 204);
    assert_eq!(call(request, Some(json!({})), false).await.1["requested"], 1);
    let mut recovered = regular("Blade", at + 3, "Current NPC");
    recovered["claim"] = call(next, Some(target("Blade", at + 3)), true).await.1["claim"].clone();
    assert!(recovered["claim"].is_i64());
    assert_eq!(call(result, Some(recovered), true).await.0, 204);
    let (focused, combined) = views(&mut socket).await;
    assert_eq!(focused["layers"]["npcs"][0]["name"], "Current NPC");
    assert_eq!(combined["reporters"].as_array().unwrap().len(), 2);

    let third = "c".repeat(32);
    assert_eq!(call("/v1/report", Some(report("Blade", at + 4, &third)), true).await.0, 204);
    assert!(call(next, Some(target("Blade", at + 4)), true).await.1["claim"].is_null());
    assert!(call(nearby, None, false).await.1["layers"].is_null());
    server.abort();
}

#[tokio::test]
async fn stacked_cave_radar_checks_current_and_sampled_floors() {
    use futures_util::{SinkExt, StreamExt};
    use std::time::Duration;
    use tokio::net::{TcpListener, TcpStream};
    use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async,
        tungstenite::{Message, client::IntoClientRequest}};

    async fn radar_view(socket: &mut WebSocketStream<MaybeTlsStream<TcpStream>>) -> Value {
        tokio::time::timeout(Duration::from_secs(2), async {
            while let Some(Ok(Message::Text(text))) = socket.next().await {
                let frame: Value = serde_json::from_str(text.as_str()).unwrap();
                if frame["view"]["topic"] == "radar" {
                    return frame["data"].clone();
                }
            }
            panic!("radar subscription closed");
        }).await.unwrap()
    }

    let (temp, mut app, viewer) = fixture().await;
    let group = Uuid::new_v4();
    let token = format!("sroster_{}", auth::random());
    let digest = auth::digest(&token);
    let at = chrono::Utc::now().timestamp();
    let session = "a".repeat(32);
    let manifest = json!({"version":1,"tiles":[
        {"server":"Legion","id":"lower","region":32769,"bounds":{"left":0,"bottom":0,"right":192,"top":192},
         "altitude":{"min":-7.17,"max":10}},
        {"server":"Legion","id":"upper","region":32769,"bounds":{"left":0,"bottom":0,"right":192,"top":192},
         "altitude":{"min":8,"max":20}}
    ]});
    std::fs::write(temp.path().join("manifest.json"), manifest.to_string()).unwrap();
    app.terrain = Some(std::sync::Arc::new(crate::map::terrain::Terrain::load(temp.path()).unwrap()));
    app.db(move |db| {
        let position = |height: Option<f64>| json!({
            "region":32769,"x":10,"y":20,"z":height,"radar_sampling":true
        }).to_string();
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1,latest=?2 WHERE id=1", params![at,position(Some(-10.0))])?;
        for (id, name, height) in [(2, "Lower", Some(-10.0)), (3, "Upper", Some(12.0)),
                                   (4, "Overlap", Some(9.0)), (5, "Unknown", None)] {
            db.execute("INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(?1,?2,'Legion',1,1,CURRENT_TIMESTAMP,?3,?4,'[]')", params![id,name,at,position(height)])?;
            db.execute("INSERT INTO sroster_friendgrant(access,character_id,grantee_id) VALUES('read',?1,2)", [id])?;
            let markers = [("Below", Some(-10.0)), ("Above", Some(12.0)), ("Ambiguous", Some(9.0)), ("Unmeasured", None)]
                .map(|(name, z)| json!({"name":name,"region":32769,"x":10,"y":20,"z":z}));
            db.execute("INSERT INTO map_frames VALUES(?1,?2,?3)", params![id,at,json!({"monsters":markers}).to_string()])?;
        }
        for id in [1, 2, 3] {
            crate::social::bind_report(db, id, 1, None, None, Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"))?;
        }
        db.execute("INSERT INTO roster_organization VALUES(2,1,?1)", [json!({"revision":1,"order":[],"groups":[
            {"id":group,"name":"Party","members":[2,3,4,5],"collapsed":false}
        ]}).to_string()])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let call = async |path: &str, body: Option<Value>, publisher: bool| {
        let request = if body.is_some() { Request::post(path) } else { Request::get(path) };
        let request = if publisher { request.header("authorization", format!("Bearer {token}")) }
            else { request.header("cookie", format!("sroster_session={viewer}")).header("x-csrf-token", "fixture-csrf") };
        let response = api.clone().oneshot(request.header("content-type", "application/json")
            .body(body.map_or_else(Body::empty, |value| Body::from(value.to_string()))).unwrap()).await.unwrap();
        let status = response.status().as_u16();
        let data = to_bytes(response.into_body(), 16_384).await.unwrap();
        (status, serde_json::from_slice::<Value>(&data).unwrap_or(Value::Null))
    };
    let read = format!("/api/characters/1/map/radar/{group}");
    let request = "/api/characters/1/map/radar/request";
    let read_group = call(&read, None, false).await.1;
    assert_eq!(read_group["height_range"], json!([-7.17 - 3.0, 8.0]));
    assert_eq!(read_group["reporters"].as_array().unwrap().len(), 1);
    assert_eq!(read_group["reporters"][0]["name"], "Lower");
    let monsters = read_group["reporters"][0]["layers"]["monsters"].as_array().unwrap();
    assert_eq!(monsters.iter().map(|marker| marker["name"].as_str().unwrap()).collect::<Vec<_>>(), ["Below", "Unmeasured"]);
    assert_eq!(call(request, Some(json!({"group":group})), false).await.1["requested"], 1);

    let target = |name: &str| json!({"server":"Legion","name":name,"at":at});
    let (_, claim) = call("/v1/map/radar/next", Some(target("Lower")), true).await;
    let mut sample = target("Lower");
    sample["claim"] = claim["claim"].clone();
    assert!(sample["claim"].is_i64());
    sample["layers"] = json!({"monsters":[]});
    sample["observer"] = json!({"region":32769,"x":10,"y":20,"z":12});
    assert_eq!(call("/v1/map/radar/result", Some(sample.clone()), true).await.0, 409);
    sample["observer"]["z"] = json!(-10.0);
    assert_eq!(call("/v1/map/radar/result", Some(sample), true).await.0, 204);
    let sampled = call(&read, None, false).await.1;
    assert_eq!(sampled["reporters"][0]["layers"]["monsters"], json!([]));

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut connect = format!("ws://{address}/api/live").into_client_request().unwrap();
    connect.headers_mut().insert("origin", app.origin.parse().unwrap());
    connect.headers_mut().insert("cookie", format!("sroster_session={viewer}").parse().unwrap());
    let (mut socket, _) = connect_async(connect).await.unwrap();
    socket.send(Message::Text(json!({"type":"subscribe","views":[
        {"topic":"radar","character":1,"group":group}
    ]}).to_string().into())).await.unwrap();
    assert_eq!(radar_view(&mut socket).await, sampled);

    let position = |name: &str, sequence, z| json!({"server":"Legion","name":name,"at":at,
        "game_session":session,"sequence":sequence,"teleport":1,"position":{"region":32769,"x":10,"y":20,"z":z}});
    let live = "/v1/telemetry/live";
    assert_eq!(call(live, Some(position("Blade", 1, 12)), true).await.0, 204);
    assert_eq!(call(live, Some(position("Lower", 1, 12)), true).await.0, 204);
    let moved = call(&read, None, false).await.1;
    assert_eq!(moved["height_range"], json!([10.0, 20.0]));
    assert_eq!(moved["reporters"].as_array().unwrap().len(), 1);
    assert_eq!(moved["reporters"][0]["name"], "Upper");
    assert_eq!(radar_view(&mut socket).await, moved);
    assert_eq!(call(request, Some(json!({"group":group})), false).await.1["requested"], 2);

    let (_, claim) = call("/v1/map/radar/next", Some(target("Upper")), true).await;
    let mut sample = target("Upper");
    sample["claim"] = claim["claim"].clone();
    assert!(sample["claim"].is_i64());
    sample["layers"] = json!({"monsters":[]});
    assert_eq!(call(live, Some(position("Upper", 1, 9)), true).await.0, 204);
    assert_eq!(call("/v1/map/radar/result", Some(sample), true).await.0, 409);
    assert_eq!(call(&read, None, false).await.1["reporters"], json!([]));
    assert_eq!(call(live, Some(position("Blade", 2, 9)), true).await.0, 204);
    let ambiguous = call(&read, None, false).await.1;
    assert_eq!(ambiguous["floor_calibrated"], true);
    assert!(ambiguous["height_range"].is_null());
    assert_eq!(call(request, Some(json!({"group":group})), false).await.1["requested"], 0);
    server.abort();
}

#[tokio::test]
async fn radar_scope_follows_live_region_transitions_for_group_reads_claims_and_results() {
    let (_temp, app, viewer) = fixture().await;
    let group = Uuid::new_v4();
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let session = "a".repeat(32);
    let at = chrono::Utc::now().timestamp();
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1,latest=?2 WHERE id=1",
            params![at,json!({"region":25000,"x":6525,"y":1095}).to_string()])?;
        for (id, name, region) in [(2, "Scout", 25000), (3, "Traveler", 32769)] {
            db.execute("INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(?1,?2,'Legion',1,1,CURRENT_TIMESTAMP,?3,?4,'[]')",
                params![id,name,at,json!({"region":region,"x":6525,"y":1095,"radar_sampling":true}).to_string()])?;
            db.execute("INSERT INTO sroster_friendgrant(access,character_id,grantee_id) VALUES('read',?1,2)", [id])?;
            db.execute("INSERT INTO map_frames VALUES(?1,?2,?3)", params![id,at,json!({"monsters":[
                {"name":"Cave monster","region":32769,"x":9,"y":23},
                {"name":"Outdoor monster","region":25000,"x":6525,"y":1095},
            ]}).to_string()])?;
        }
        for id in [1, 2, 3] {
            crate::social::bind_report(db, id, 1, None, None, Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"))?;
        }
        db.execute("INSERT INTO roster_organization VALUES(2,1,?1)", [json!({"revision":1,"order":[],"groups":[
            {"id":group,"name":"Party","members":[2,3],"collapsed":false}
        ]}).to_string()])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let call = async |path: &str, body: Option<Value>, publisher: bool| {
        let request = if body.is_some() { Request::post(path) } else { Request::get(path) };
        let request = if publisher { request.header("authorization", format!("Bearer {token}")) }
            else { request.header("cookie", format!("sroster_session={viewer}")).header("x-csrf-token", "fixture-csrf") };
        let response = api.clone().oneshot(request.header("content-type", "application/json")
            .body(body.map_or_else(Body::empty, |value| Body::from(value.to_string()))).unwrap()).await.unwrap();
        let status = response.status();
        let data = to_bytes(response.into_body(), 16_384).await.unwrap();
        (status, serde_json::from_slice::<Value>(&data).unwrap_or(Value::Null))
    };
    let read = format!("/api/characters/1/map/radar/{group}");
    let regular = call(&read, None, false).await.1;
    assert_eq!(regular["region"], 25000);
    assert_eq!(regular["reporters"].as_array().unwrap().len(), 1);
    assert_eq!(regular["reporters"][0]["layers"]["monsters"][0]["name"], "Outdoor monster");

    let position = |name: &str, region, sequence| json!({"server":"Legion","name":name,"at":at,
        "game_session":session,"sequence":sequence,"teleport":1,"position":{"region":region,"x":10,"y":20,"z":1}});
    let live = "/v1/telemetry/live";
    for (name, region) in [("Blade", 32769), ("Scout", 32769), ("Traveler", 32770)] {
        assert_eq!(call(live, Some(position(name, region, 1)), true).await.0, 204);
    }
    let moved = call(&read, None, false).await.1;
    assert_eq!(moved["region"], 32769);
    assert_eq!(moved["reporters"].as_array().unwrap().len(), 1);
    assert_eq!(moved["reporters"][0]["id"], 2);
    assert_eq!(moved["reporters"][0]["layers"]["monsters"].as_array().unwrap().len(), 1);
    assert_eq!(moved["reporters"][0]["layers"]["monsters"][0]["name"], "Cave monster");
    let request = call("/api/characters/1/map/radar/request", Some(json!({"group":group})), false).await;
    assert_eq!(request.1["requested"], 1);
    let scout = json!({"server":"Legion","name":"Scout","at":at});
    let claim = call("/v1/map/radar/next", Some(scout.clone()), true).await.1["claim"].as_i64().unwrap();
    assert_eq!(call(live, Some(position("Scout", 32770, 2)), true).await.0, 204);
    let mut response = scout;
    response["claim"] = json!(claim);
    response["layers"] = json!({"monsters":[]});
    assert_eq!(call("/v1/map/radar/result", Some(response), true).await.0, 409);
    assert_eq!(call(&read, None, false).await.1["reporters"], json!([]));

    app.db(move |db| {
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at + 1])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(call(&read, None, false).await.1["region"], 25000);
}

#[tokio::test]
async fn group_radar_reads_fresh_visible_reports_in_the_focused_space() {
    let (_tmp, app, viewer) = fixture().await;
    let group = Uuid::new_v4();
    let empty_group = Uuid::new_v4();
    let foreign_group = Uuid::new_v4();
    let at = chrono::Utc::now().timestamp();
    app.db(move |db| {
        db.execute("UPDATE sroster_character SET latest=?2,reported_at=?1 WHERE id=1",
            params![at,json!({"region":25000,"x":6527.9,"y":1095.0}).to_string()])?;
        db.execute("INSERT INTO sroster_installation(id,name,credential_digest,created_at,revoked_at,owner_id)
            VALUES(9,'Revoked','fixture',CURRENT_TIMESTAMP,CURRENT_TIMESTAMP,1)", [])?;
        for (id, name, server, region, x, installation, age, frame_at) in [
            (2, "Bard", "Legion", 25000, 6525, 1, 0, at),
            (3, "Another server", "Other", 25000, 6525, 1, 0, at),
            (4, "Cave", "Legion", 35000, 6525, 1, 0, at),
            (5, "Stale", "Legion", 25000, 6525, 1, 91, at),
            (6, "Unshared", "Legion", 25000, 6525, 1, 0, at),
            (7, "Revoked", "Legion", 25000, 6525, 9, 0, at),
            (8, "Previous frame", "Legion", 25000, 6525, 1, 0, at - 1),
            (9, "Outside the group", "Legion", 25000, 6525, 1, 0, at),
            (10, "Adjacent", "Legion", 25001, 6528, 1, 0, at),
            (11, "Inconsistent section", "Legion", 25001, 6525, 1, 0, at),
            (12, "Distant section", "Legion", 25002, 6720, 1, 0, at),
        ] {
            db.execute("INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
                VALUES(?1,?2,?3,1,?4,datetime(unixepoch()-?5,'unixepoch'),?6,?7,'[]')",
                params![id,name,server,installation,age,at,json!({"region":region,"x":x,"y":1095,
                    "radar_sampling": id >= 10}).to_string()])?;
            if id != 6 {
                db.execute("INSERT INTO sroster_friendgrant(access,character_id,grantee_id) VALUES('read',?1,2)", [id])?;
            }
            db.execute("INSERT INTO map_frames(character,at,layers) VALUES(?1,?2,?3)", params![
                id,frame_at,json!({"monsters":[{"name":"Wolf","region":region,"x":x,"y":1095,"model":44}],
                    "npcs":[{"name":"Elsewhere","region":26000,"x":8,"y":12}],
                    "drops":[{"name":"Blue bow","region":25000,"x":5,"y":8,"blue":true,"plus":0}],
                    "players":(id==10).then(|| json!([{"name":"Moving visitor","region":25001,"x":6528,"y":1095,
                        "estimated":true}]))}).to_string(),
            ])?;
        }
        let organization = |groups: Value| json!({"revision":1,"order":[],"groups":groups}).to_string();
        db.execute("INSERT INTO roster_organization VALUES(2,1,?1)", [organization(json!([
            {"id":group,"name":"Party","members":[1,2,3,4,5,6,7,8,10,11,12],"collapsed":false},
            {"id":empty_group,"name":"Empty","members":[],"collapsed":false}
        ]))])?;
        db.execute("INSERT INTO roster_organization VALUES(1,1,?1)", [organization(json!([
            {"id":foreign_group,"name":"Owner's group","members":[1,2],"collapsed":false}
        ]))])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let read = async |path: &str, session: Option<&str>| {
        let mut request = Request::get(path);
        if let Some(session) = session {
            request = request.header("cookie", format!("sroster_session={session}"));
        }
        let reply = api.clone().oneshot(request.body(Body::empty()).unwrap()).await.unwrap();
        let status = reply.status();
        let body = to_bytes(reply.into_body(), 64000).await.unwrap();
        (status, serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null))
    };
    let path = format!("/api/characters/1/map/radar/{group}");
    assert_eq!(read(&path, None).await.0, 401);
    assert_eq!(read(&format!("/api/characters/1/map/radar/{foreign_group}"), Some(&viewer)).await.0, 404);
    assert_eq!(read(&format!("/api/characters/6/map/radar/{group}"), Some(&viewer)).await.0, 404);
    let empty = read(&format!("/api/characters/1/map/radar/{empty_group}"), Some(&viewer)).await.1;
    assert_eq!(empty["reporters"], json!([]));
    let (status, result) = read(&path, Some(&viewer)).await;
    assert_eq!(status, 200);
    assert_eq!(result["server"], "Legion");
    assert_eq!(result["region"], 25000);
    assert_eq!(result["truncated"], false);
    let reporters = result["reporters"].as_array().unwrap();
    assert_eq!(reporters.len(), 2);
    assert_eq!(reporters[0]["id"], 2);
    assert_eq!(reporters[0]["at"], at);
    assert_eq!(reporters[0]["layers"]["monsters"][0]["model"], 44);
    assert_eq!(reporters[0]["layers"]["drops"][0]["blue"], true);
    assert_eq!(reporters[0]["layers"]["npcs"], json!([]));
    assert!(reporters[0]["layers"]["players"].is_null());
    assert_eq!(reporters[1]["id"], 10);
    assert_eq!(reporters[1]["layers"]["monsters"][0]["region"], 25001);
    assert_eq!(reporters[1]["layers"]["players"][0]["estimated"], true);
    let request = api.clone().oneshot(Request::post("/api/characters/1/map/radar/request")
        .header("cookie", format!("sroster_session={viewer}"))
        .header("x-csrf-token", "fixture-csrf").header("content-type","application/json")
        .body(Body::from(json!({"group":group}).to_string())).unwrap()).await.unwrap();
    assert_eq!(request.status(), 200);
    let body = to_bytes(request.into_body(), 4096).await.unwrap();
    assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({"requested":1}));
    assert_eq!(
        read("/api/characters/7/nearby", Some(&viewer)).await.1,
        json!({"at":null,"layers":null})
    );
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE character_id IN (2,10) AND grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read(&path, Some(&viewer)).await.1["reporters"], json!([]));
}
