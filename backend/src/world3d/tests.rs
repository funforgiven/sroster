use crate::{auth, router, tests::fixture, world3d::World3d};
use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use tower::ServiceExt;

async fn json_body(response: axum::response::Response) -> (StatusCode, Value) {
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 2 * 1024 * 1024).await.unwrap();
    let value = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    (status, value)
}

#[tokio::test]
async fn viewer3d_preferences_persist_validate_sync_idle_and_reset() {
    let (_tmp, app, viewer) = fixture().await;
    let api = router(app.clone());

    let (status, initial) = json_body(
        api.clone()
            .oneshot(
                Request::get("/api/preferences/viewer3d")
                    .header("cookie", format!("sroster_session={viewer}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(initial["revision"], 0);
    assert_eq!(initial["settings"]["graphic_quality"], "middle");
    assert_eq!(initial["settings"]["shadow_detail"], "nothing");
    assert_eq!(initial["settings"]["background_sight_range"], 3);
    assert_eq!(initial["settings"]["character_sight_range"], 3);
    assert_eq!(initial["settings"]["show_fps"], false);
    assert_eq!(initial["idle"]["minutes"], 15);

    // Invalid sight range rejected with 400
    let mut bad = initial["settings"].clone();
    bad["background_sight_range"] = json!(6);
    let (status, _) = json_body(
        api.clone()
            .oneshot(
                Request::put("/api/preferences/viewer3d")
                    .header("cookie", format!("sroster_session={viewer}"))
                    .header("x-csrf-token", "fixture-csrf")
                    .header("content-type", "application/json")
                    .body(Body::from(json!({"revision": 0, "settings": bad}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Save custom settings + idle pause sync
    let mut next = initial["settings"].clone();
    next["graphic_quality"] = json!("high");
    next["shadow_detail"] = json!("detail");
    next["bloom_effect"] = json!(true);
    next["softer_glow"] = json!(true);
    next["show_fps"] = json!(true);
    next["show_guild_name"] = json!(false);
    next["mist_in_valleys"] = json!(true);
    next["light_follows_clock"] = json!(true);
    next["steadier_camera"] = json!(true);
    next["finer_character_lighting"] = json!(true);
    next["remember_open_consent"] = json!(true);

    let (status, saved) = json_body(
        api.clone()
            .oneshot(
                Request::put("/api/preferences/viewer3d")
                    .header("cookie", format!("sroster_session={viewer}"))
                    .header("x-csrf-token", "fixture-csrf")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({"revision": 0, "settings": next, "pause_minutes": 30}).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(saved["revision"], 1);
    assert_eq!(saved["settings"]["bloom_effect"], true);
    assert_eq!(saved["settings"]["show_fps"], true);
    assert_eq!(saved["settings"]["show_guild_name"], false);
    assert_eq!(saved["idle"]["minutes"], 30);

    // Map preferences shares the same idle timer
    let (status, map_prefs) = json_body(
        api.clone()
            .oneshot(
                Request::get("/api/map/preferences")
                    .header("cookie", format!("sroster_session={viewer}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(map_prefs["idle"]["minutes"], 30);

    // Stale revision rejected with 409
    let (status, _) = json_body(
        api.clone()
            .oneshot(
                Request::put("/api/preferences/viewer3d")
                    .header("cookie", format!("sroster_session={viewer}"))
                    .header("x-csrf-token", "fixture-csrf")
                    .header("content-type", "application/json")
                    .body(Body::from(json!({"revision": 0, "settings": next}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Reset restores defaults while keeping remember_open_consent unless reset_consent=true
    let (status, reset) = json_body(
        api.clone()
            .oneshot(
                Request::post("/api/preferences/viewer3d/reset")
                    .header("cookie", format!("sroster_session={viewer}"))
                    .header("x-csrf-token", "fixture-csrf")
                    .header("content-type", "application/json")
                    .body(Body::from(json!({"revision": 1}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(reset["revision"], 2);
    assert_eq!(reset["settings"]["graphic_quality"], "middle");
    assert_eq!(reset["settings"]["show_fps"], false);
    assert_eq!(reset["settings"]["remember_open_consent"], true);
    assert_eq!(reset["idle"]["minutes"], 15);
}

#[tokio::test]
async fn scene_enforces_access_real_vs_approximate_appearance_and_live_frames() {
    let (_tmp, app, friend_token) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let outsider_token = auth::random();
    let outsider_hash = auth::digest(&outsider_token);
    let now = chrono::Utc::now().timestamp();

    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
        // Add an outsider user (id=3) and a second character owned by owner (id=2, unshared with friend!)
        // plus a third character (id=3) explicitly shared with friend.
        db.execute_batch(
            "INSERT INTO sroster_player(id,issuer,subject,display_name,friend_code)
               VALUES(3,'issuer','outsider','Outsider','3333');
             INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
               VALUES(2,'SecretWiz','Legion',1,1,CURRENT_TIMESTAMP,unixepoch(),'{\"level\":112,\"region\":25038,\"x\":6410,\"y\":1105,\"z\":5,\"role\":\"Wizard\",\"weapon\":\"Staff\"}','[]'),
                     (3,'SharedBard','Legion',1,1,CURRENT_TIMESTAMP,unixepoch(),'{\"level\":113,\"region\":25038,\"x\":6415,\"y\":1100,\"z\":5,\"role\":\"Bard\",\"weapon\":\"Harp\"}','[]');
             INSERT INTO sroster_friendgrant(access,character_id,grantee_id) VALUES('read',3,2);
             INSERT INTO inventory_containers(character,kind,installation,account,at,contents,changed_at)
               VALUES(1,'equipment',1,NULL,unixepoch(),'{\"size\":13,\"items\":[{\"slot\":6,\"name\":\"Dragon Blade\",\"plus\":10,\"code\":\"ITEM_CH_BLADE_11_C_RARE\",\"facts\":{\"rare\":true}}]}',unixepoch()),
                     (2,'equipment',1,NULL,unixepoch(),'{\"size\":13,\"items\":[{\"slot\":6,\"name\":\"Secret Sun Staff\",\"plus\":12}]}',unixepoch()),
                     (3,'equipment',1,NULL,unixepoch(),'{\"size\":13,\"items\":[{\"slot\":6,\"name\":\"Shared Harp\",\"plus\":9}]}',unixepoch());",
        )?;
        db.execute(
            "UPDATE sroster_character SET reported_at=?1, latest=?2 WHERE id=1",
            rusqlite::params![
                now,
                json!({
                    "level": 115,
                    "hp": 42000,
                    "hp_max": 45000,
                    "mp": 18000,
                    "mp_max": 20000,
                    "xp": 500000,
                    "max_xp": 1000000,
                    "region": 25038,
                    "x": 6400.0,
                    "y": 1100.0,
                    "z": 5.0,
                    "role": "Blade",
                    "guild": "Legionaries",
                    "weapon": "Dragon Blade",
                    "shield": "Dragon Shield",
                    "botting": false,
                    "bot_controls": true,
                    "walk_controls": true,
                    "teleport_controls": true,
                    "buffs": ["Fire Shield", "Ghost Walk"]
                })
                .to_string()
            ],
        )?;
        db.execute(
            "INSERT INTO web_sessions VALUES(?1,3,'outsider-csrf',unixepoch()+600)",
            [outsider_hash],
        )?;
        Ok(())
    })
    .await
    .unwrap();

    let api = router(app.clone());

    // Anonymous rejected 401
    let (status, _) = json_body(
        api.clone()
            .oneshot(Request::get("/api/characters/1/3d/scene").body(Body::empty()).unwrap())
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Outsider rejected 404
    let (status, _) = json_body(
        api.clone()
            .oneshot(
                Request::get("/api/characters/1/3d/scene")
                    .header("cookie", format!("sroster_session={outsider_token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Friend sends live heartbeat -> publisher polls & submits live frame including SecretWiz (unshared) & SharedBard (shared)
    let (status, hb) = json_body(
        api.clone()
            .oneshot(
                Request::post("/api/characters/1/3d/live")
                    .header("cookie", format!("sroster_session={friend_token}"))
                    .header("x-csrf-token", "fixture-csrf")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(hb["active"], true);

    let (status, claim) = json_body(
        api.clone()
            .oneshot(
                Request::post("/v1/3d/live/next")
                    .header("authorization", format!("Bearer {credential}"))
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({"at": now, "server": "Legion", "name": "Blade"}).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let claim_id = claim["claim"].as_i64().unwrap();

    let (status, _) = json_body(
        api.clone()
            .oneshot(
                Request::post("/v1/3d/frame")
                    .header("authorization", format!("Bearer {credential}"))
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "at": now,
                            "server": "Legion",
                            "name": "Blade",
                            "claim": claim_id,
                            "scene": {
                                "x": 6402.0,
                                "y": 1102.0,
                                "z": 5.0,
                                "region": 25038,
                                "heading": 1.2,
                                "players": [
                                    {"name": "SecretWiz", "region": 25038, "x": 6410.0, "y": 1105.0, "race": "european", "last_skill": "Meteor"},
                                    {"name": "SharedBard", "region": 25038, "x": 6415.0, "y": 1100.0, "race": "european"}
                                ],
                                "monsters": [
                                    {"uid": 500, "name": "Niya Sniper", "level": 108, "region": 25038, "x": 6420.0, "y": 1110.0, "z": 5.0, "hp": 12000, "hp_max": 20000, "kind": "champion"}
                                ],
                                "npcs": [
                                    {"uid": 700, "name": "Grocery Trader", "region": 25038, "x": 6390.0, "y": 1095.0, "stall": false}
                                ],
                                "teleports": [
                                    {"source_id": 101, "name": "Jangan Gate", "region": 25038, "x": 6405.0, "y": 1090.0, "destinations": [{"id": 202, "name": "Donwhang", "gold": 500}]}
                                ]
                            }
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    // Friend reads scene: Blade & SharedBard have real worn gear; SecretWiz MUST be approximate with null equipment!
    let (status, scene) = json_body(
        api.clone()
            .oneshot(
                Request::get("/api/characters/1/3d/scene")
                    .header("cookie", format!("sroster_session={friend_token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(scene["character"]["appearance"], "real");
    assert_eq!(scene["character"]["equipment"][0]["name"], "Dragon Blade");
    assert_eq!(scene["capabilities"]["can_walk"], false); // read-only friend!
    assert_eq!(scene["capabilities"]["can_teleport"], false);
    assert_eq!(scene["npcs"][0]["interactive"], false);

    let players = scene["players"].as_array().unwrap();
    let secret = players.iter().find(|p| p["name"] == "SecretWiz").unwrap();
    assert_eq!(secret["appearance"], "approximate");
    assert!(secret["equipment"].is_null());
    assert_eq!(secret["last_skill"], "Meteor");

    let shared = players.iter().find(|p| p["name"] == "SharedBard").unwrap();
    assert_eq!(shared["appearance"], "real");
    assert_eq!(shared["equipment"][0]["name"], "Shared Harp");
}

#[tokio::test]
async fn walk_to_and_use_teleport_enforce_permissions_stopped_bot_and_observed_portal() {
    let (_tmp, app, friend_token) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let now = chrono::Utc::now().timestamp();

    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
        db.execute(
            "UPDATE sroster_character SET reported_at=?1, latest=?2 WHERE id=1",
            rusqlite::params![
                now,
                json!({
                    "level": 115,
                    "region": 25038,
                    "x": 6400.0,
                    "y": 1100.0,
                    "z": 5.0,
                    "botting": true,
                    "dead": false,
                    "bot_controls": true,
                    "walk_controls": true,
                    "teleport_controls": true
                })
                .to_string()
            ],
        )?;
        // Seed live 3D frame with one usable teleport
        db.execute(
            "INSERT INTO world3d_frames(character,installation,account,report_at,claim,at,scene)
             VALUES(1,1,NULL,?1,1,?1,?2)",
            rusqlite::params![
                now,
                json!({
                    "teleports": [{
                        "source_id": 101,
                        "name": "Jangan Gate",
                        "region": 25038,
                        "x": 6405.0,
                        "y": 1095.0,
                        "destinations": [{"id": 202, "name": "Donwhang", "gold": 500}]
                    }]
                })
                .to_string()
            ],
        )?;
        Ok(())
    })
    .await
    .unwrap();

    let api = router(app.clone());
    let queue = async |action: &str, parameters: Value| {
        api.clone()
            .oneshot(
                Request::post("/api/characters/1/commands")
                    .header("cookie", format!("sroster_session={friend_token}"))
                    .header("x-csrf-token", "fixture-csrf")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({"action": action, "request_id": uuid::Uuid::new_v4(), "parameters": parameters})
                            .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap()
            .status()
    };

    // Read-only friend cannot walk or teleport (404 hidden)
    assert_eq!(
        queue("walk_to", json!({"expected_region": 25038, "x": 6410.0, "y": 1105.0})).await,
        StatusCode::NOT_FOUND
    );

    // Upgrade friend to play
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    })
    .await
    .unwrap();

    // Bot is running -> walk_to rejected with 409!
    assert_eq!(
        queue("walk_to", json!({"expected_region": 25038, "x": 6410.0, "y": 1105.0})).await,
        StatusCode::CONFLICT
    );

    // Stop bot -> excessive distance (>500) still rejected, valid nearby walk accepted!
    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.botting',json('false')) WHERE id=1", [])?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(
        queue("walk_to", json!({"expected_region": 25038, "x": 7500.0, "y": 1100.0})).await,
        StatusCode::CONFLICT
    );
    assert_eq!(
        queue("walk_to", json!({"expected_region": 25038, "x": 6420.0, "y": 1110.0, "z": 5.0})).await,
        StatusCode::ACCEPTED
    );

    // Unobserved/scenery/NPC teleport rejected with 409; valid observed teleport accepted!
    assert_eq!(
        queue(
            "use_teleport",
            json!({"expected_region": 25038, "source_id": 999, "destination_id": 202, "label": "Scenery"})
        )
        .await,
        StatusCode::CONFLICT
    );
    assert_eq!(
        queue(
            "use_teleport",
            json!({"expected_region": 25038, "source_id": 101, "destination_id": 202, "label": "Donwhang"})
        )
        .await,
        StatusCode::ACCEPTED
    );

    // Publisher claims walk_to then use_teleport
    let (status, first) = json_body(
        api.clone()
            .oneshot(
                Request::post("/v1/commands/next")
                    .header("authorization", format!("Bearer {credential}"))
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"server":"Legion","name":"Blade"}"#))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(first["command"]["action"], "walk_to");

    // Revoke grant before second command is claimed -> use_teleport is cancelled automatically!
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?;
        Ok(())
    })
    .await
    .unwrap();
    let (status, second) = json_body(
        api.clone()
            .oneshot(
                Request::post("/v1/commands/next")
                    .header("authorization", format!("Bearer {credential}"))
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"server":"Legion","name":"Blade"}"#))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(second["command"].is_null());
}

#[tokio::test]
async fn asset_consent_demand_publisher_upload_and_serving() {
    let (tmp, mut app, viewer) = fixture().await;
    let cache_path = tmp.path().join("world3d_cache.sqlite3");
    let static_root = tmp.path().join("prepared-assets");
    std::fs::create_dir_all(static_root.join("Legion")).unwrap();
    app.world3d = World3d::for_test(Some(static_root), Some(cache_path));
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let build = "a".repeat(64);
    let now = chrono::Utc::now().timestamp();

    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
        db.execute(
            "UPDATE sroster_character SET reported_at=?1, latest=?2 WHERE id=1",
            rusqlite::params![
                now,
                json!({
                    "level": 115,
                    "region": 25038,
                    "x": 6400.0,
                    "y": 1100.0,
                    "native_asset_build": build
                })
                .to_string()
            ],
        )?;
        db.execute("INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            SELECT 2,'Twin',server,owner_id,installation_id,received_at,reported_at,latest,xp_samples
            FROM sroster_character WHERE id=1", [])?;
        Ok(())
    })
    .await
    .unwrap();

    let api = router(app.clone());

    let get = async |path: &str| json_body(api.clone().oneshot(Request::get(path)
        .header("cookie", format!("sroster_session={viewer}"))
        .body(Body::empty()).unwrap()).await.unwrap()).await;
    let post = async |path: &str, body: Value| json_body(api.clone().oneshot(Request::post(path)
        .header("cookie", format!("sroster_session={viewer}"))
        .header("x-csrf-token", "fixture-csrf").header("content-type", "application/json")
        .body(Body::from(body.to_string())).unwrap()).await.unwrap()).await;
    let publish = async |path: &str, body: Value| json_body(api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {credential}")).header("content-type", "application/json")
        .body(Body::from(body.to_string())).unwrap()).await.unwrap()).await;
    let status_path = "/api/characters/1/3d/assets/status?region=25038";
    let region_path = "/api/characters/1/3d/assets/region/25038";
    let want_path = "/api/characters/1/3d/assets/want";
    let claim = "/v1/3d/assets/next";
    let result = "/v1/3d/assets/result";
    let target = json!({"at":now,"server":"Legion","name":"Blade"});
    let want = |retry| json!({"region":25038,"assets":[{"kind":"region","key":"region-0x61ce"}],"retry":retry});

    let (status, st) = get(status_path).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(st["state"], "consent_required");
    assert_eq!(st["consented"], false);
    assert_eq!(get(region_path).await.0, StatusCode::PRECONDITION_REQUIRED);
    assert_eq!(post(want_path, want(false)).await.0, StatusCode::PRECONDITION_REQUIRED);

    let (status, consent_res) = post("/api/characters/1/3d/consent", json!({"region":25038})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(consent_res["consented"], true);
    assert_eq!(get(status_path).await.1["source"], "publisher");
    let mut different_region = want(false);
    different_region["assets"][0]["key"] = json!("region-0x61cf");
    assert_eq!(post(want_path, different_region).await.0, StatusCode::BAD_REQUEST);

    let (status, want_res) = post(want_path, want(false)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(want_res["assets"][0]["status"], "pending");
    let mut twin = target.clone();
    twin["name"] = json!("Twin");
    assert_eq!(publish(claim, twin.clone()).await, (StatusCode::OK, json!([])));
    let (status, jobs) = publish(claim, target.clone()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(jobs.as_array().unwrap().len(), 1);
    let mut upload = target.clone();
    upload["id"] = jobs[0]["id"].clone();
    assert_eq!(publish(result, upload.clone()).await.0, StatusCode::NO_CONTENT);
    assert_eq!(get(status_path).await.1["state"], "missing");
    assert_eq!(post(want_path, want(false)).await.1["assets"][0]["status"], "missing");

    assert_eq!(post(want_path, want(true)).await.1["assets"][0]["status"], "pending");
    let retry = publish(claim, target.clone()).await.1;
    assert_ne!(retry[0]["id"], upload["id"]);
    upload["id"] = retry[0]["id"].clone();
    let mut region_bundle = json!({
        "format": "sroster-world3d-region",
        "version": 1,
        "region": 25039,
        "area": "outdoor",
        "grid_size": 3,
        "heights": [0.0, 1.0, 0.5, 0.5, 2.0, 1.0, 0.0, 0.5, 0.0],
        "objects": [],
        "water": []
    });
    upload["data_base64"] = json!(STANDARD.encode(region_bundle.to_string()));
    assert_eq!(publish(result, upload.clone()).await.0, StatusCode::BAD_REQUEST);
    region_bundle["region"] = json!(25038);
    upload["data_base64"] = json!(STANDARD.encode(region_bundle.to_string()));
    twin["id"] = upload["id"].clone();
    twin["data_base64"] = upload["data_base64"].clone();
    assert_eq!(publish(result, twin).await.0, StatusCode::CONFLICT);
    assert_eq!(publish(result, upload).await.0, StatusCode::NO_CONTENT);
    assert_eq!(get(status_path).await.1["state"], "ready");
    assert_eq!(get(region_path).await, (StatusCode::OK, region_bundle));
    assert_eq!(get("/api/characters/1/3d/assets/blob/mesh/..%2Fsecret").await.0, StatusCode::BAD_REQUEST);

    let mesh = json!({"region":25038,"assets":[{"kind":"mesh","key":"fixture.bms"}]});
    assert_eq!(post(want_path, mesh.clone()).await.1["assets"][0]["status"], "pending");
    let outstanding = publish(claim, target.clone()).await.1;
    assert_eq!(post(want_path, json!({"region":25038,"assets":[{"kind":"texture","key":"fixture.ddj"}]})).await.0, StatusCode::OK);
    assert_eq!(post("/api/preferences/viewer3d/reset", json!({"revision":0,"reset_consent":true})).await.0, StatusCode::OK);
    let mut expired = target.clone();
    expired["id"] = outstanding[0]["id"].clone();
    assert_eq!(publish(result, expired).await.0, StatusCode::CONFLICT);
    assert_eq!(publish(claim, target).await, (StatusCode::OK, json!([])));
    assert_eq!(get(region_path).await.0, StatusCode::PRECONDITION_REQUIRED);
    assert_eq!(post(want_path, mesh).await.0, StatusCode::PRECONDITION_REQUIRED);
}

#[tokio::test]
async fn static_assets_with_native_extensions_and_neighbor_outdoor_consent() {
    let (tmp, mut app, viewer) = fixture().await;
    let static_root = tmp.path().join("prepared-assets");
    let legion = static_root.join("Legion");
    std::fs::create_dir_all(legion.join("mesh/res/mob/karakoram")).unwrap();
    std::fs::create_dir_all(legion.join("texture/prim/mtrl/dun")).unwrap();
    std::fs::create_dir_all(legion.join("catalog")).unwrap();
    std::fs::create_dir_all(legion.join("region")).unwrap();
    std::fs::write(
        legion.join("mesh/res/mob/karakoram/ishade.bsr.json"),
        json!({"format": "sroster-world3d-model", "version": 1, "parts": []}).to_string(),
    )
    .unwrap();
    std::fs::write(
        legion.join("catalog/defaults.json"),
        json!({"format": "sroster-world3d-defaults", "version": 1}).to_string(),
    )
    .unwrap();
    std::fs::write(
        legion.join("texture/prim/mtrl/dun/wall corner .ddj.png"),
        b"\x89PNG\r\n\x1a\n",
    )
    .unwrap();
    std::fs::write(
        legion.join("region/region-0x61cf.json"),
        json!({"format": "sroster-world3d-region", "version": 1, "area": "outdoor", "region": 25039}).to_string(),
    )
    .unwrap();
    std::fs::write(
        legion.join("region/region-0x61a8.json"),
        json!({"format": "sroster-world3d-region", "version": 1, "area": "outdoor", "region": 25000}).to_string(),
    )
    .unwrap();
    app.world3d = World3d::for_test(Some(static_root), None);
    let now = chrono::Utc::now().timestamp();
    app.db(move |db| {
        db.execute(
            "UPDATE sroster_character SET reported_at=?1, latest=?2 WHERE id=1",
            rusqlite::params![now, json!({"level": 115, "region": 25038, "x": 6400.0, "y": 1100.0}).to_string()],
        )?;
        Ok(())
    })
    .await
    .unwrap();

    let api = router(app.clone());
    let get = async |path: &str| {
        api.clone()
            .oneshot(
                Request::get(path)
                    .header("cookie", format!("sroster_session={viewer}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap()
    };
    let post = async |path: &str, body: Value| {
        json_body(
            api.clone()
                .oneshot(
                    Request::post(path)
                        .header("cookie", format!("sroster_session={viewer}"))
                        .header("x-csrf-token", "fixture-csrf")
                        .header("content-type", "application/json")
                        .body(Body::from(body.to_string()))
                        .unwrap(),
                )
                .await
                .unwrap(),
        )
        .await
    };

    // Consent to outdoor 0x61ce (25038)
    assert_eq!(post("/api/characters/1/3d/consent", json!({"region": 25038})).await.0, StatusCode::OK);

    // Adjacent outdoor sector 0x61cf (25039, dx=+1) is covered by the outdoor scene consent!
    assert_eq!(get("/api/characters/1/3d/assets/region/25039").await.status(), StatusCode::OK);
    // Distant outdoor sector 0x61a8 (25000, dx=-38) still requires consent!
    assert_eq!(get("/api/characters/1/3d/assets/region/25000").await.status(), StatusCode::PRECONDITION_REQUIRED);

    // Static assets whose keys contain native extensions (.bsr, .ddj with interior space) and catalog resolve cleanly!
    let (status, kit) = json_body(get("/api/characters/1/3d/assets/blob/mesh/res/mob/karakoram/ishade.bsr").await).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(kit["format"], "sroster-world3d-model");

    let (status, cat) = json_body(get("/api/characters/1/3d/assets/blob/catalog/defaults").await).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cat["format"], "sroster-world3d-defaults");

    let tex_res = get("/api/characters/1/3d/assets/blob/texture/prim/mtrl/dun/wall%20corner%20.ddj").await;
    assert_eq!(tex_res.status(), StatusCode::OK);
    assert_eq!(tex_res.headers().get("content-type").unwrap(), "image/png");
}

#[tokio::test]
async fn bulk_gzip_results_and_transitive_extras_and_live_combat_telemetry() {
    use flate2::{Compression, write::GzEncoder};
    use std::io::Write;

    let (tmp, mut app, viewer) = fixture().await;
    app.world3d = World3d::for_test(None, Some(tmp.path().join("world3d.sqlite3")));
    let now = chrono::Utc::now().timestamp();
    let token = format!("sroster_{}", auth::random());
    let digest = auth::digest(&token);
    let build = "a".repeat(64);
    let build_db = build.clone();
    app.db(move |db| {
        db.execute(
            "UPDATE sroster_installation SET credential_digest=?1 WHERE id=1",
            rusqlite::params![digest],
        )?;
        db.execute(
            "UPDATE sroster_character SET reported_at=?1, received_at=datetime(?1,'unixepoch'), latest=?2 WHERE id=1",
            rusqlite::params![
                now,
                json!({
                    "level": 126,
                    "region": 32769,
                    "x": 120.0,
                    "y": -80.0,
                    "native_asset_build": build_db,
                    "sp": 420000,
                    "gold": 123456789
                })
                .to_string()
            ],
        )?;
        Ok(())
    })
    .await
    .unwrap();

    let api = router(app.clone());
    // 1. Grant consent and queue catalog/defaults
    let (st, _) = json_body(
        api.clone()
            .oneshot(
                Request::post("/api/characters/1/3d/consent")
                    .header("cookie", format!("sroster_session={viewer}"))
                    .header("x-csrf-token", "fixture-csrf")
                    .header("content-type", "application/json")
                    .body(Body::from(json!({"region": 32769}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let (st, want) = json_body(
        api.clone()
            .oneshot(
                Request::post("/api/characters/1/3d/assets/want")
                    .header("cookie", format!("sroster_session={viewer}"))
                    .header("x-csrf-token", "fixture-csrf")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({"region": 32769, "assets": [{"kind": "catalog", "key": "defaults"}]}).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(want["assets"][0]["status"], "pending");

    // 2. Publisher claims job
    let (st, work) = json_body(
        api.clone()
            .oneshot(
                Request::post("/v1/3d/assets/next")
                    .header("authorization", format!("Bearer {token}"))
                    .header("content-type", "application/json")
                    .body(Body::from(json!({"server": "Legion", "name": "Blade", "at": now}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let lease_id = work[0]["id"].as_str().unwrap().to_string();

    // 3. Publisher sends gzip-compressed bulk result + transitive PNG extra in ONE call
    let png_1x1 = resvg::tiny_skia::Pixmap::new(1, 1).unwrap().encode_png().unwrap();
    let defaults_b64 = STANDARD.encode(json!({"format": "sroster-world3d-defaults", "version": 2}).to_string());
    let payload = json!({
        "server": "Legion",
        "name": "Blade",
        "at": now,
        "results": [{"id": lease_id, "data_base64": defaults_b64}],
        "extras": [
            {"kind": "texture", "key": "interface/playerminiinfo/pmi_window.ddj", "data_base64": STANDARD.encode(&png_1x1)},
            {"kind": "region", "key": "region-0x61a8", "data_base64": defaults_b64}
        ]
    });
    let mut gz = GzEncoder::new(Vec::new(), Compression::fast());
    gz.write_all(payload.to_string().as_bytes()).unwrap();
    let compressed = gz.finish().unwrap();

    let (st, summary) = json_body(
        api.clone()
            .oneshot(
                Request::post("/v1/3d/assets/results")
                    .header("authorization", format!("Bearer {token}"))
                    .header("content-type", "application/json")
                    .header("content-encoding", "gzip")
                    .body(Body::from(compressed))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(summary["stored"], 1);
    assert_eq!(summary["extras"], 1); // Region extra skipped, PNG extra cached!

    // 4. Both the requested catalog AND the transitive extra texture are immediately ready!
    let (st, cat) = json_body(
        api.clone()
            .oneshot(
                Request::get("/api/characters/1/3d/assets/blob/catalog/defaults")
                    .header("cookie", format!("sroster_session={viewer}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(cat["version"], 2);

    let tex_resp = api
        .clone()
        .oneshot(
            Request::get("/api/characters/1/3d/assets/blob/texture/interface/playerminiinfo/pmi_window.ddj")
                .header("cookie", format!("sroster_session={viewer}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(tex_resp.status(), StatusCode::OK);
    assert_eq!(tex_resp.headers().get("content-type").unwrap(), "image/png");

    // 5. Live combat damage, berserk, SP, and party MP round-trip through live frames
    let (st, _) = json_body(
        api.clone()
            .oneshot(
                Request::post("/api/characters/1/3d/live")
                    .header("cookie", format!("sroster_session={viewer}"))
                    .header("x-csrf-token", "fixture-csrf")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let (st, claim) = json_body(
        api.clone()
            .oneshot(
                Request::post("/v1/3d/live/next")
                    .header("authorization", format!("Bearer {token}"))
                    .header("content-type", "application/json")
                    .body(Body::from(json!({"server": "Legion", "name": "Blade", "at": now}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let claim_id = claim["claim"].as_i64().unwrap();
    let (st, _) = json_body(
        api.clone()
            .oneshot(
                Request::post("/v1/3d/frame")
                    .header("authorization", format!("Bearer {token}"))
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "server": "Legion",
                            "name": "Blade",
                            "at": now,
                            "claim": claim_id,
                            "scene": {
                                "region": 32769,
                                "x": 120.0,
                                "y": -80.0,
                                "sp": 512000,
                                "berserk": 5,
                                "gold": 999999,
                                "active_skill": 256,
                                "party": [{
                                    "uid": 99,
                                    "name": "RooftrollenB",
                                    "region": 32769,
                                    "x": 122.0,
                                    "y": -81.0,
                                    "hp": 100.0,
                                    "hp_max": 100.0,
                                    "mp": 80.0,
                                    "mp_max": 100.0,
                                    "active_skill": 8100
                                }],
                                "effects": [{
                                    "id": "hit-1-256",
                                    "at": now,
                                    "skill_id": 256,
                                    "name": "Soul Cut Blade",
                                    "kind": "hit",
                                    "element": "fire",
                                    "source_x": 120.0,
                                    "source_y": -80.0,
                                    "target_x": 124.0,
                                    "target_y": -82.0,
                                    "damage": 13702,
                                    "critical": true
                                }]
                            }
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    let (st, scene) = json_body(
        api.clone()
            .oneshot(
                Request::get("/api/characters/1/3d/scene")
                    .header("cookie", format!("sroster_session={viewer}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(scene["character"]["sp"], 512000);
    assert_eq!(scene["character"]["berserk"], 5);
    assert_eq!(scene["character"]["gold"], 999999);
    assert_eq!(scene["character"]["active_skill"], 256);
    assert_eq!(scene["party"][0]["mp"], 80.0);
    assert_eq!(scene["party"][0]["active_skill"], 8100);
    assert_eq!(scene["effects"][0]["damage"], 13702);
    assert_eq!(scene["effects"][0]["critical"], true);
}
