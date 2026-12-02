use super::*;
use crate::{auth, live::Change, router, tests::fixture};
use axum::{Router, body::{Body, to_bytes}, http::{Request, StatusCode}};
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

fn scripted(script: impl Into<String>) -> WorkerReply {
    WorkerReply { status: Outcome::Ready, script: Some(script.into()), inspection: None, walk_on_steps: Vec::new() }
}

fn configured(root: &Path) -> Arc<Planner> {
    let nav = root.join("navmesh");
    std::fs::create_dir(&nav).unwrap();
    for name in ["object.ifo", "nv_61a8.nvm", "nv_61a9.nvm"] {
        std::fs::write(nav.join(name), b"").unwrap();
    }
    let ferries = root.join("ferries.json");
    std::fs::write(&ferries, json!({
        "version":1,"locale":"vSRO","server":"Legion",
        "stations":[
            {"id":1,"code":"GATE_NPC_A_FERRY","name":"Boat Seller"},
            {"id":2,"code":"GATE_NPC_B_FERRY2","name":"Harbor Master"}
        ],
        "links":[{"source":1,"destination":2,"gold":500},{"source":2,"destination":1,"gold":700}]
    }).to_string()).unwrap();
    let teleports = root.join("teleports.json");
    std::fs::write(&teleports, json!({
        "version":1,"locale":"vSRO","server":"Legion","kind":"outdoor_teleports",
        "stations":[{"id":1,"code":"GATE_CH","name":"Jangan"},{"id":2,"code":"GATE_WC","name":"Donwhang"}],
        "links":[{"source":1,"destination":2,"gold":5000,"without_job_transport":true,
                 "level":{"minimum":20,"maximum":40}},
                 {"source":2,"destination":1,"gold":7000,"without_job_transport":false}]
    }).to_string()).unwrap();
    // The HTTP tests exercise claiming and validate a supplied worker result.
    // No external interpreter is needed for this fixture.
    Arc::new(Planner::from_settings(Settings {
        python: ferries.clone(), planner: ferries.clone(),
        datasets: vec![DatasetSettings { server: "Legion".into(), client_assets: root.into(),
            ferries: Some(ferries), teleports: Some(teleports), caves: None, cave_teleports: None }],
    }).unwrap())
}

async fn request(api: &Router, session: Option<&str>, path: &str, input: Option<Value>, csrf: bool) -> (StatusCode, Value) {
    let mut req = if input.is_some() { Request::post(path) } else { Request::get(path) };
    if let Some(session) = session {
        req = req.header("cookie", format!("sroster_session={session}"));
    }
    if csrf {
        req = req.header("x-csrf-token", "fixture-csrf");
    }
    let body = input.map_or_else(Body::empty, |body| Body::from(body.to_string()));
    let reply = api.clone().oneshot(req.header("content-type", "application/json").body(body).unwrap()).await.unwrap();
    let status = reply.status();
    let bytes = to_bytes(reply.into_body(), 128 * 1024).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

async fn publisher(api: &Router, credential: &str, path: &str, input: Value) -> (StatusCode, Value) {
    let reply = api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {credential}")).header("content-type", "application/json")
        .body(Body::from(input.to_string())).unwrap()).await.unwrap();
    let status = reply.status();
    let bytes = to_bytes(reply.into_body(), 8192).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

fn calculation(id: Uuid, region: u16, x: f64) -> Value {
    json!({"request_id":id,"mode":"job_ferries","destination":{"region":region,"x":x,"y":1095.0,"z":null}})
}

#[tokio::test]
async fn routes_job_previews_to_the_server_worker_and_preserves_the_scoped_quote() {
    let (root, mut app, viewer) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let hash = auth::digest(&credential);
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [hash])?;
        db.execute("UPDATE sroster_character SET latest=?1 WHERE id=1", [
            json!({"region":25000,"x":6461.0,"y":1095.0,"z":0.0,"game_session":"current"}).to_string(),
        ])?;
        Ok(())
    }).await.unwrap();
    let modes = "/api/characters/1/routes/capabilities";
    let calculate = "/api/characters/1/routes/calculate";
    assert_eq!(request(&router(app.clone()), Some(&viewer), modes, None, false).await.1["job_ferries"], false);
    let planner = configured(root.path());
    app.job_routes = Some(planner.clone());
    let api = router(app.clone());
    assert_eq!(request(&api, None, modes, None, false).await.0, 401);
    assert_eq!(request(&api, Some(&viewer), modes, None, false).await.1["job_ferries"], true);
    let id = Uuid::new_v4();
    let valid = calculation(id, 25001, 6600.0);
    assert_eq!(request(&api, Some(&viewer), calculate, Some(valid.clone()), false).await.0, 403);
    assert_eq!(request(&api, Some(&viewer), calculate, Some(calculation(id, 25001, 6461.0)), true).await.0, 409);
    for _ in 0..2 {
        assert_eq!(request(&api, Some(&viewer), calculate, Some(valid.clone()), true).await.0, 202);
    }
    let target = json!({"server":"Legion","name":"Blade"});
    assert!(publisher(&api, &credential, "/v1/routes/next", target).await.1["route"].is_null());
    let mut changes = app.view_changes.subscribe();
    let claimed = claim(&app, planner.clone()).await.unwrap().unwrap();
    assert!(matches!(changes.try_recv(), Ok(Change::RouteCalculation { actor: 2, character: 1 })));
    assert_eq!(claimed.start.xy(), [6461.0,1095.0]);
    assert_eq!(claimed.start.z, Some(0.0));
    assert_eq!(claimed.destination.z, None);
    let forged = publisher(&api, &credential, &format!("/v1/routes/{id}/result"),
        json!({"server":"Legion","name":"Blade","status":"no_path","script":null})).await;
    assert_eq!(forged.0, 404);
    let not_ferry = planner.outcome(&claimed,
        Some(scripted("walk,6461,1095,0\nteleport,GATE_CH,GATE_WC\nwalk,6600,1095,0")));
    assert_eq!(not_ferry.state, "unavailable");
    let script = "walk,6461,1095,0\nwait,5000\nteleport,GATE_NPC_A_FERRY,GATE_NPC_B_FERRY2\nwait,5000\nwalk,6600,1095,0";
    let output = planner.outcome(&claimed, Some(scripted(script)));
    complete(&app, claimed, output).await.unwrap();
    assert!(matches!(changes.try_recv(), Ok(Change::RouteCalculation { actor: 2, character: 1 })));
    let status = format!("/api/characters/1/routes/calculations/{id}");
    let result = request(&api, Some(&viewer), &status, None, false).await.1;
    assert_eq!(result["status"], "ready");
    assert_eq!(result["script"], script);
    assert_eq!(result["preview"]["estimated_gold"], 500);
    assert_eq!(result["preview"]["teleport_steps"][0]["fare"]["reverse_gold"], 700);
    let saved = request(&api, Some(&viewer), "/api/characters/1/routes", Some(json!({
        "name":"Ferry preview","script":script,"fare_source":{"calculation":id}
    })), true).await;
    assert_eq!(saved.0, 200);
    let saved_path = format!("/api/characters/1/routes/{}", saved.1["id"].as_i64().unwrap());
    let saved_route = request(&api, Some(&viewer), &saved_path, None, false).await.1;
    assert_eq!(saved_route["preview"]["estimated_gold"], 500);

    app.db(|db| {
        db.execute("UPDATE native_route_requests SET dispatched=unixepoch()-6", [])?;
        Ok(())
    }).await.unwrap();
    let second = Uuid::new_v4();
    assert_eq!(request(&api, Some(&viewer), calculate, Some(calculation(second, 25001, 6600.0)), true).await.0, 202);
    let claimed = claim(&app, planner.clone()).await.unwrap().unwrap();
    app.db(|db| { db.execute("DELETE FROM sroster_friendgrant", [])?; Ok(()) }).await.unwrap();
    let output = planner.outcome(&claimed, Some(scripted(script)));
    complete(&app, claimed, output).await.unwrap();
    let second_status = format!("/api/characters/1/routes/calculations/{second}");
    assert_eq!(request(&api, Some(&viewer), &second_status, None, false).await.0, 404);
    let state = app.db(move |db| Ok(db.query_row(
        "SELECT status,script FROM native_route_requests WHERE id=?1",
        [second.to_string()], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?)),
    )?)).await.unwrap();
    assert_eq!(state, ("cancelled".into(), None));
}

#[tokio::test]
async fn a_local_route_worker_cannot_return_a_result_from_a_retired_login() {
    let (root, mut app, viewer) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let hash = auth::digest(&credential);
    let at = Utc::now().timestamp() - 5;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let planner = configured(root.path());
    app.job_routes = Some(planner.clone());
    let api = router(app.clone());
    let first = "a".repeat(32);
    let next = "b".repeat(32);
    let report = |at: i64, session: &str| json!({"version":1,"at":at,"server":"Legion","name":"Blade",
        "level":114,"game_account_id":17,"game_session":session,"region":25000,"x":6461.0,"y":1095.0,"z":0.0});
    assert_eq!(publisher(&api, &credential, "/v1/report", report(at, &first)).await.0, 204);
    let id = Uuid::new_v4();
    let queued = request(&api, Some(&viewer), "/api/characters/1/routes/calculate",
        Some(calculation(id, 25001, 6600.0)), true).await;
    assert_eq!(queued.0, 202);
    let claimed = claim(&app, planner.clone()).await.unwrap().unwrap();
    assert_eq!(claimed.session.as_deref(), Some(first.as_str()));
    let output = planner.outcome(&claimed, Some(scripted(
        "walk,6461,1095,0\nwait,5000\nteleport,GATE_NPC_A_FERRY,GATE_NPC_B_FERRY2\nwait,5000\nwalk,6600,1095,0")));
    assert_eq!(output.state, "ready");

    assert_eq!(publisher(&api, &credential, "/v1/report", report(at + 1, &next)).await.0, 204);
    let path = format!("/api/characters/1/routes/calculations/{id}");
    assert_eq!(request(&api, Some(&viewer), &path, None, false).await.1["status"], "cancelled");
    complete(&app, claimed, output).await.unwrap();
    let result = request(&api, Some(&viewer), &path, None, false).await.1;
    assert_eq!(result["status"], "cancelled");
    assert!(result["script"].is_null());
    assert!(result["preview"].is_null());
}

#[tokio::test]
async fn ordered_walking_preview_uses_the_edited_start_and_rejects_ferries_and_skipped_stops() {
    let (root, mut app, viewer) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let hash = auth::digest(&credential);
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [hash])?;
        db.execute("UPDATE sroster_character SET latest=?1 WHERE id=1", [
            json!({"region":25000,"x":6461.0,"y":1095.0,"z":0.0,"radius":66.0,"game_session":"current","route_walk":true}).to_string(),
        ])?;
        Ok(())
    }).await.unwrap();
    let planner = configured(root.path());
    app.job_routes = Some(planner.clone());
    let api = router(app.clone());
    let calculate = "/api/characters/1/routes/calculate";
    let id = Uuid::new_v4();
    let route = json!({"request_id":id,"mode":"walking",
        "itinerary":{"start":{"region":25000,"x":6400,"y":1095,"z":null},
            "stops":[{"region":25001,"x":6550,"y":1095},{"region":25000,"x":6500,"y":1095,"z":10}],
            "training":{"radius":null}},
        "destination":{"region":25001,"x":6600,"y":1095}
    });
    assert_eq!(request(&api, Some(&viewer), calculate, Some(route.clone()), true).await.0, 202);
    let mut reordered = route.clone();
    reordered["itinerary"]["stops"].as_array_mut().unwrap().reverse();
    assert_eq!(request(&api, Some(&viewer), calculate, Some(reordered), true).await.0, 409);
    assert!(publisher(&api, &credential, "/v1/routes/next", json!({"server":"Legion","name":"Blade"})).await.1["route"].is_null());
    let claimed = claim(&app, planner.clone()).await.unwrap().unwrap();
    assert_eq!(claimed.start.xy(), [6400.0, 1095.0]);
    assert_eq!(claimed.start.z, None);
    assert_eq!(claimed.stops.iter().map(|stop| stop.x).collect::<Vec<_>>(), [6550.0, 6500.0]);
    let head = "walk,6400,1095,10";
    let tail = "walk,6600,1095,20";
    let script = format!("{head}\nwalk,6550,1095,10\nwalk,6500,1095,10\n{tail}");
    for invalid in [
        format!("{head}\n{tail}"),
        format!("{head}\nwalk,6500,1095,10\nwalk,6550,1095,10\n{tail}"),
        format!("{head}\nwalk,6550,1095,10\nwalk,6500,1095,40\n{tail}"),
        format!("{head}\nteleport,GATE_NPC_A_FERRY,GATE_NPC_B_FERRY2\nwalk,6550,1095,10\nwalk,6500,1095,10\n{tail}"),
    ] {
        let rejected = planner.outcome(&claimed, Some(scripted(invalid)));
        assert_eq!(rejected.state, "unavailable");
    }
    let output = planner.outcome(&claimed, Some(scripted(script.clone())));
    complete(&app, claimed, output).await.unwrap();
    let status = format!("/api/characters/1/routes/calculations/{id}");
    let result = request(&api, Some(&viewer), &status, None, false).await.1;
    assert_eq!(result["script"], script);
    assert_eq!(result["preview"]["estimated_gold"], 0);
    assert_eq!(result["preview"]["training"], json!({"x":6600.,"y":1095.,"radius":66.}));
}

#[tokio::test]
async fn any_itinerary_validates_transport_and_level_from_the_current_report() {
    let (root, mut app, viewer) = fixture().await;
    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=?1 WHERE id=1", [
            json!({"region":25000,"x":6461.0,"y":1095.0,"z":0.0,"level":20,"game_session":"current"}).to_string(),
        ])?;
        db.execute("INSERT INTO activity_frames(character,at,observations)
            SELECT id,reported_at,'{\"pets\":[]}' FROM sroster_character WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    let planner = configured(root.path());
    app.job_routes = Some(planner.clone());
    let api = router(app.clone());
    let capability = request(&api, Some(&viewer), "/api/characters/1/routes/capabilities", None, false).await.1;
    assert_eq!(capability["outdoor_teleports"], true);
    let id = Uuid::new_v4();
    let mut payload = calculation(id, 25001, 6600.0);
    payload["mode"] = json!("allow_teleports");
    payload["itinerary"] = json!({});
    assert_eq!(request(&api, Some(&viewer), "/api/characters/1/routes/calculate", Some(payload), true).await.0, 202);
    let mut claimed = claim(&app, planner.clone()).await.unwrap().unwrap();
    let route = || Some(scripted("walk,6461,1095,0\nteleport,GATE_CH,GATE_WC\nwalk,6600,1095,0"));
    assert_eq!(claimed.travel.transport, Some(false));
    assert_eq!(planner.outcome(&claimed, route()).state, "ready");
    claimed.travel.transport = None;
    assert_eq!(planner.outcome(&claimed, route()).state, "unavailable");
    claimed.travel.transport = Some(false);
    claimed.travel.level = Some(41);
    assert_eq!(planner.outcome(&claimed, route()).state, "unavailable");
    claimed.travel.level = Some(20);
    let accepted = planner.outcome(&claimed, route());
    app.db(|db| {
        db.execute("DELETE FROM activity_frames WHERE character=1", [])?;
        Ok(())
    }).await.unwrap();
    complete(&app, claimed, accepted).await.unwrap();
    let status = request(&api, Some(&viewer), &format!("/api/characters/1/routes/calculations/{id}"), None, false).await.1;
    assert_eq!(status["status"], "cancelled");
    assert!(status["script"].is_null());
}

#[tokio::test]
async fn any_itinerary_rechecks_live_level_and_transport_without_a_full_report() {
    let (root, mut app, viewer) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let hash = auth::digest(&credential);
    let at = Utc::now().timestamp() - 5;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let planner = configured(root.path());
    app.job_routes = Some(planner.clone());
    let api = router(app.clone());
    let session = "a".repeat(32);
    let report = |at, login: &str| json!({"version":1,"at":at,"server":"Legion","name":"Blade",
        "level":19,"game_account_id":17,"game_session":login,"region":25000,"x":6461.0,"y":1095.0,"z":0.0,
        "job_goods":{"transport_units":8},"activity":{"pets":[{"kind":"transport"}]}});
    let telemetry = |sequence, level, pets: Value| json!({"server":"Legion","name":"Blade","at":at,
        "game_session":session,"sequence":sequence,"teleport":0,"observed_at":at+1,
        "values":{"level":level},"pets":{"rows":pets}});
    let live = "/v1/telemetry/live";
    assert_eq!(publisher(&api, &credential, "/v1/report", report(at, &session)).await.0, 204);

    let id = Uuid::new_v4();
    let mut payload = calculation(id, 25001, 6600.0);
    payload["mode"] = json!("allow_teleports");
    payload["itinerary"] = json!({});
    assert_eq!(request(&api, Some(&viewer), "/api/characters/1/routes/calculate", Some(payload), true).await.0, 202);
    assert_eq!(publisher(&api, &credential, live, telemetry(1, 20, json!([]))).await.0, 204);
    let claimed = claim(&app, planner.clone()).await.unwrap().unwrap();
    assert_eq!(claimed.travel.level, Some(20));
    assert_eq!(claimed.travel.transport, Some(false));
    let output = planner.outcome(&claimed, Some(scripted("walk,6461,1095,0\nteleport,GATE_CH,GATE_WC\nwalk,6600,1095,0")));
    assert_eq!(output.state, "ready");

    let read_state = async || {
        let measurements = app.live_measurements.clone();
        app.db(move |db| {
            let scope = scope(db, 2, 1)?.unwrap();
            travel_state(db, &measurements, &scope, 1)
        }).await.unwrap()
    };
    assert_eq!(publisher(&api, &credential, live, telemetry(2, 20, json!([{"kind":"unknown"}]))).await.0, 204);
    assert_eq!(read_state().await.transport, None);
    assert_eq!(publisher(&api, &credential, live, telemetry(3, 20, Value::Null)).await.0, 204);
    assert_eq!(read_state().await.transport, None);
    assert_eq!(publisher(&api, &credential, live, telemetry(4, 41, json!([{"kind":"horse"}]))).await.0, 204);
    let limited = read_state().await;
    assert_eq!(limited.level, Some(41));
    assert_eq!(limited.transport, Some(false));
    assert_eq!(publisher(&api, &credential, live, telemetry(5, 20, json!([{"kind":"transport"}]))).await.0, 204);
    assert_eq!(publisher(&api, &credential, live, telemetry(4, 41, json!([]))).await.0, 204);
    let transported = read_state().await;
    assert_eq!(transported.level, Some(20));
    assert_eq!(transported.transport, Some(true));
    complete(&app, claimed, output).await.unwrap();
    let status = request(&api, Some(&viewer), &format!("/api/characters/1/routes/calculations/{id}"), None, false).await.1;
    assert_eq!(status["status"], "cancelled");
    assert!(status["script"].is_null());
    assert!(status["preview"].is_null());

    assert_eq!(publisher(&api, &credential, live, telemetry(6, 20, json!([]))).await.0, 204);
    assert_eq!(publisher(&api, &credential, "/v1/report", report(at + 2, &session)).await.0, 204);
    let full = read_state().await;
    assert_eq!(full.level, Some(19));
    assert_eq!(full.transport, Some(true));
}

#[tokio::test]
async fn cave_itineraries_are_scoped_to_the_current_cave_and_keep_the_selected_floor() {
    let (root, mut app, viewer) = fixture().await;
    let caves = root.path().join("caves.json");
    std::fs::write(&caves, json!({"version":1,"server":"Legion","locale":"vSRO","regions":[32769,32770]}).to_string()).unwrap();
    let settings = || Settings {
        python: caves.clone(), planner: caves.clone(),
        datasets: vec![DatasetSettings { server: "Legion".into(), client_assets: root.path().into(),
            ferries: None, teleports: None, caves: Some(caves.clone()), cave_teleports: None }],
    };
    let mut wrong_server = settings();
    wrong_server.datasets[0].server = "Another server".into();
    assert!(Planner::from_settings(wrong_server).is_err());
    let planner = Arc::new(Planner::from_settings(settings()).unwrap());
    app.job_routes = Some(planner.clone());
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
        db.execute("UPDATE sroster_character SET latest=?1 WHERE id=1", [json!({
            "region":32769,"x":-24378.0,"y":2,"z":0,"radius":60,"game_session":"in-cave","route_walk":true
        }).to_string()])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let caps = "/api/characters/1/routes/capabilities";
    assert_eq!(request(&api, None, caps, None, false).await.0, 401);
    assert_eq!(request(&api, Some(&viewer), caps, None, false).await.1,
        json!({"job_ferries":false,"outdoor_walking":false,"outdoor_teleports":false,"cave_walking":true,
               "regional_teleports":false,"cave_regions":[]}));
    let calculate = "/api/characters/1/routes/calculate";
    let id = Uuid::new_v4();
    let route = json!({"request_id":id,"mode":"walking",
        "itinerary":{"start":{"region":32769,"x":-24377,"y":2,"z":null},
            "stops":[{"region":32769,"x":-24372,"y":3,"z":14}],"training":{"radius":null}},
        "destination":{"region":32769,"x":-24368,"y":2}
    });
    let mut wrong_stop = route.clone();
    wrong_stop["itinerary"]["stops"][0]["region"] = json!(32770);
    assert_eq!(request(&api, Some(&viewer), calculate, Some(wrong_stop), true).await.0, 409);
    let mut wrong_mode = route.clone();
    wrong_mode["mode"] = json!("allow_teleports");
    assert_eq!(request(&api, Some(&viewer), calculate, Some(wrong_mode), true).await.0, 409);
    assert_eq!(request(&api, Some(&viewer), calculate, Some(route.clone()), false).await.0, 403);
    assert_eq!(request(&api, Some(&viewer), calculate, Some(route.clone()), true).await.0, 202);
    assert!(publisher(&api, &credential, "/v1/routes/next", json!({"server":"Legion","name":"Blade"})).await.1["route"].is_null());
    let claimed = claim(&app, planner.clone()).await.unwrap().unwrap();
    assert_eq!(claimed.start.xy(), [-24377.0, 2.0]);
    assert_eq!(claimed.start.cave_region(), Some(32769));
    assert_eq!(claimed.start.z, None);
    let script = "walk,32769,-24377,2,0\nwalk,32769,-24372,3,14\nwalk,32769,-24368,2,14";
    let output = |job: &Pending, script: String| planner.outcome(job, Some(scripted(script)));
    for invalid in [
        script.replacen("walk,32769,-24372", "walk,32770,-24372", 1),
        script.replacen("-24372,3,14", "-24372,3,0", 1),
        script.replacen("walk,32769,-24377", "walk,-24377", 1),
        format!("{script}\nwait,1000"),
    ] {
        assert_eq!(output(&claimed, invalid).state, "unavailable");
    }
    let stored = output(&claimed, script.into());
    complete(&app, claimed, stored).await.unwrap();
    let path = format!("/api/characters/1/routes/calculations/{id}");
    let result = request(&api, Some(&viewer), &path, None, false).await.1;
    assert_eq!(result["script"], script);
    assert_eq!(result["preview"]["legs"][0][1]["region"], 32769);
    assert_eq!(result["preview"]["training"]["radius"].as_f64(), Some(60.0));

    app.db(|db| {
        db.execute("UPDATE native_route_requests SET dispatched=unixepoch()-6", [])?;
        Ok(())
    }).await.unwrap();
    let id = Uuid::new_v4();
    let mut next = route;
    next["request_id"] = json!(id);
    assert_eq!(request(&api, Some(&viewer), calculate, Some(next), true).await.0, 202);
    let claimed = claim(&app, planner.clone()).await.unwrap().unwrap();
    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.region',32770) WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    let stored = output(&claimed, script.into());
    complete(&app, claimed, stored).await.unwrap();
    let path = format!("/api/characters/1/routes/calculations/{id}");
    assert_eq!(request(&api, Some(&viewer), &path, None, false).await.1["status"], "cancelled");
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(request(&api, Some(&viewer), caps, None, false).await.0, 404);
    assert_eq!(request(&api, Some(&viewer), &path, None, false).await.0, 404);
}

#[tokio::test]
async fn live_cave_position_selects_local_routes_and_rejects_a_retired_floor() {
    let (root, mut app, viewer) = fixture().await;
    let caves = root.path().join("caves.json");
    std::fs::write(&caves, json!({"version":1,"server":"Legion","locale":"vSRO","regions":[32769]}).to_string()).unwrap();
    let planner = Arc::new(Planner::from_settings(Settings {
        python: caves.clone(), planner: caves.clone(), datasets: vec![DatasetSettings {
            server: "Legion".into(), client_assets: root.path().into(), ferries: None, teleports: None,
            caves: Some(caves), cave_teleports: None,
        }],
    }).unwrap());
    app.job_routes = Some(planner.clone());
    let terrain = json!({"version":1,"tiles":[
        {"server":"Legion","id":"lower","region":32769,"bounds":{"left":-24400,"bottom":0,"right":-24350,"top":50},
         "altitude":{"min":0,"max":9}},
        {"server":"Legion","id":"upper","region":32769,"bounds":{"left":-24400,"bottom":0,"right":-24350,"top":50},
         "altitude":{"min":7,"max":20}}
    ]});
    std::fs::write(root.path().join("manifest.json"), terrain.to_string()).unwrap();
    app.terrain = Some(Arc::new(Terrain::load(root.path()).unwrap()));
    let credential = format!("sroster_{}", auth::random());
    let hash = auth::digest(&credential);
    let at = Utc::now().timestamp() - 5;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let session = "a".repeat(32);
    let caps = "/api/characters/1/routes/capabilities";
    let calculate = "/api/characters/1/routes/calculate";
    let report = |at, position: Value| {
        let mut body = json!({"version":1,"at":at,"server":"Legion","name":"Blade","level":114,
            "game_account_id":17,"game_session":session});
        body.as_object_mut().unwrap().extend(position.as_object().unwrap().clone());
        body
    };
    let observe = async |sequence, x, z| {
        publisher(&api, &credential, "/v1/telemetry/live", json!({"server":"Legion","name":"Blade","at":at,
            "game_session":session,"sequence":sequence,"teleport":1,"observed_at":at+1,
            "position":{"region":32769,"x":x,"y":2,"z":z}})).await.0
    };
    let route = |id, itinerary| json!({"request_id":id,"mode":"walking","itinerary":itinerary,
        "destination":{"region":32769,"x":-24368,"y":2,"z":null}});
    let destination = |id| format!("/api/characters/1/routes/calculations/{id}");

    let outdoors = json!({"region":25000,"x":6461,"y":1095,"z":0});
    assert_eq!(publisher(&api, &credential, "/v1/report", report(at, outdoors.clone())).await.0, 204);
    assert_eq!(request(&api, Some(&viewer), caps, None, false).await.1["cave_walking"], false);
    let first = Uuid::new_v4();
    assert_eq!(request(&api, Some(&viewer), calculate, Some(route(first, json!({}))), true).await.0, 409);
    assert_eq!(observe(1, -24378, 2).await, 204);
    assert_eq!(request(&api, Some(&viewer), caps, None, false).await.1["cave_walking"], true);
    assert_eq!(request(&api, Some(&viewer), calculate, Some(route(first, json!({}))), true).await.0, 202);
    assert_eq!(observe(2, -24376, 3).await, 204);
    let claimed = claim(&app, planner.clone()).await.unwrap().unwrap();
    assert_eq!(claimed.start.regional_position(), (32769, [-24376.0, 2.0], Some(3.0)));
    assert_eq!(claimed.cave.as_ref().unwrap().floor, Some([-3.0, 9.0]));
    let output = planner.outcome(&claimed, Some(scripted("walk,32769,-24376,2,3\nwalk,32769,-24368,2,3")));
    assert_eq!(output.state, "ready");
    assert_eq!(observe(3, -24374, 4).await, 204);
    complete(&app, claimed, output).await.unwrap();
    assert_eq!(request(&api, Some(&viewer), &destination(first), None, false).await.1["status"], "ready");

    app.db(move |db| {
        db.execute("UPDATE native_route_requests SET dispatched=unixepoch()-6 WHERE id=?1", [first.to_string()])?;
        Ok(())
    }).await.unwrap();
    let second = Uuid::new_v4();
    let edited = json!({"start":{"region":32769,"x":-24382,"y":2,"z":2}});
    assert_eq!(request(&api, Some(&viewer), calculate, Some(route(second, edited)), true).await.0, 202);
    let claimed = claim(&app, planner.clone()).await.unwrap().unwrap();
    assert_eq!(claimed.start.regional_position(), (32769, [-24382.0, 2.0], Some(2.0)));
    let output = planner.outcome(&claimed, Some(scripted("walk,32769,-24382,2,2\nwalk,32769,-24368,2,2")));
    assert_eq!(output.state, "ready");
    assert_eq!(observe(4, -24374, 12).await, 204);
    complete(&app, claimed, output).await.unwrap();
    let cancelled = request(&api, Some(&viewer), &destination(second), None, false).await.1;
    assert_eq!(cancelled["status"], "cancelled");
    assert!(cancelled["script"].is_null());
    assert!(cancelled["preview"].is_null());

    assert_eq!(publisher(&api, &credential, "/v1/report", report(at + 2, outdoors)).await.0, 204);
    assert_eq!(request(&api, Some(&viewer), caps, None, false).await.1["cave_walking"], false);
}

#[tokio::test]
async fn regional_routes_verify_gate_positions_and_cancel_a_changed_travel_state() {
    let (root, mut app, viewer) = fixture().await;
    let nav = root.path().join("navmesh");
    std::fs::create_dir(&nav).unwrap();
    for name in ["object.ifo", "nv_61a8.nvm"] {
        std::fs::write(nav.join(name), b"").unwrap();
    }
    let caves = root.path().join("caves.json");
    std::fs::write(&caves, json!({"version":1,"server":"Legion","locale":"vSRO","regions":[32769,32770],
        "labels":[{"region":32769,"name":"Native cave area"},{"region":32770,"name":"Current cave area"}]
    }).to_string()).unwrap();
    let regionals = root.path().join("regional.json");
    let outdoor = json!({"region":25000,"x":6470,"y":1095,"z":0});
    let interior = json!({"region":32769,"x":-24378,"y":2,"z":0});
    std::fs::write(&regionals, json!({
        "version":1,"server":"Legion","locale":"vSRO","kind":"cave_teleports",
        "stations":[
            {"id":1,"code":"GATE_OUT","name":"Outdoor gate","boarding":outdoor,"arrival":outdoor},
            {"id":2,"code":"GATE_CAVE_06x01-bldg2","name":"Native cave gate","arrival":interior,
             "boarding":{"region":32769,"x":-24380,"y":2,"z":0}},
            {"id":3,"code":"GATE_EVENT","name":"Event entry","crossings":[
                {"approach":{"region":32770,"x":-24184,"y":2,"z":0},
                 "trigger":{"region":32770,"x":-24183.8,"y":2,"z":0}}]}
        ],
        "links":[
            {"source":1,"destination":2,"gold":500,"without_job_transport":true,"level":{"minimum":80,"maximum":999}},
            {"source":2,"destination":1,"gold":750,"without_job_transport":true},
            {"source":3,"destination":2,"gold":0,"without_job_transport":false}
        ]
    }).to_string()).unwrap();
    let planner = Arc::new(Planner::from_settings(Settings {
        python: caves.clone(), planner: caves.clone(),
        datasets: vec![DatasetSettings { server: "Legion".into(), client_assets: root.path().into(),
            ferries: None, teleports: None, caves: Some(caves), cave_teleports: Some(regionals) }],
    }).unwrap());
    app.job_routes = Some(planner.clone());
    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=?1 WHERE id=1", [json!({
            "region":25000,"x":6461,"y":1095,"z":0,"game_session":"current","level":100
        }).to_string()])?;
        db.execute("INSERT INTO activity_frames(character,at,observations)
            SELECT id,reported_at,'{\"pets\":[]}' FROM sroster_character WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let caps = request(&api, Some(&viewer), "/api/characters/1/routes/capabilities", None, false).await.1;
    assert_eq!(caps["regional_teleports"], true);
    assert_eq!(caps["cave_regions"], json!([
        {"region":32769,"name":"Native cave area"},{"region":32770,"name":"Current cave area"},
    ]));

    let id = Uuid::new_v4();
    let input = json!({"request_id":id,"mode":"allow_teleports",
        "itinerary":{"stops":[{"region":32769,"x":-24376,"y":2,"z":0}]},
        "destination":{"region":32769,"x":-24370,"y":2,"z":null}});
    let calculate = "/api/characters/1/routes/calculate";
    let mut wrong = input.clone();
    wrong["destination"]["region"] = json!(32771);
    assert_eq!(request(&api, Some(&viewer), calculate, Some(wrong), true).await.0, 409);
    assert_eq!(request(&api, Some(&viewer), calculate, Some(input.clone()), true).await.0, 202);
    let claimed = claim(&app, planner.clone()).await.unwrap().unwrap();
    assert!(claimed.regional);
    assert_eq!(claimed.travel.level, Some(100));
    let script = concat!("walk,6461,1095,0\nwalk,6470,1095,0\nwait,5000\n",
        "teleport,GATE_OUT,GATE_CAVE_06x01-bldg2\nwait,5000\nwalk,32769,-24378,2,0\n",
        "walk,32769,-24376,2,0\nwalk,32769,-24370,2,0");
    let outcome = |job: &Pending, script: String| planner.outcome(job,
        Some(scripted(script)));
    for invalid in [
        script.replacen("walk,6470,1095,0", "walk,6471,1095,0", 1),
        script.replacen("walk,32769,-24378,2,0", "walk,32769,-24377,2,0", 1),
        script.replacen("walk,32769,-24376,2,0", "walk,32770,-24376,2,0", 1),
        script.replacen("teleport,GATE_OUT,GATE_CAVE_06x01-bldg2\n", "", 1),
    ] {
        assert_eq!(outcome(&claimed, invalid).state, "unavailable");
    }
    let stored = outcome(&claimed, script.into());
    complete(&app, claimed, stored).await.unwrap();
    let path = format!("/api/characters/1/routes/calculations/{id}");
    let result = request(&api, Some(&viewer), &path, None, false).await.1;
    assert_eq!(result["script"], script);
    assert_eq!(result["preview"]["estimated_gold"], 500);
    assert_eq!(result["preview"]["teleport_steps"][0]["fare"]["destination_name"], "Native cave gate");
    assert!(result["preview"]["teleport_steps"][0]["fare"].get("reverse_gold").is_none());

    app.db(|db| {
        db.execute("UPDATE native_route_requests SET dispatched=unixepoch()-6", [])?;
        Ok(())
    }).await.unwrap();
    let new_id = Uuid::new_v4();
    let mut next = input;
    next["request_id"] = json!(new_id);
    assert_eq!(request(&api, Some(&viewer), calculate, Some(next), true).await.0, 202);
    let claimed = claim(&app, planner.clone()).await.unwrap().unwrap();
    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.level',70) WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    let stored = outcome(&claimed, script.into());
    complete(&app, claimed, stored).await.unwrap();
    let path = format!("/api/characters/1/routes/calculations/{new_id}");
    assert_eq!(request(&api, Some(&viewer), &path, None, false).await.1["status"], "cancelled");

    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.region',32770,'$.x',-24184,'$.y',2) WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    let caps = request(&api, Some(&viewer), "/api/characters/1/routes/capabilities", None, false).await.1;
    assert_eq!(caps["cave_regions"], json!([
        {"region":32769,"name":"Native cave area"},{"region":32770,"name":"Current cave area"},
    ]));
}

#[tokio::test]
async fn walk_on_preview_checks_mixed_crossings_and_separates_legs_inside_one_cave() {
    let (root, mut app, viewer) = fixture().await;
    let nav = root.path().join("navmesh");
    std::fs::create_dir(&nav).unwrap();
    for name in ["object.ifo", "nv_61a8.nvm"] {
        std::fs::write(nav.join(name), b"").unwrap();
    }
    let caves = root.path().join("caves.json");
    std::fs::write(&caves, json!({"version":1,"server":"Legion","locale":"vSRO","regions":[32769]}).to_string()).unwrap();
    let regionals = root.path().join("regional.json");
    let indoor = |x: f64| json!({"region":32769,"x":x,"y":2,"z":0});
    let upper = |x: f64| json!({"region":32769,"x":x,"y":2,"z":20});
    let outdoor = |x: f64| json!({"region":25000,"x":x,"y":1095,"z":0});
    let approach = indoor(-24380.);
    let trigger = indoor(-24379.8);
    let arrival = upper(-24350.);
    let boarding = upper(-24348.);
    let crossing = json!({"approach":approach,"trigger":trigger,"rim":[
        {"region":32769,"x":-24379.9,"y":1,"z":0},{"region":32769,"x":-24379.9,"y":3,"z":0}
    ]});
    std::fs::write(&regionals, json!({
        "version":1,"server":"Legion","locale":"vSRO","kind":"cave_teleports",
        "stations":[
            {"id":1,"code":"GATE_EVENT","name":"Cell entrance","crossings":[crossing]},
            {"id":2,"code":"GATE_JINSI_06x01-bldg2","name":"Inner room","arrival":arrival,"boarding":boarding},
            {"id":3,"code":"GATE_OUT","name":"Outdoor gate","arrival":outdoor(6470.)}
        ],
        "links":[
            {"source":1,"destination":2,"gold":100,"without_job_transport":false,
             "level":{"minimum":80,"maximum":999},"replays":[{"crossing":crossing,
                "start":approach,"enter":indoor(-24379.5),"waits":[3200,4300],"arrival":arrival}]},
            {"source":2,"destination":3,"gold":300,"without_job_transport":false}
        ]
    }).to_string()).unwrap();
    let planner = Arc::new(Planner::from_settings(Settings {
        python: caves.clone(), planner: caves.clone(),
        datasets: vec![DatasetSettings { server: "Legion".into(), client_assets: root.path().into(),
            ferries: None, teleports: None, caves: Some(caves), cave_teleports: Some(regionals) }],
    }).unwrap());
    app.job_routes = Some(planner.clone());
    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=?1 WHERE id=1", [json!({
            "region":32769,"x":-24390,"y":2,"z":0,"game_session":"current","level":100,"radius":75
        }).to_string()])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let id = Uuid::new_v4();
    let input = json!({"request_id":id,"mode":"allow_teleports",
        "itinerary":{"stops":[indoor(-24385.)],"training":{"radius":null}},"destination":outdoor(6475.)});
    let calculate = "/api/characters/1/routes/calculate";
    assert_eq!(request(&api, Some(&viewer), calculate, Some(input.clone()), true).await.0, 202);
    let claimed = claim(&app, planner.clone()).await.unwrap().unwrap();
    let inspection = json!({"start":indoor(-24390.),"steps":[
        {"kind":"walk","point":indoor(-24385.)},
        {"kind":"walk","point":approach},
        {"kind":"walk_on","source":{"code":"GATE_EVENT","name":"Ignored worker name"},
         "destination":{"code":"GATE_JINSI_06x01-bldg2"},"approach":approach,"trigger":trigger,"arrival":arrival,"gold":999},
        {"kind":"walk","point":boarding},
        {"kind":"teleport","source":{"code":"GATE_JINSI_06x01-bldg2"},"destination":{"code":"GATE_OUT"},"arrival":outdoor(6470.)},
        {"kind":"walk","point":outdoor(6475.)}
    ]});
    let reply = |body: Value| serde_json::from_value(json!({"status":"ready","inspection":body})).ok();
    for (field, misleading) in [
        ("trigger", indoor(-24379.7)), ("arrival", indoor(-24360.)),
        ("approach", indoor(-24380.1)), ("destination", json!({"code":"GATE_OUT"})),
    ] {
        let mut invalid = inspection.clone();
        invalid["steps"][2][field] = misleading;
        assert_eq!(planner.outcome(&claimed, reply(invalid)).state, "unavailable");
    }
    let mut missing_stop = inspection.clone();
    missing_stop["steps"][0]["point"] = indoor(-24386.);
    assert_eq!(planner.outcome(&claimed, reply(missing_stop)).state, "unavailable");
    let stored = planner.outcome(&claimed, reply(inspection.clone()));
    assert_eq!(stored.state, "ready");
    complete(&app, claimed, stored).await.unwrap();
    let path = format!("/api/characters/1/routes/calculations/{id}");
    let result = request(&api, Some(&viewer), &path, None, false).await.1;
    assert_eq!(result["status"], "ready");
    assert!(result["script"].is_null());
    let preview = &result["preview"];
    assert_eq!(preview["preview_only"], true);
    assert_eq!(preview["legs"].as_array().unwrap().len(), 3);
    assert_eq!(preview["legs"][0][2]["x"], -24380.);
    assert_eq!(preview["legs"][1][0]["x"], -24350.);
    assert_eq!(preview["distance"], 17.);
    assert_eq!(preview["wait_ms"], 10000);
    assert_eq!(preview["estimated_gold"], 400);
    assert_eq!(preview["training"]["radius"], 75.);
    assert_eq!(preview["teleport_steps"][0]["walk_on_trigger"]["region"], 32769);
    assert_eq!(preview["teleport_steps"][0]["walk_on_arrival"], preview["legs"][1][0]);
    assert_eq!(preview["teleport_steps"][0]["walk_on_arrival"]["z"], 20.);
    assert_eq!(preview["teleport_steps"][0]["fare"]["source_name"], "Cell entrance");
    assert_eq!(preview["teleport_steps"][0]["fare"]["gold"], 100);
    assert!(preview["teleport_steps"][1].get("walk_on_trigger").is_none());
    assert!(preview["teleport_steps"][1].get("walk_on_arrival").is_none());
    app.db(move |db| {
        db.execute("UPDATE native_route_requests SET walk_on_preview=json_remove(walk_on_preview,
            '$.teleport_steps[0].walk_on_arrival') WHERE id=?1", [id.to_string()])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(request(&api, Some(&viewer), &path, None, false).await.1["preview"]["teleport_steps"], preview["teleport_steps"]);

    app.db(|db| {
        db.execute("UPDATE native_route_requests SET dispatched=unixepoch()-6", [])?;
        Ok(())
    }).await.unwrap();
    let recorded_id = Uuid::new_v4();
    let mut replay_request = input.clone();
    replay_request["request_id"] = json!(recorded_id);
    replay_request["itinerary"]["stops"] = json!([indoor(-24385.), boarding]);
    replay_request["itinerary"]["training"]["radius"] = json!(75);
    assert_eq!(request(&api, Some(&viewer), calculate, Some(replay_request), true).await.0, 202);
    let claimed = claim(&app, planner.clone()).await.unwrap().unwrap();
    let script = concat!("walk,32769,-24390,2,0\nwalk,32769,-24385,2,0\nwalk,32769,-24380,2,0\n",
        "walk,32769,-24379.5,2,0\nwait,3200\nwait,4300\nwalk,32769,-24350,2,20\n",
        "walk,32769,-24348,2,20\nwait,5000\nteleport,GATE_JINSI_06x01-bldg2,GATE_OUT\nwait,5000\n",
        "walk,6470,1095,0\nwalk,6475,1095,0");
    let metadata = json!({"approach_line":3,"entry_line":4,"arrival_line":7,
        "source":"GATE_EVENT","destination":"GATE_JINSI_06x01-bldg2"});
    let recorded = |script: &str, step: Value| serde_json::from_value(json!({
        "status":"ready","script":script,"walk_on_steps":[step]
    })).ok();
    let mut wrong_direction = metadata.clone();
    wrong_direction["destination"] = json!("GATE_OUT");
    let mut missing_arrival = metadata.clone();
    missing_arrival["arrival_line"] = json!(8);
    for invalid in [
        Some(scripted(script)),
        recorded(script, wrong_direction),
        recorded(script, missing_arrival),
        recorded(&script.replace("wait,4300", "wait,4301"), metadata.clone()),
        recorded(&script.replace("-24379.5,2,0", "-24379.5,2,4"), metadata.clone()),
    ] {
        assert_eq!(planner.outcome(&claimed, invalid).state, "unavailable");
    }
    let stored = planner.outcome(&claimed, recorded(script, metadata.clone()));
    assert_eq!(stored.state, "ready");
    complete(&app, claimed, stored).await.unwrap();
    let replay_path = format!("/api/characters/1/routes/calculations/{recorded_id}");
    let result = request(&api, Some(&viewer), &replay_path, None, false).await.1;
    assert_eq!(result["script"], script);
    let preview = &result["preview"];
    assert!(preview.get("preview_only").is_none());
    assert_eq!(preview["legs"].as_array().unwrap().len(), 3);
    assert_eq!(preview["legs"][0][2]["x"], -24380.);
    assert_eq!(preview["legs"][1][0]["x"], -24350.);
    let trigger_x = preview["teleport_steps"][0]["walk_on_trigger"]["x"].as_f64().unwrap();
    assert!((trigger_x + 24379.9).abs() < 0.001);
    assert_eq!(preview["teleport_steps"][0]["walk_on_arrival"], preview["legs"][1][0]);
    assert_eq!(preview["teleport_steps"][0]["walk_on_arrival"]["line"], 7);
    assert_eq!(preview["wait_ms"], 17500);
    assert_eq!(preview["estimated_gold"], 400);

    let library = "/api/characters/1/routes";
    let (_, pasted) = request(&api, Some(&viewer), library,
        Some(json!({"name":"Mixed route","script":script})), true).await;
    let fare_source = json!({"calculation":recorded_id});
    let (_, saved) = request(&api, Some(&viewer), library,
        Some(json!({"name":"Mixed route","script":script,"fare_source":fare_source})), true).await;
    assert_eq!(saved["id"], pasted["id"]);
    let saved_id = saved["id"].as_i64().unwrap();
    let loaded = request(&api, Some(&viewer), &format!("{library}/{saved_id}"), None, false).await.1;
    assert_eq!(loaded["script"], script);
    assert_eq!(loaded["preview"]["legs"], preview["legs"]);
    assert_eq!(loaded["preview"]["teleport_steps"][0]["walk_on_arrival"], preview["legs"][1][0]);
    assert_eq!(loaded["preview"]["estimated_gold"], 400);
    assert_eq!(loaded["preview"]["fare_estimate"]["source"], json!({"library":saved_id}));
    assert_eq!(loaded["training_compatible"], true);
    for source in [fare_source, json!({"library":saved_id}), json!({"calculation":id})] {
        assert_eq!(request(&api, Some(&viewer), &format!("{library}/reverse"),
            Some(json!({"script":script,"fare_source":source})), true).await.0, 409);
    }

    app.db(|db| {
        db.execute("UPDATE native_route_requests SET dispatched=unixepoch()-6", [])?;
        Ok(())
    }).await.unwrap();
    let reverse_id = Uuid::new_v4();
    let reverse = format!("{library}/reverse");
    let reverse_input = json!({"script":script,"fare_source":{"library":saved_id},"request_id":reverse_id});
    for _ in 0..2 {
        let (status, receipt) = request(&api, Some(&viewer), &reverse, Some(reverse_input.clone()), true).await;
        assert_eq!(status, 202);
        assert_eq!(receipt["id"], json!(reverse_id));
    }
    let return_job = claim(&app, planner.clone()).await.unwrap().unwrap();
    assert!(return_job.regional);
    assert_eq!(return_job.start.x, 6475.);
    assert_eq!(return_job.start.region, 25000);
    assert_eq!(return_job.stops.iter().map(|point| point.x).collect::<Vec<_>>(), [-24348., -24385.]);
    assert_eq!(return_job.destination.x, -24390.);
    assert_eq!(return_job.destination.region, 32769);
    let return_training: u16 = app.db(move |db| Ok(db.query_row(
        "SELECT json_extract(itinerary,'$.training.radius') FROM native_route_requests WHERE id=?1",
        [reverse_id.to_string()], |row| row.get(0),
    )?)).await.unwrap();
    assert_eq!(return_training, 75);
    assert_eq!(planner.outcome(&return_job, recorded(script, metadata.clone())).state, "unavailable");
    let one_way = serde_json::from_value(json!({"status":"no_path"})).ok();
    let result = planner.outcome(&return_job, one_way);
    complete(&app, return_job, result).await.unwrap();
    let result = request(&api, Some(&viewer),
        &format!("/api/characters/1/routes/calculations/{reverse_id}"), None, false).await.1;
    assert_eq!(result["status"], "no_path");
    assert!(result["script"].is_null());

    app.db(|db| {
        db.execute("UPDATE native_route_requests SET dispatched=unixepoch()-6", [])?;
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.level',70) WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    let mut retry = input;
    retry["request_id"] = json!(Uuid::new_v4());
    assert_eq!(request(&api, Some(&viewer), calculate, Some(retry), true).await.0, 202);
    let claimed = claim(&app, planner.clone()).await.unwrap().unwrap();
    assert_eq!(planner.outcome(&claimed, reply(inspection)).state, "unavailable");
    assert_eq!(planner.outcome(&claimed, recorded(script, metadata)).state, "unavailable");
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(request(&api, Some(&viewer), &path, None, false).await.0, 404);
}
