use crate::{auth, router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use serde_json::{Value, json};
use tower::ServiceExt;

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
    assert_eq!(preview["monsters"]["nearby"], 3);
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
    assert_eq!(publish("/v1/map", json!({"server":"Legion","name":"Blade","at":at+1,"layers":{"monsters":[]}})).await, 204);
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
    let actor = json!({"name":"Visitor","region":65519,"x":8,"y":-3,"items":"private fixture"});
    let layers = json!({"monsters":[marker],"npcs":null,"drops":[],"party":[],"players":[actor]});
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
    for key in ["players", "party"] {
        let mut oversized = json!({});
        oversized[key] = json!(vec![actor.clone();129]);
        assert_eq!(api.clone().oneshot(publish(at, "Blade", oversized)).await.unwrap().status(), 400);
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
    assert_eq!(frame["layers"]["drops"], json!([]));
    assert!(frame["layers"]["npcs"].is_null());
    assert_eq!(frame["layers"]["party"], json!([]));
    assert_eq!(frame["layers"]["players"], json!([{"name":"Visitor","region":65519,"x":8.0,"y":-3.0}]));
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
    assert_eq!(get("").await.0, 401);
    assert_eq!(get(&friend).await.1["hidden"], json!([]));
    assert_eq!(set("monsters", false, "bad").await, 403);
    assert_eq!(set("unknown", false, "fixture-csrf").await, 400);
    let (a, b) = tokio::join!(
        set("monsters", false, "fixture-csrf"),
        set("names", false, "fixture-csrf")
    );
    assert_eq!(a, 200);
    assert_eq!(b, 200);
    assert_eq!(set("names", false, "fixture-csrf").await, 200);
    assert_eq!(get(&friend).await.1["hidden"], json!(["monsters", "names"]));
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
