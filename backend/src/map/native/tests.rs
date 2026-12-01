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
