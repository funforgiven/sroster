use crate::{auth, router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{Message, client::IntoClientRequest},
};
use tower::ServiceExt;
use uuid::Uuid;

#[tokio::test]
async fn native_routes_require_current_scoped_access_and_return_only_parsed_routes() {
    let (_tmp, app, friend) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let owner = auth::random();
    let owner_digest = auth::digest(&owner);
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
        db.execute(
            "UPDATE sroster_character SET latest=?1 WHERE id=1",
            [json!({"region":25000,"route_walk":true,"route_teleports":true}).to_string()],
        )?;
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [owner_digest])?;
        db.execute_batch("INSERT INTO sroster_character
            (id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples) VALUES
            (2,'Bard','Legion',1,1,CURRENT_TIMESTAMP,unixepoch(),'{}','[]'),
            (3,'Mage','Other realm',1,1,CURRENT_TIMESTAMP,unixepoch(),'{}','[]');
            INSERT INTO sroster_friendgrant(access,character_id,grantee_id) VALUES('read',2,2),('read',3,2);")?;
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

    let script = "walk,0,0,0\nteleport,GATE_WC,GATE_CH\nwalk,3,4,0\nteleport,GATE_CH,GATE_X\nwalk,30,40,0";
    let library = "/api/characters/1/routes";
    let mut priced_route = None;
    app.db(|db| {
        db.execute("UPDATE native_route_requests SET dispatched=unixepoch()-6", [])?;
        Ok(())
    }).await.unwrap();
    for prices in [json!([{"gold":5000,"source_name":"West","destination_name":"East"},{"gold":0}]),
                   json!([{"gold":5000},null]), Value::Null] {
        let request = Uuid::new_v4();
        data["request_id"] = json!(request);
        data["mode"] = json!("allow_teleports");
        assert_eq!(authenticated(calculate,Some(data.clone())).await.0,202);
        assert_eq!(publisher("/v1/routes/next",target.clone()).await.1["route"]["id"],request.to_string());
        let result = format!("/v1/routes/{request}/result");
        let status = format!("/api/characters/1/routes/calculations/{request}");
        let mut quoted = report(script);
        quoted["teleport_fares"] = json!([{"gold":1}]);
        assert_eq!(publisher(&result, quoted.clone()).await.0,400);
        quoted["teleport_fares"] = json!([null,{"gold":0,"destination_name":"bad\nlabel"}]);
        assert_eq!(publisher(&result, quoted.clone()).await.0,400);
        quoted["teleport_fares"] = json!([{"gold":5000},null]);
        quoted["reverse_teleport_gold"] = json!([0]);
        assert_eq!(publisher(&result, quoted.clone()).await.0,400);
        quoted["reverse_teleport_gold"] = json!([0, 7000]);
        assert_eq!(publisher(&result, quoted.clone()).await.0,400);
        if !prices[1].is_object() {
            quoted.as_object_mut().unwrap().remove("reverse_teleport_gold");
        }
        quoted["teleport_fares"] = prices.clone();
        for _ in 0..2 {
            assert_eq!(publisher(&result, quoted.clone()).await.0,204);
        }
        // Advance only this fixture's cooldown before capturing its quote time.
        app.db(move |db| {
            db.execute("UPDATE native_route_requests SET dispatched=unixepoch()-6 WHERE id=?1",
                [request.to_string()])?;
            Ok(())
        }).await.unwrap();
        let result_preview = authenticated(&status,None).await.1["preview"].clone();
        assert_eq!(result_preview["estimated_gold"], if prices[1].is_null() { Value::Null } else { json!(5000) });
        assert_eq!(result_preview["teleport_steps"][0]["line"], 2);
        assert_eq!(result_preview["teleport_steps"][0]["source"], "GATE_WC");
        let mut expected = prices.clone();
        if prices[1].is_object() {
            expected[0]["reverse_gold"] = json!(0);
            expected[1]["reverse_gold"] = json!(7000);
        }
        assert_eq!(result_preview["teleport_steps"][0]["fare"], expected[0]);
        assert_eq!(result_preview["teleport_steps"][1]["fare"], expected[1]);

        let draft = json!({"name":request.to_string(),"script":script,"fare_source":{"calculation":request}});
        let (status, entry) = authenticated(library, Some(draft.clone())).await;
        assert_eq!(status, 200);
        assert_eq!(authenticated(library, Some(draft)).await.1, entry);
        let saved_id = entry["id"].as_i64().unwrap();
        let saved = authenticated(&format!("{library}/{saved_id}"), None).await.1;
        assert_eq!(saved["script"], script);
        assert_eq!(saved["preview"]["teleport_steps"], result_preview["teleport_steps"]);
        assert_eq!(saved["preview"]["estimated_gold"], result_preview["estimated_gold"]);
        if prices[0].is_object() {
            let at = result_preview["fare_estimate"]["at"].as_i64().unwrap();
            assert_eq!(result_preview["fare_estimate"]["source"], json!({"calculation":request}));
            assert_eq!(saved["preview"]["fare_estimate"], json!({"at":at,"source":{"library":saved_id}}));
            if prices[1].is_object() {
                priced_route = Some((request, saved_id, at));
            }
        } else {
            assert!(saved["preview"].get("fare_estimate").is_none());
        }
        quoted.as_object_mut().unwrap().remove("reverse_teleport_gold");
        quoted["teleport_fares"] = json!([{"gold":9000},null]);
        assert_eq!(publisher(&result, quoted).await.0,404);
    }

    let (priced_request, priced_id, quoted_at) = priced_route.unwrap();
    let reverse_path = "/api/characters/1/routes/reverse";
    let walking = "\u{feff}walk,32769,1,2,3\r\n# stop\nwait,250\nwalk,32769,4,5,6\r\n";
    let (status_code, reversed_walk) = authenticated(reverse_path, Some(json!({"script":walking}))).await;
    assert_eq!(status_code, 200);
    assert_eq!(reversed_walk["script"], "\u{feff}walk,32769,4,5,6\r\nwait,250\n# stop\nwalk,32769,1,2,3\r\n");
    assert_eq!(reversed_walk["preview"]["wait_ms"], 250);
    assert_eq!(reversed_walk["preview"]["estimated_gold"], 0);
    assert_eq!(authenticated(reverse_path, Some(json!({"script":reversed_walk["script"]}))).await.1["script"], walking);
    assert_eq!(authenticated(reverse_path, Some(json!({"script":"walk,1,2,3\nstart_bot\nwalk,3,4,5"}))).await.0, 400);
    assert_eq!(authenticated(reverse_path, Some(json!({"script":"walk,1,2,3"}))).await.0, 400);

    let source = json!({"calculation":priced_request});
    let (status_code, reversed) = authenticated(reverse_path, Some(json!({"script":script,"fare_source":source}))).await;
    assert_eq!(status_code, 200);
    let reverse_script = "walk,30,40,0\nteleport,GATE_X,GATE_CH\nwalk,3,4,0\nteleport,GATE_CH,GATE_WC\nwalk,0,0,0";
    assert_eq!(reversed["script"], reverse_script);
    assert_eq!(reversed["preview"]["teleport_steps"][0]["fare"]["gold"], 7000);
    assert_eq!(reversed["preview"]["teleport_steps"][1]["fare"]["gold"], 0);
    assert_eq!(reversed["preview"]["estimated_gold"], 7000);
    assert_eq!(reversed["preview"]["fare_estimate"], json!({"at":quoted_at,"source":source}));
    let (status_code, restored) = authenticated(reverse_path, Some(json!({"script":reverse_script,"fare_source":source}))).await;
    assert_eq!(status_code, 200);
    assert_eq!(restored["script"], script);
    assert_eq!(restored["preview"]["estimated_gold"], 5000);
    assert_eq!(authenticated(reverse_path, Some(json!({"script":script}))).await.0, 409);
    assert_eq!(authenticated(reverse_path, Some(json!({"script":format!("{script}\n"),"fare_source":source}))).await.0, 409);

    let (_, reversed_entry) = authenticated(library, Some(json!({
        "name":"Return journey","script":reverse_script,"fare_source":source,
    }))).await;
    let reversed_id = reversed_entry["id"].as_i64().unwrap();
    let saved_return = authenticated(&format!("{library}/{reversed_id}"), None).await.1;
    assert_eq!(saved_return["script"], reverse_script);
    assert_eq!(saved_return["preview"]["estimated_gold"], 7000);
    assert_eq!(saved_return["preview"]["fare_estimate"], json!({"at":quoted_at,"source":{"library":reversed_id}}));

    let same_server = authenticated(&format!("/api/characters/2/routes/{priced_id}"), None).await;
    assert_eq!(same_server.0, 200);
    assert_eq!(same_server.1["preview"]["estimated_gold"], 5000);
    assert_eq!(authenticated(&format!("/api/characters/3/routes/{priced_id}"), None).await.0, 404);
    let guessed = json!({"name":"Other player’s calculation","script":script,"fare_source":{"calculation":priced_request}});
    let response = api.clone().oneshot(Request::post(library)
        .header("cookie", format!("sroster_session={owner}"))
        .header("x-csrf-token", "fixture-csrf")
        .header("content-type", "application/json")
        .body(Body::from(guessed.to_string())).unwrap()).await.unwrap();
    assert_eq!(response.status(), 200);
    let entry: Value = serde_json::from_slice(&to_bytes(response.into_body(), 1024).await.unwrap()).unwrap();
    let response = api.clone().oneshot(Request::get(format!("{library}/{}", entry["id"]))
        .header("cookie", format!("sroster_session={owner}"))
        .body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(response.status(), 200);
    let saved: Value = serde_json::from_slice(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap();
    assert!(saved["preview"].get("fare_estimate").is_none());

    for (name, text, source) in [
        ("Edited calculation text", format!("{script}\n"), json!({"calculation":priced_request})),
        ("Edited library text", format!("{script}\n"), json!({"library":priced_id})),
    ] {
        let body = json!({"name":name,"script":text,"fare_source":source});
        let (status, entry) = authenticated(library, Some(body)).await;
        assert_eq!(status, 200);
        let saved = authenticated(&format!("{library}/{}", entry["id"]), None).await.1;
        assert_eq!(saved["script"], text);
        assert!(saved["preview"].get("fare_estimate").is_none());
    }
    app.db(move |db| {
        db.execute("UPDATE native_route_requests SET expires=unixepoch()-901 WHERE id=?1", [priced_request.to_string()])?;
        Ok(())
    }).await.unwrap();
    let expired = json!({"name":"Expired estimate","script":script,"fare_source":{"calculation":priced_request}});
    let (_, expired) = authenticated(library, Some(expired)).await;
    let saved = authenticated(&format!("{library}/{}", expired["id"]), None).await.1;
    assert!(saved["preview"].get("fare_estimate").is_none());
    let renamed = json!({"name":"Copied estimate","script":script,"fare_source":{"library":priced_id}});
    let (_, renamed) = authenticated(library, Some(renamed)).await;
    let saved = authenticated(&format!("{library}/{}", renamed["id"]), None).await.1;
    assert_eq!(saved["preview"]["estimated_gold"], 5000);
    assert_eq!(saved["preview"]["fare_estimate"]["at"], quoted_at);
    assert_eq!(authenticated(reverse_path, Some(json!({"script":script,"fare_source":source}))).await.0, 409);
    let loaded_return = json!({"script":reverse_script,"fare_source":{"library":reversed_id}});
    assert_eq!(authenticated("/api/characters/2/routes/reverse", Some(loaded_return.clone())).await.1["script"], script);
    assert_eq!(authenticated("/api/characters/3/routes/reverse", Some(loaded_return)).await.0, 409);

    let at = chrono::Utc::now().timestamp() - 2;
    app.db(move |db| {
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        db.execute("UPDATE native_route_requests SET dispatched=unixepoch()-6", [])?;
        Ok(())
    }).await.unwrap();
    let live = |time, region, x, y, world| json!({"version":1,"server":"Legion","name":"Blade","level":114,"at":time,
        "region":region,"x":x,"y":y,"route_walk":true,"route_walk_world":world});
    let cross = |id, region, x| json!({"request_id":id,"mode":"walking","destination":{"region":region,"x":x,"y":1095.0,"z":0.0}});
    let world_request = Uuid::new_v4();
    let boundary = cross(world_request, 25001, 6528.0);
    assert_eq!(publisher("/v1/report", live(at, 25000, 6527.9, 1095.0, false)).await.0, 204);
    assert_eq!(authenticated(calculate, Some(boundary.clone())).await.0, 409);
    assert_eq!(publisher("/v1/report", live(at + 1, 25000, 6527.9, 1095.0, true)).await.0, 204);
    assert_eq!(authenticated(calculate, Some(cross(Uuid::new_v4(), 25001, 6527.9))).await.0, 409);
    assert_eq!(authenticated(calculate, Some(cross(Uuid::new_v4(), 32769, 6528.0))).await.0, 409);
    assert_eq!(authenticated(calculate, Some(boundary.clone())).await.0, 202);
    let claimed = publisher("/v1/routes/next", target.clone()).await.1;
    assert_eq!(claimed["route"]["destination"], boundary["destination"]);
    let result_path = format!("/v1/routes/{world_request}/result");
    let world_script = "walk,6527.9,1095,0\nwalk,6528,1095,0";
    assert_eq!(publisher(&result_path, report(world_script)).await.0, 204);
    let calculation = format!("/api/characters/1/routes/calculations/{world_request}");
    let ready = authenticated(&calculation, None).await.1;
    assert_eq!(ready["script"], world_script);
    assert_eq!(ready["preview"]["legs"].as_array().unwrap().len(), 1);
    assert_eq!(ready["preview"]["estimated_gold"], 0);

    app.db(|db| {
        db.execute("UPDATE native_route_requests SET dispatched=unixepoch()-6", [])?;
        Ok(())
    }).await.unwrap();
    let moved = Uuid::new_v4();
    assert_eq!(authenticated(calculate, Some(cross(moved, 25038, 13669.0))).await.0, 202);
    assert_eq!(publisher("/v1/report", live(at + 2, -32767, -24247.2, -166.8, true)).await.0, 204);
    assert!(publisher("/v1/routes/next", target.clone()).await.1["route"].is_null());
    let calculation = format!("/api/characters/1/routes/calculations/{moved}");
    assert_eq!(authenticated(&calculation, None).await.1["status"], "cancelled");

    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(authenticated(&status,None).await.0,404);
    assert_eq!(publisher(&result,report(path)).await.0,404);
    assert_eq!(authenticated(calculate,Some(data)).await.0,404);
    assert_eq!(authenticated(&format!("{library}/{priced_id}"), None).await.0, 404);
    assert_eq!(authenticated(reverse_path, Some(json!({"script":walking}))).await.0, 404);
}

#[tokio::test]
async fn direct_routes_follow_live_eligibility_and_reject_results_from_a_retired_floor() {
    let (temp, mut app, friend) = fixture().await;
    let terrain = json!({"version":1,"tiles":[
        {"server":"Legion","id":"lower","region":32769,"bounds":{"left":-24400,"bottom":0,"right":-24350,"top":50},
         "altitude":{"min":0,"max":9}},
        {"server":"Legion","id":"upper","region":32769,"bounds":{"left":-24400,"bottom":0,"right":-24350,"top":50},
         "altitude":{"min":10,"max":20}}
    ]});
    std::fs::write(temp.path().join("manifest.json"), terrain.to_string()).unwrap();
    app.terrain = Some(std::sync::Arc::new(super::super::terrain::Terrain::load(temp.path()).unwrap()));
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let at = chrono::Utc::now().timestamp() - 5;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |request: Request<Body>| {
        let response = api.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let body = to_bytes(response.into_body(), 8192).await.unwrap();
        (status, serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null))
    };
    let web = async |path: &str, body: Option<Value>| {
        let builder = if body.is_some() { Request::post(path) } else { Request::get(path) };
        send(builder.header("cookie", format!("sroster_session={friend}"))
            .header("x-csrf-token", "fixture-csrf").header("content-type", "application/json")
            .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string()))).unwrap()).await
    };
    let publish = async |path: &str, body: Value| {
        send(Request::post(path).header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json").body(Body::from(body.to_string())).unwrap()).await
    };
    let target = json!({"server":"Legion","name":"Blade"});
    let session = "a".repeat(32);
    let outdoors = json!({"region":25000,"x":6461,"y":1095,"z":0});
    let cave = |z| json!({"region":32769,"x":-24376,"y":2,"z":z});
    let report = |at, position: Value| {
        let mut body = json!({"version":1,"at":at,"server":"Legion","name":"Blade","level":114,
            "game_account_id":17,"game_session":session,"route_walk":true});
        body.as_object_mut().unwrap().extend(position.as_object().unwrap().clone());
        body
    };
    let observe = async |sequence, position| publish("/v1/telemetry/live", json!({"server":"Legion","name":"Blade","at":at,
        "game_session":session,"sequence":sequence,"teleport":1,"observed_at":at+1,"position":position})).await.0;
    let queue = async |id| web("/api/characters/1/routes/calculate", Some(json!({"request_id":id,"mode":"walking",
        "destination":{"region":32769,"x":-24368,"y":2,"z":2}}))).await.0;
    let claim = async || publish("/v1/routes/next", target.clone()).await.1["route"].clone();
    let status = async |id| web(&format!("/api/characters/1/routes/calculations/{id}"), None).await.1;
    let finish = async |id, sequence, login: &str| publish(&format!("/v1/routes/{id}/result"), json!({
        "server":"Legion","name":"Blade","status":"ready","script":"walk,32769,-24376,2,2\nwalk,32769,-24368,2,2",
        "origin":{"game_session":login,"report_at":at,"sequence":sequence,"position":cave(2)}
    })).await.0;
    let release_cadence = async || app.db(|db| {
        db.execute("UPDATE native_route_requests SET created=unixepoch()-6,
            dispatched=CASE WHEN dispatched IS NOT NULL THEN unixepoch()-6 END", [])?;
        Ok(())
    }).await.unwrap();

    assert_eq!(publish("/v1/report", report(at, outdoors.clone())).await.0, 204);
    let departed = Uuid::new_v4();
    assert_eq!(queue(departed).await, 409);
    assert_eq!(observe(1, cave(2)).await, 204);
    assert_eq!(queue(departed).await, 202);
    assert_eq!(observe(2, outdoors).await, 204);
    assert!(claim().await.is_null());
    assert_eq!(status(departed).await["status"], "cancelled");
    release_cadence().await;

    let older_position = Uuid::new_v4();
    assert_eq!(observe(3, cave(12)).await, 204);
    assert_eq!(queue(older_position).await, 202);
    assert_eq!(claim().await["id"], older_position.to_string());
    assert_eq!(finish(older_position, 3, "invalid").await, 400);
    assert_eq!(status(older_position).await["status"], "running");
    assert_eq!(finish(older_position, 3, &session).await, 204);
    let ready = status(older_position).await;
    assert_eq!(ready["status"], "ready");
    assert!(!ready.to_string().contains(session.as_str()));
    assert_eq!(observe(4, cave(13)).await, 204);
    assert_eq!(finish(older_position, 3, &session).await, 204);
    assert_eq!(status(older_position).await, ready);
    release_cadence().await;

    let floor_change = Uuid::new_v4();
    assert_eq!(observe(5, cave(2)).await, 204);
    assert_eq!(queue(floor_change).await, 202);
    assert_eq!(claim().await["id"], floor_change.to_string());
    assert_eq!(observe(6, cave(12)).await, 204);
    assert_eq!(finish(floor_change, 5, &session).await, 204);
    let cancelled = status(floor_change).await;
    assert_eq!(cancelled["status"], "cancelled");
    assert!(cancelled["script"].is_null());
    assert!(cancelled["preview"].is_null());
    release_cadence().await;

    let same_floor = Uuid::new_v4();
    assert_eq!(observe(7, cave(2)).await, 204);
    assert_eq!(queue(same_floor).await, 202);
    assert_eq!(claim().await["id"], same_floor.to_string());
    assert_eq!(observe(8, cave(4)).await, 204);
    assert_eq!(finish(same_floor, 7, &session).await, 204);
    assert_eq!(status(same_floor).await["status"], "ready");
    release_cadence().await;

    let next_report = Uuid::new_v4();
    assert_eq!(queue(next_report).await, 202);
    assert_eq!(claim().await["id"], next_report.to_string());
    assert_eq!(publish("/v1/report", report(at + 2, cave(12))).await.0, 204);
    assert_eq!(finish(next_report, 8, &session).await, 204);
    assert_eq!(status(next_report).await["status"], "cancelled");
}

#[tokio::test]
async fn pending_routes_end_on_access_loss_or_native_login_change() {
    let (_tmp, app, friend) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let owner = auth::random();
    let owner_digest = auth::digest(&owner);
    let friend_code = Uuid::new_v4().simple().to_string();
    let stored_code = friend_code.clone();
    let at = chrono::Utc::now().timestamp() - 12;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        db.execute("UPDATE sroster_player SET friend_code=?1 WHERE id=2", [stored_code])?;
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [owner_digest])?;
        db.execute("INSERT INTO sroster_friendgrant(id,grantee_id,all_accounts_owner,access) VALUES(2,2,1,'read')", [])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |request: Request<Body>| {
        let response = api.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let body = to_bytes(response.into_body(), 8192).await.unwrap();
        (status, serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null))
    };
    let web = async |session: &str, path: &str, body: Option<Value>| {
        let builder = if body.is_some() { Request::post(path) } else { Request::get(path) };
        send(builder.header("cookie", format!("sroster_session={session}"))
            .header("x-csrf-token", "fixture-csrf").header("content-type", "application/json")
            .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string()))).unwrap()).await
    };
    let publish = async |path: &str, body: Value| {
        send(Request::post(path).header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json").body(Body::from(body.to_string())).unwrap()).await
    };
    let report = |offset, session: &str| json!({"version":1,"at":at+offset,"server":"Legion","name":"Blade",
        "level":114,"game_account_id":17,"game_session":session,"route_walk":true,"region":25000,"x":6400,"y":1095,"z":0});
    let disconnect = |event_offset, session: &str| json!({"server":"Legion","name":"Blade","at":at+1,"events":[
        {"id":Uuid::new_v4(),"kind":"game_disconnect","at":at+event_offset,"disconnect_session":session}
    ]});
    let target = json!({"server":"Legion","name":"Blade"});
    let queue = async |id: Uuid| web(&friend, "/api/characters/1/routes/calculate", Some(json!({
        "request_id":id,"mode":"walking","destination":{"region":25000,"x":6403,"y":1099,"z":0}
    }))).await;
    let status = async |id| web(&friend, &format!("/api/characters/1/routes/calculations/{id}"), None).await;
    let claim = async || publish("/v1/routes/next", target.clone()).await.1["route"].clone();
    let finish = async |id| publish(&format!("/v1/routes/{id}/result"), json!({"server":"Legion","name":"Blade",
        "status":"ready","script":"walk,6400,1095,0\nwalk,6403,1099,0"})).await.0;
    let renew = async || web(&owner, "/api/grants", Some(json!({
        "scope":"character","targets":[1],"friend_code":friend_code,"access":"read","duration_seconds":3600
    }))).await.0;
    let release_cadence = async || app.db(|db| {
        db.execute("UPDATE native_route_requests SET created=unixepoch()-6,
            dispatched=CASE WHEN dispatched IS NOT NULL THEN unixepoch()-6 END", [])?;
        Ok(())
    }).await.unwrap();
    let first = "a".repeat(32);
    let second = "b".repeat(32);
    let third = "c".repeat(32);
    assert_eq!(publish("/v1/report", report(0, &first)).await.0, 204);

    let revoked = Uuid::new_v4();
    assert_eq!(queue(revoked).await.0, 202);
    assert_eq!(web(&owner, "/api/grants/2/revoke", Some(json!({}))).await.0, 204);
    assert_eq!(status(revoked).await.1["status"], "queued");
    assert_eq!(web(&owner, "/api/grants/1/revoke", Some(json!({}))).await.0, 204);
    assert_eq!(status(revoked).await.0, 404);
    assert_eq!(renew().await, 204);
    assert_eq!(queue(revoked).await.1["id"], revoked.to_string());
    assert_eq!(status(revoked).await.1["status"], "cancelled");
    assert!(claim().await.is_null());
    release_cadence().await;

    let expired = Uuid::new_v4();
    assert_eq!(queue(expired).await.0, 202);
    assert_eq!(claim().await["id"], expired.to_string());
    app.db(|db| {
        db.execute("UPDATE friend_grant_expirations SET expires_at=unixepoch()-1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(renew().await, 204);
    assert_eq!(finish(expired).await, 404);
    assert_eq!(status(expired).await.1["status"], "cancelled");
    release_cadence().await;

    let relogged = Uuid::new_v4();
    assert_eq!(queue(relogged).await.0, 202);
    assert_eq!(claim().await["id"], relogged.to_string());
    assert_eq!(publish("/v1/report", report(1, &second)).await.0, 204);
    assert_eq!(finish(relogged).await, 404);
    assert_eq!(status(relogged).await.1["status"], "cancelled");
    release_cadence().await;

    let disconnected = Uuid::new_v4();
    assert_eq!(queue(disconnected).await.0, 202);
    assert_eq!(publish("/v1/events", disconnect(2, &first)).await.0, 204);
    assert_eq!(status(disconnected).await.1["status"], "queued");
    assert_eq!(publish("/v1/events", disconnect(3, &second)).await.0, 204);
    assert_eq!(status(disconnected).await.1["status"], "cancelled");
    assert!(claim().await.is_null());
    assert_eq!(queue(Uuid::new_v4()).await.0, 409);

    release_cadence().await;
    assert_eq!(publish("/v1/report", report(4, &third)).await.0, 204);
    let recovered = Uuid::new_v4();
    assert_eq!(queue(recovered).await.0, 202);
    assert_eq!(claim().await["id"], recovered.to_string());
    assert_eq!(finish(recovered).await, 204);
    assert_eq!(status(recovered).await.1["status"], "ready");
}

#[tokio::test]
async fn route_subscriptions_deliver_current_private_results_and_expiry() {
    let (_tmp, app, friend) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let owner = auth::random();
    let owner_digest = auth::digest(&owner);
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
        db.execute("UPDATE sroster_character SET latest=?1 WHERE id=1",
            [json!({"route_walk":true,"region":25000}).to_string()])?;
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [owner_digest])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });

    type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
    let next = async |socket: &mut Socket| {
        tokio::time::timeout(Duration::from_secs(4), async {
            while let Some(frame) = socket.next().await {
                let Message::Text(text) = frame.unwrap() else { continue };
                let frame: Value = serde_json::from_str(text.as_str()).unwrap();
                if frame["view"]["topic"] == "route_calculation" {
                    return frame;
                }
            }
            panic!("Route calculation subscription closed");
        }).await.unwrap()
    };
    let subscribe = async |token: &str, ids: &[Uuid]| {
        let mut handshake = format!("ws://{address}/api/live").into_client_request().unwrap();
        handshake.headers_mut().insert("origin", app.origin.parse().unwrap());
        handshake.headers_mut().insert("cookie", format!("sroster_session={token}").parse().unwrap());
        let (mut socket, _) = connect_async(handshake).await.unwrap();
        let roster = tokio::time::timeout(Duration::from_secs(4), socket.next()).await.unwrap().unwrap().unwrap();
        let roster: Value = serde_json::from_str(roster.to_text().unwrap()).unwrap();
        assert_eq!(roster["type"], "roster");
        let views: Vec<_> = ids.iter()
            .map(|id| json!({"topic":"route_calculation","character":1,"request":id})).collect();
        socket.send(Message::Text(json!({"type":"subscribe","views":views}).to_string().into())).await.unwrap();
        socket
    };
    let send = async |request: Request<Body>| {
        let reply = api.clone().oneshot(request).await.unwrap();
        let status = reply.status();
        let body = to_bytes(reply.into_body(), 8192).await.unwrap();
        (status, serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null))
    };
    let web = async |token: &str, path: &str, body: Option<Value>| {
        let builder = if body.is_some() { Request::post(path) } else { Request::get(path) };
        send(builder.header("cookie", format!("sroster_session={token}"))
            .header("x-csrf-token", "fixture-csrf").header("content-type", "application/json")
            .body(body.map_or_else(Body::empty, |data| Body::from(data.to_string()))).unwrap()).await
    };
    let publish = async |path: &str, data: Value| {
        send(Request::post(path).header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json").body(Body::from(data.to_string())).unwrap()).await
    };
    let queue = async |id: Uuid| web(&friend, "/api/characters/1/routes/calculate", Some(json!({
        "request_id":id,"mode":"walking","destination":{"region":25000,"x":4,"y":5,"z":0}
    }))).await.0;

    let id = Uuid::new_v4();
    let status = format!("/api/characters/1/routes/calculations/{id}");
    let mut stream = subscribe(&friend, &[id]).await;
    assert!(next(&mut stream).await["data"].is_null());
    assert_eq!(queue(id).await, 202);
    assert_eq!(next(&mut stream).await["data"]["status"], "queued");
    assert_eq!(publish("/v1/routes/next", json!({"server":"Legion","name":"Blade"})).await.1["route"]["id"],
        id.to_string());
    assert_eq!(next(&mut stream).await["data"]["status"], "running");
    assert_eq!(publish(&format!("/v1/routes/{id}/result"), json!({"server":"Legion","name":"Blade",
        "status":"ready","script":"walk,0,0,0\nwalk,3,4,0"})).await.0, 204);
    let ready = next(&mut stream).await["data"].clone();
    assert_eq!(ready["status"], "ready");
    assert_eq!(web(&friend, &status, None).await.1, ready);
    let mut owner_stream = subscribe(&owner, &[id]).await;
    assert!(next(&mut owner_stream).await["data"].is_null());
    assert_eq!(web(&owner, &status, None).await.0, 404);

    drop(stream);
    let waiting_id = Uuid::new_v4();
    let mut stream = subscribe(&friend, &[id, waiting_id]).await;
    for _ in 0..2 {
        let frame = next(&mut stream).await;
        if frame["view"]["request"] == id.to_string() {
            assert_eq!(frame["data"], ready);
        } else {
            assert_eq!(frame["view"]["request"], waiting_id.to_string());
            assert!(frame["data"].is_null());
        }
    }
    app.db(|db| {
        db.execute("UPDATE native_route_requests SET dispatched=unixepoch()-6", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(queue(waiting_id).await, 202);
    let frame = next(&mut stream).await;
    assert_eq!(frame["view"]["request"], waiting_id.to_string());
    assert_eq!(frame["data"]["status"], "queued");
    app.db(move |db| {
        db.execute("UPDATE native_route_requests SET expires=unixepoch()-1 WHERE id=?1", [waiting_id.to_string()])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(next(&mut stream).await["data"]["status"], "expired");
    assert_eq!(web(&owner, "/api/grants/1/revoke", Some(json!({}))).await.0, 204);
    for _ in 0..2 {
        assert!(next(&mut stream).await["data"].is_null());
    }
    server.abort();
}
