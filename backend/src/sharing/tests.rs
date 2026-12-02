use crate::{auth, router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use serde_json::{Value, json};
use tower::ServiceExt;

#[tokio::test]
async fn reviewing_a_friend_code_does_not_save_and_rotation_invalidates_pending_confirmation() {
    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let owner_digest = auth::digest(&owner);
    let code = uuid::Uuid::new_v4().simple().to_string();
    let stored_code = code.clone();
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [owner_digest])?;
        db.execute("UPDATE sroster_player SET friend_code=?1 WHERE id=2", [stored_code])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let post = async |path: &str, session: &str, body: Value| {
        let response = api.clone().oneshot(Request::post(path)
            .header("cookie", format!("sroster_session={session}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 4096).await.unwrap();
        (status, serde_json::from_slice::<Value>(&bytes).unwrap_or_default())
    };
    let lookup = "/api/grants/recipient";
    let (status, review) = post(lookup, &owner, json!({"friend_code": &code})).await;
    assert_eq!(status, 200);
    assert_eq!(review, json!({"recipient": "Friend"}));
    let access = async || app.db(|db| {
        Ok(db.query_row("SELECT access FROM sroster_friendgrant WHERE character_id=1 AND grantee_id=2",
            [], |row| row.get::<_, String>(0))?)
    }).await.unwrap();
    assert_eq!(access().await, "read");

    assert_eq!(post("/api/account/friend-code", &friend, json!({"expected": &code})).await.0, 204);
    let grant = |code: &str| json!({"friend_code": code, "scope":"character","targets":[1],"access":"play"});
    assert_eq!(post("/api/grants", &owner, grant(&code)).await.0, 404);
    assert_eq!(access().await, "read");

    let new_code = app.db(|db| {
        Ok(db.query_row("SELECT friend_code FROM sroster_player WHERE id=2", [], |row| row.get::<_, String>(0))?)
    }).await.unwrap();
    assert_eq!(post(lookup, &owner, json!({"friend_code": &new_code})).await.1, review);
    assert_eq!(post("/api/grants", &owner, grant(&new_code)).await.0, 204);
    assert_eq!(access().await, "play");
}

#[tokio::test]
async fn email_grants_bind_the_review_to_one_current_recipient_and_browser_session() {
    use super::recipients::{email_digest, email_key, save_verified_email};

    let (_tmp, mut app, friend) = fixture().await;
    let key = std::sync::Arc::new(email_key("email lookup fixture"));
    let address = "Friend+guild@example.test";
    let digest = email_digest(&key, address);
    let saved = digest.clone();
    app.recipient_email_key = Some(key);
    let owner = auth::random();
    let second_browser = auth::random();
    let sessions = [auth::digest(&owner), auth::digest(&second_browser)];
    app.db(move |db| {
        for session in sessions {
            db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [session])?;
        }
        db.execute("INSERT INTO sroster_player VALUES(3,'issuer','third','Other player','3333')", [])?;
        save_verified_email(db, 2, Some(&saved))?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let post = async |path: &str, session: &str, body: Value| {
        let response = api.clone().oneshot(Request::post(path)
            .header("cookie", format!("sroster_session={session}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 4096).await.unwrap();
        (status, serde_json::from_slice::<Value>(&bytes).unwrap_or_default())
    };
    let review_path = "/api/grants/recipient";
    let lookup = json!({"email":" Friend+guild@EXAMPLE.TEST "});
    assert_eq!(post(review_path, "", lookup.clone()).await.0, 401);
    assert_eq!(post(review_path, &owner, json!({"email":"Nobody@example.test"})).await.0, 404);
    assert_eq!(post(review_path, &owner, json!({"email":"friend+guild@example.test"})).await.0, 404);
    let (status, review) = post(review_path, &owner, lookup.clone()).await;
    assert_eq!(status, 200);
    assert_eq!(review["recipient"], "Friend");
    assert!(review.get("email").is_none());
    let token = review["recipient_review"].as_str().unwrap();
    let grant = |token: &str| json!({"recipient_review":token,"scope":"character","targets":[1],"access":"play"});
    assert_eq!(post("/api/grants", &second_browser, grant(token)).await.0, 409);
    assert_eq!(post("/api/grants", &owner, json!({"email":address,"scope":"character","targets":[1],"access":"play"})).await.0, 400);

    let saved = digest.clone();
    app.db(move |db| save_verified_email(db, 3, Some(&saved))).await.unwrap();
    assert_eq!(post(review_path, &owner, lookup.clone()).await.0, 404);
    assert_eq!(post("/api/grants", &owner, grant(token)).await.0, 409);
    app.db(|db| save_verified_email(db, 3, None)).await.unwrap();
    for _ in 0..2 {
        assert_eq!(post("/api/grants", &owner, grant(token)).await.0, 204);
    }
    let detail = api.clone().oneshot(Request::get("/api/characters/1")
        .header("cookie", format!("sroster_session={friend}"))
        .body(Body::empty()).unwrap()).await.unwrap();
    let detail: Value = serde_json::from_slice(&to_bytes(detail.into_body(), 8192).await.unwrap()).unwrap();
    assert_eq!(detail["access"], "play");
    app.db(move |db| {
        save_verified_email(db, 2, None)?;
        save_verified_email(db, 3, Some(&digest))?;
        Ok(())
    }).await.unwrap();
    assert_eq!(post("/api/grants", &owner, grant(token)).await.0, 409);
    let (status, review) = post(review_path, &owner, lookup).await;
    assert_eq!(status, 200);
    assert_eq!(review["recipient"], "Other player");
    let expired = review["recipient_review"].as_str().unwrap();
    app.db(|db| {
        db.execute("UPDATE friend_recipient_reviews SET expires_at=unixepoch()", [])?;
        assert_eq!(db.query_row("SELECT grantee_id FROM sroster_friendgrant WHERE character_id=1 AND access='play'",
            [], |row| row.get::<_, i64>(0))?, 2);
        Ok(())
    }).await.unwrap();
    assert_eq!(post("/api/grants", &owner, grant(expired)).await.0, 409);
}

#[tokio::test]
async fn training_only_grant_limits_writes_and_is_rechecked_at_claim() {
    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let publisher = format!("sroster_{}", auth::random());
    let owner_hash = auth::digest(&owner);
    let publisher_hash = auth::digest(&publisher);
    let code = uuid::Uuid::new_v4().simple().to_string();
    let friend_code = code.clone();
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [owner_hash])?;
        db.execute("UPDATE sroster_player SET friend_code=?1 WHERE id=2", [friend_code])?;
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [publisher_hash])?;
        db.execute_batch(r#"
            INSERT INTO sroster_gameaccount VALUES(7,'Legion',10,1);
            UPDATE sroster_character SET account_id=7,latest='{"level":114,"profile":"Hunt","camp":"Field",
                "camp_region":25000,"camp_x":20,"camp_y":30,"radius":40,"radius_controls":true,"bot_controls":true}';
        "#)?;
        Ok(())
    }).await.unwrap();
    let service = router(app.clone());
    let post = async |path: &str, session: &str, body: Value| {
        service.clone().oneshot(Request::post(path)
            .header("cookie", format!("sroster_session={session}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap().status()
    };
    let get = async |path: &str, session: &str| {
        let response = service.clone().oneshot(Request::get(path)
            .header("cookie", format!("sroster_session={session}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 32_000).await.unwrap()).unwrap()
    };
    let grant = |access, permissions| json!({"friend_code":code,"targets":[7],"scope":"account",
        "access":access,"permissions":permissions,"duration_seconds":3600});
    assert_eq!(post("/api/grants", &owner, grant("read", json!(["invalid"]))).await, 400);
    assert_eq!(post("/api/grants", &owner, grant("play", json!(["training_area"]))).await, 400);
    assert_eq!(post("/api/grants", &owner, grant("read", json!(["training_area"]))).await, 204);
    let detail = get("/api/characters/1", &friend).await;
    assert_eq!(detail["access"], "read");
    assert_eq!(detail["character"]["permissions"], json!(["training_area"]));
    let incoming = get("/api/grants/received", &friend).await;
    assert!(incoming["grants"].as_array().unwrap().iter().any(|g| g["permissions"] == json!(["training_area"])));
    assert_eq!(get("/api/party", &friend).await["members"][0]["permissions"], json!(["training_area"]));

    let commands = "/api/characters/1/commands";
    let command = |action, parameters| json!({"action":action,"request_id":uuid::Uuid::new_v4(),"parameters":parameters});
    let radius = json!({"expected":{"profile":"Hunt","camp":"Field","camp_region":25000,
        "camp_x":20,"camp_y":30,"radius":40},"radius":41});
    assert_eq!(post(commands, &friend, command("set_training_radius", radius.clone())).await, 202);
    assert_eq!(post(commands, &friend, command("start_bot", json!({}))).await, 404);
    let condition = json!({"profile":"Hunt","expected_revision":"a".repeat(64),
        "changes":{"loop.ConditionExecuteDuringScript":true}});
    assert_eq!(post(commands, &friend, command("set_training", condition)).await, 404);
    let lure = json!({"scope":"lure","profile":"Hunt","expected_revision":"b".repeat(64),"script_id":null});
    assert_eq!(post(commands, &friend, command("assign_training_script", lure)).await, 404);

    let claim = async || {
        let response = service.clone().oneshot(Request::post("/v1/commands/next")
            .header("authorization", format!("Bearer {publisher}"))
            .header("content-type", "application/json")
            .body(Body::from(r#"{"server":"Legion","name":"Blade"}"#)).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap()
    };
    assert_eq!(claim().await["command"]["action"], "set_training_radius");
    assert_eq!(post(commands, &friend, command("set_training_radius", radius.clone())).await, 202);
    app.db(|db| {
        db.execute("UPDATE friend_grant_expirations SET expires_at=unixepoch()", [])?;
        Ok(())
    }).await.unwrap();
    let detail = get("/api/characters/1", &friend).await;
    assert_eq!(detail["access"], "read");
    assert_eq!(detail["character"]["permissions"], json!([]));
    assert_eq!(post(commands, &friend, command("set_training_radius", radius)).await, 404);
    assert_eq!(claim().await, json!({"command":null}));
    assert_eq!(get(commands, &friend).await["commands"][0]["status"], "cancelled");
}

#[tokio::test]
async fn independent_grants_combine_capabilities_and_recheck_every_field_at_claim() {
    use rusqlite::params;

    let (_tmp, app, friend) = fixture().await;
    let publisher = format!("sroster_{}", auth::random());
    let digest = auth::digest(&publisher);
    let revision = "a".repeat(64);
    let observed_revision = revision.clone();
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute_batch("INSERT INTO sroster_gameaccount VALUES(7,'Legion',10,1);
            UPDATE sroster_friendgrant SET permissions='[\"training_area\"]' WHERE character_id=1;
            INSERT INTO sroster_friendgrant(grantee_id,account_id,access,permissions)
                VALUES(2,7,'read','[\"training_area\",\"run_bot\"]');")?;
        let report = json!({"level":114,"profile":"Hunt","bot_controls":true,"sort_controls":true,
            "training_edit_revision":observed_revision,"training_edit_keys":["loop.Navigate Obstacles","loop.ConditionExecuteDuringScript"]});
        db.execute("UPDATE sroster_character SET account_id=7,latest=?1 WHERE id=1", [report.to_string()])?;
        db.execute("INSERT INTO training_frames(character,installation,account,profile,at,settings,revision)
            VALUES(1,1,7,'Hunt',unixepoch(),?1,?2)",
            params![json!({"loop.Navigate Obstacles":false,"loop.ConditionExecuteDuringScript":false}).to_string(), observed_revision])?;
        Ok(())
    }).await.unwrap();
    let service = router(app.clone());
    let queue = async |action: &str, parameters: Value| {
        let body = json!({"action":action,"request_id":uuid::Uuid::new_v4(),"parameters":parameters});
        service.clone().oneshot(Request::post("/api/characters/1/commands")
            .header("cookie", format!("sroster_session={friend}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap().status()
    };
    let claim = async || {
        let reply = service.clone().oneshot(Request::post("/v1/commands/next")
            .header("authorization", format!("Bearer {publisher}"))
            .header("content-type", "application/json")
            .body(Body::from(r#"{"server":"Legion","name":"Blade"}"#)).unwrap()).await.unwrap();
        assert_eq!(reply.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(reply.into_body(), 4096).await.unwrap()).unwrap()
    };
    let patch = json!({"profile":"Hunt","expected_revision":revision,
        "changes":{"loop.Navigate Obstacles":true,"loop.ConditionExecuteDuringScript":true}});
    assert_eq!(queue("set_training", patch.clone()).await, 404);
    assert_eq!(queue("sort_inventory", json!({})).await, 404);
    assert_eq!(queue("start_bot", json!({})).await, 202);
    assert_eq!(claim().await["command"]["action"], "start_bot");

    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET permissions='[\"conditions\"]' WHERE character_id=1", [])?;
        let scope = crate::roster::access_scope(db, 2)?;
        assert_eq!(scope[0].3, r#"["conditions","run_bot","training_area"]"#);
        Ok(())
    }).await.unwrap();
    assert_eq!(queue("set_training", patch.clone()).await, 202);
    assert_eq!(claim().await["command"]["action"], "set_training");

    assert_eq!(queue("set_training", patch).await, 202);
    app.db(|db| {
        db.execute("INSERT INTO friend_grant_expirations(grant_id,expires_at)
            SELECT id,unixepoch() FROM sroster_friendgrant WHERE character_id=1", [])?;
        let scope = crate::roster::access_scope(db, 2)?;
        assert_eq!(scope[0].2, "read");
        assert_eq!(scope[0].3, r#"["run_bot","training_area"]"#);
        Ok(())
    }).await.unwrap();
    assert_eq!(claim().await, json!({"command":null}));
}

#[tokio::test]
async fn issued_public_character_links_project_independent_sections_and_hide_saved_addresses() {
    use futures_util::{SinkExt, StreamExt};
    use std::time::Duration;
    use tokio::net::{TcpListener, TcpStream};
    use tokio_tungstenite::{
        MaybeTlsStream, WebSocketStream, connect_async,
        tungstenite::{Message, client::IntoClientRequest},
    };

    async fn links_frame(socket: &mut WebSocketStream<MaybeTlsStream<TcpStream>>) -> Value {
        while let Some(message) = socket.next().await {
            let Message::Text(text) = message.unwrap() else { continue };
            let frame: Value = serde_json::from_str(text.as_str()).unwrap();
            if frame["view"]["topic"] == "public_links" {
                assert_eq!(frame["view"]["character"], 1);
                return frame["data"].clone();
            }
        }
        panic!("Public link list subscription closed");
    }

    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let watcher = auth::random();
    let owner_hashes = [auth::digest(&owner), auth::digest(&watcher)];
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600),
            (?2,1,'watcher-csrf',unixepoch()+600)", owner_hashes)?;
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        db.execute("UPDATE sroster_character SET received_at=datetime('now','-100 seconds'),latest=?1 WHERE id=1",
            [json!({"level":114,"role":"Blade","zone":"Donwhang","x":0,"y":1234.25,
                "weapon":"Dragon Blade","xp_rate":0,"mobs":[],
                "game_session":"private-native-frame","gold":500}).to_string()])?;
        Ok(())
    }).await.unwrap();
    let service = router(app.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let socket_service = service.clone();
    let server = tokio::spawn(async move { axum::serve(listener, socket_service).await.unwrap() });
    let subscribe = async |session: &str| {
        let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
        request.headers_mut().insert("origin", app.origin.parse().unwrap());
        request.headers_mut().insert("cookie", format!("sroster_session={session}").parse().unwrap());
        let (mut socket, _) = connect_async(request).await.unwrap();
        let first = tokio::time::timeout(Duration::from_secs(3), socket.next()).await.unwrap().unwrap().unwrap();
        let roster: Value = serde_json::from_str(first.to_text().unwrap()).unwrap();
        assert_eq!(roster["type"], "roster");
        let views = json!({"type":"subscribe","views":[{"topic":"public_links","character":1}]});
        socket.send(Message::Text(views.to_string().into())).await.unwrap();
        socket
    };
    let next = async |socket: &mut WebSocketStream<MaybeTlsStream<TcpStream>>| {
        tokio::time::timeout(Duration::from_secs(3), links_frame(socket)).await.unwrap()
    };
    let mut owner_view = subscribe(&watcher).await;
    let mut friend_view = subscribe(&friend).await;
    assert_eq!(next(&mut owner_view).await["links"], json!([]));
    assert_eq!(next(&mut friend_view).await, Value::Null);
    let request = async |method: &str, path: &str, session: &str, token: &str, body: Value| {
        let reply = service.clone().oneshot(Request::builder()
            .method(method).uri(path)
            .header("cookie", format!("sroster_session={session}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap();
        let status = reply.status();
        assert_eq!(reply.headers().get("cache-control").and_then(|value| value.to_str().ok()), Some("no-store"));
        let bytes = to_bytes(reply.into_body(), 8192).await.unwrap();
        (status, serde_json::from_slice::<Value>(&bytes).unwrap_or_default())
    };
    let links = "/api/characters/1/links";
    let profile = "/api/public/profile";
    let base = json!({"label":"Basic guest"});
    assert_eq!(request("POST", links, &friend, "", base.clone()).await.0, 404);
    let (status, basic) = request("POST", links, &owner, "", base).await;
    assert_eq!(status, 201);
    assert_eq!(next(&mut owner_view).await["links"][0]["id"], basic["id"]);
    let (status, map) = request("POST", links, &owner, "", json!({
        "label":"Map guest", "sections":["location","activity"]
    })).await;
    assert_eq!(status, 201);
    let listed = next(&mut owner_view).await;
    let address = |link: &Value| link["url"].as_str().unwrap().to_owned();
    let basic_address = address(&basic);
    let map_address = address(&map);
    let token = |url: &str| url.strip_prefix("http://localhost:8000/shared/#").unwrap().to_owned();
    let basic_token = token(&basic_address);
    let map_token = token(&map_address);
    assert_ne!(basic_token, map_token);
    assert_eq!(request("GET", profile, &owner, "", Value::Null).await.0, 404);

    let (status, saved) = request("GET", links, &watcher, "", Value::Null).await;
    assert_eq!(status, 200);
    assert_eq!(listed, saved);
    assert_eq!(request("GET", links, &friend, "", Value::Null).await.0, 404);
    let entries = saved["links"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    for entry in entries {
        assert_eq!(entry.as_object().unwrap().len(), 4);
        for key in ["id", "label", "sections", "revoked_at"] {
            assert!(entry.get(key).is_some());
        }
    }

    let character = json!({"name":"Blade","server":"Legion","level":114,"role":"Blade"});
    assert_eq!(request("GET", profile, "", &basic_token, Value::Null).await.1,
        json!({"character":&character, "sections":{}}));
    assert_eq!(request("GET", profile, "", &map_token, Value::Null).await.1, json!({"character":&character,
        "sections":{"location":{"zone":"Donwhang","x":0,"y":1234.25},
            "activity":{"online":false,"xp_rate":0,"mobs":[]}}}));
    let map_id = map["id"].as_i64().unwrap();
    let location = format!("/api/links/{map_id}/sections/location");
    assert_eq!(request("PUT", &location, &owner, "", json!({"included":false})).await.0, 204);
    assert_eq!(next(&mut owner_view).await["links"][1]["sections"], json!(["activity"]));
    let revoke = format!("/api/links/{map_id}/revoke");
    assert_eq!(request("POST", &revoke, &owner, "", json!({})).await.0, 204);
    let revoked = next(&mut owner_view).await;
    assert!(revoked["links"][1]["revoked_at"].is_i64());
    assert_eq!(revoked["links"][1]["id"], map_id);
    assert_eq!(request("GET", profile, "", &map_token, Value::Null).await.0, 404);
    assert_eq!(request("GET", profile, "", &basic_token, Value::Null).await.0, 200);
    assert!(tokio::time::timeout(Duration::from_millis(250), links_frame(&mut friend_view)).await.is_err());

    assert_eq!(request("POST", "/api/account/characters/delete", &owner, "", json!({
        "mode":"delete","characters":[1],"confirmation":"DELETE"
    })).await.0, 204);
    assert_eq!(next(&mut owner_view).await, Value::Null);
    assert_eq!(request("GET", profile, "", &basic_token, Value::Null).await.0, 404);
    server.abort();
}

#[tokio::test]
async fn active_public_link_sections_change_independently_without_reissuing_the_link() {
    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let public = auth::random();
    let owner_hash = auth::digest(&owner);
    let link_hash = auth::digest(&public);
    app.db(move |db| {
        db.execute(
            "INSERT INTO web_sessions VALUES(?1,1,'csrf',unixepoch()+600)",
            [owner_hash],
        )?;
        db.execute(
            "INSERT INTO sroster_publiclink(id,character_id,digest,label,sections,created_at)
            VALUES(4,1,?1,'Guest','[]',CURRENT_TIMESTAMP)",
            [link_hash],
        )?;
        db.execute("UPDATE sroster_friendgrant SET access='play'", [])?;
        Ok(())
    })
    .await
    .unwrap();
    let service = router(app.clone());
    let edit = async |session: &str, csrf: &str, section: &str, included: bool| {
        service
            .clone()
            .oneshot(
                Request::put(format!("/api/links/4/sections/{section}"))
                    .header("cookie", format!("sroster_session={session}"))
                    .header("x-csrf-token", csrf)
                    .header("content-type", "application/json")
                    .body(Body::from(json!({"included":included}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap()
            .status()
    };
    let read = async || {
        let resp = service
            .clone()
            .oneshot(
                Request::get("/api/public/profile")
                    .header("authorization", format!("Bearer {public}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = resp.status();
        let json: Value =
            serde_json::from_slice(&to_bytes(resp.into_body(), 4096).await.unwrap()).unwrap();
        (status, json)
    };
    assert_eq!(read().await.1["sections"], json!({}));
    assert_eq!(edit("", "", "inventory", true).await, 401);
    assert_eq!(edit(&friend, "fixture-csrf", "inventory", true).await, 404);
    assert_eq!(edit(&owner, "bad", "inventory", true).await, 403);
    assert_eq!(edit(&owner, "csrf", "chat", true).await, 400);
    let (a, b) = tokio::join!(
        edit(&owner, "csrf", "location", true),
        edit(&owner, "csrf", "activity", true)
    );
    assert_eq!((a.as_u16(), b.as_u16()), (204, 204));
    assert_eq!(edit(&owner, "csrf", "location", true).await, 204);
    assert_eq!(
        read().await.1["sections"],
        json!({"location":{},"activity":{"online":true}})
    );
    assert_eq!(edit(&owner, "csrf", "location", false).await, 204);
    assert_eq!(
        read().await.1["sections"],
        json!({"activity":{"online":true}})
    );
    app.db(|db| {
        db.execute(r#"UPDATE sroster_character SET latest=json_set(latest,'$.inventory',json('[
            {"slot":13,"name":"Copper Sword","model":71,"quantity":1,"stat_rolls":{"critical":31},
            "blue_options":1,"blue_attributes":[{"id":321,"label":"Strength 4 Increase"}],
            "facts":{"rare":true,"seal_grade":"Seal of Star","base_stats":{"physical_attack":[15,18]}}}]
        ')) WHERE id=1"#, [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(edit(&owner, "csrf", "inventory", true).await, 204);
    assert_eq!(read().await.1["sections"]["inventory"], json!([{"slot":13,"name":"Copper Sword","quantity":1}]));
    app.db(|db| {
        db.execute(
            "INSERT INTO dashboard_pins(player,encoded) VALUES(1,'fixture')",
            [],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(edit(&owner, "csrf", "inventory", true).await, 423);
    app.db(|db| {
        db.execute("DELETE FROM dashboard_pins", [])?;
        db.execute(
            "UPDATE sroster_publiclink SET revoked_at=CURRENT_TIMESTAMP",
            [],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(edit(&owner, "csrf", "inventory", true).await, 404);
    assert_eq!(read().await.0, 404);
}

#[tokio::test]
async fn public_inventory_uses_current_scoped_bag_and_keeps_the_public_allowlist() {
    use axum::http::StatusCode;

    let (_temp, app, _) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let basic = auth::random();
    let inventory = auth::random();
    let installation_digest = auth::digest(&credential);
    let basic_digest = auth::digest(&basic);
    let inventory_digest = auth::digest(&inventory);
    let at = chrono::Utc::now().timestamp() - 5;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [installation_digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        db.execute("INSERT INTO sroster_publiclink(character_id,digest,label,sections,created_at) VALUES
            (1,?1,'Basic','[]',CURRENT_TIMESTAMP),(1,?2,'Bag','[\"inventory\"]',CURRENT_TIMESTAMP)",
            rusqlite::params![basic_digest, inventory_digest])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, body: Value| {
        api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap().status()
    };
    let read = async |token: &str| {
        let response = api.clone().oneshot(Request::get("/api/public/profile")
            .header("authorization", format!("Bearer {token}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap()
    };
    let session = "a".repeat(32);
    let legacy = json!({"name":"Legacy potion","slot":13,"quantity":7,"model":19});
    let report = |anchor, login: &str, account| json!({"version":1,"server":"Legion","name":"Blade",
        "level":114,"at":anchor,"game_session":login,"game_account_id":account});
    let mut initial = report(at, &session, 17);
    initial["inventory"] = json!([legacy]);
    assert_eq!(send("/v1/report", initial).await, StatusCode::NO_CONTENT);
    assert_eq!(read(&inventory).await["sections"]["inventory"],
        json!([{"name":"Legacy potion","slot":13,"quantity":7}]));

    let durable = json!({"server":"Legion","name":"Blade","at":at,"containers":{
        "carried":{"size":16,"items":[
            {"name":"Durable blade","slot":14,"quantity":1,"model":21,"code":"ITEM_DURABLE","plus":3,"durability":0},
            {"name":"Misfiled equipment","slot":6,"quantity":1},
            {"name":"Durable potion","slot":13,"quantity":5}]},
        "equipment":{"size":13,"items":[{"name":"Equipped blade","slot":6,"quantity":1}]},
        "storage":{"size":16,"items":[{"name":"Hidden stock","slot":1,"quantity":3}]}
    }});
    assert_eq!(send("/v1/containers", durable).await, StatusCode::NO_CONTENT);
    let saved = json!([
        {"name":"Durable potion","slot":13,"quantity":5},
        {"name":"Durable blade","slot":14,"quantity":1,"plus":3,"durability":0}
    ]);
    assert_eq!(read(&inventory).await["sections"], json!({"inventory":saved}));

    let live = |login: &str, sequence, items: Value| json!({"server":"Legion","name":"Blade","at":at,
        "game_session":login,"sequence":sequence,"carried":{"size":16,"items":items},
        "equipment":{"size":13,"items":[]}});
    let items = json!([{"name":"Live potion","slot":13,"quantity":9,"model":22,"code":"ITEM_LIVE",
        "facts":{"rare":false,"level":81}}]);
    let upload = "/v1/telemetry/inventory";
    assert_eq!(send(upload, live(&"b".repeat(32), 1, items.clone())).await, StatusCode::CONFLICT);
    assert_eq!(read(&inventory).await["sections"]["inventory"], saved);
    assert_eq!(send(upload, live(&session, 1, items)).await, StatusCode::NO_CONTENT);
    assert_eq!(read(&inventory).await["sections"], json!({"inventory":[{"name":"Live potion","slot":13,"quantity":9}]}));
    assert_eq!(read(&basic).await["sections"], json!({}));

    assert_eq!(send(upload, live(&session, 2, json!([]))).await, StatusCode::NO_CONTENT);
    assert_eq!(read(&inventory).await["sections"]["inventory"], json!([]));
    app.db(|db| {
        db.execute("UPDATE live_inventory_frames SET at=unixepoch()-6", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read(&inventory).await["sections"]["inventory"], saved);

    let mut next = report(at + 1, &session, 17);
    next["inventory"] = json!([legacy]);
    assert_eq!(send("/v1/report", next).await, StatusCode::NO_CONTENT);
    assert_eq!(read(&inventory).await["sections"]["inventory"],
        json!([{"name":"Legacy potion","slot":13,"quantity":7}]));
    assert_eq!(send("/v1/containers", json!({"server":"Legion","name":"Blade","at":at+1,
        "containers":{"carried":null}})).await, StatusCode::NO_CONTENT);
    assert!(read(&inventory).await["sections"]["inventory"].is_null());
    assert_eq!(send("/v1/report", report(at + 2, &"b".repeat(32), 18)).await, StatusCode::NO_CONTENT);
    assert_eq!(read(&inventory).await["sections"], json!({"inventory":null}));
}

#[tokio::test]
async fn shared_character_art_requires_the_current_link_scope_and_exact_native_item() {
    use futures_util::{SinkExt, StreamExt};
    use resvg::tiny_skia::{Color, Pixmap};
    use sha2::{Digest, Sha256};
    use std::time::Duration;
    use tokio_tungstenite::{connect_async, tungstenite::{Message, client::IntoClientRequest}};

    let (_tmp, mut app, _) = fixture().await;
    let assets = tempfile::tempdir().unwrap();
    let write_icon = |color: Color| {
        let mut image = Pixmap::new(2, 2).unwrap();
        image.fill(color);
        let png = image.encode_png().unwrap();
        let key = format!("{:x}", Sha256::digest(&png));
        std::fs::write(assets.path().join(format!("{key}.png")), &png).unwrap();
        (key, png)
    };
    let (bag_key, bag_png) = write_icon(Color::from_rgba8(86, 130, 153, 255));
    let (worn_key, _) = write_icon(Color::from_rgba8(126, 90, 89, 255));
    let install = |app: &mut crate::db::App, public: bool| {
        let manifest = json!({"version":1,"sets":[{"server":"Legion","public":public,"items":[
            {"model":19,"name":"Native potion","code":"ITEM_BAG","file":bag_key},
            {"model":20,"name":"Native blade","code":"ITEM_WORN","file":worn_key}
        ]}]});
        std::fs::write(assets.path().join("manifest.json"), manifest.to_string()).unwrap();
        app.item_art = Some(crate::item_cards::art::Art::load(assets.path()).unwrap().into());
    };
    install(&mut app, false);
    let private = app.clone();
    install(&mut app, true);

    let owner = auth::random();
    let credential = format!("sroster_{}", auth::random());
    let [basic, bag, worn] = std::array::from_fn::<_, 3, _>(|_| auth::random());
    let owner_digest = auth::digest(&owner);
    let installation_digest = auth::digest(&credential);
    let digests = [auth::digest(&basic), auth::digest(&bag), auth::digest(&worn)];
    let at = chrono::Utc::now().timestamp() - 2;
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'csrf',unixepoch()+600)", [owner_digest])?;
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [installation_digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        db.execute(r#"INSERT INTO sroster_publiclink(id,character_id,digest,label,sections,created_at) VALUES
            (1,1,?1,'Summary','["equipment"]',CURRENT_TIMESTAMP),
            (2,1,?2,'Bag','["inventory"]',CURRENT_TIMESTAMP),
            (3,1,?3,'Worn','["worn"]',CURRENT_TIMESTAMP)"#, digests)?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let publish = async |path: &str, value: Value| {
        let result = api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(value.to_string())).unwrap()).await.unwrap();
        assert_eq!(result.status(), 204);
    };
    let login = "a".repeat(32);
    publish("/v1/report", json!({"version":1,"at":at,"server":"Legion","name":"Blade","level":114,
        "game_session":login,"game_account_id":17,"weapon":"Native blade"})).await;
    let carried = json!({"size":16,"items":[
        {"slot":13,"name":"Native potion","quantity":4,"model":19},
        {"slot":14,"name":"Native potion","quantity":2,"model":19,"code":"WRONG_CODE"}
    ]});
    let equipment = json!({"size":13,"items":[
        {"slot":6,"name":"Native blade","quantity":1,"model":20,"code":"ITEM_WORN","durability":0}
    ]});
    publish("/v1/containers", json!({"at":at,"server":"Legion","name":"Blade",
        "containers":{"carried":carried,"equipment":equipment}})).await;
    let guest = async |state: &crate::db::App, path: &str, token: Option<&str>| {
        let mut request = Request::get(path);
        if let Some(token) = token {
            request = request.header("authorization", format!("Bearer {token}"));
        }
        router(state.clone()).oneshot(request.body(Body::empty()).unwrap()).await.unwrap()
    };
    let profile = async |state: &crate::db::App, token: &str| {
        let response = guest(state, "/api/public/profile", Some(token)).await;
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap()
    };
    let bag_icon = format!("/api/public/profile/icons/{bag_key}");
    let worn_icon = format!("/api/public/profile/icons/{worn_key}");
    assert_eq!(guest(&private, &bag_icon, Some(&bag)).await.status(), 404);
    assert!(profile(&private, &bag).await["sections"]["inventory"][0].get("icon").is_none());
    for token in [None, Some(basic.as_str()), Some(worn.as_str())] {
        assert_eq!(guest(&app, &bag_icon, token).await.status(), 404);
    }
    assert_eq!(guest(&app, &worn_icon, Some(&bag)).await.status(), 404);
    assert_eq!(guest(&app, &worn_icon, Some(&basic)).await.status(), 404);
    assert_eq!(guest(&app, &worn_icon, Some(&worn)).await.status(), 200);
    let image = guest(&app, &bag_icon, Some(&bag)).await;
    assert_eq!(image.status(), 200);
    assert_eq!(image.headers()["cache-control"], "no-store");
    assert_eq!(image.headers()["content-type"], "image/png");
    assert_eq!(to_bytes(image.into_body(), 65536).await.unwrap().as_ref(), bag_png.as_slice());
    assert_eq!(profile(&app, &worn).await["sections"]["worn"], json!([{
        "slot":6,"name":"Native blade","quantity":1,"durability":0,"icon":worn_key
    }]));
    let bag_snapshot = profile(&app, &bag).await;
    assert_eq!(bag_snapshot["sections"], json!({"inventory":[
        {"slot":13,"name":"Native potion","quantity":4,"icon":bag_key},
        {"slot":14,"name":"Native potion","quantity":2}
    ]}));

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut request = format!("ws://{address}/api/public/profile/live").into_client_request().unwrap();
    request.headers_mut().insert("origin", app.origin.parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    socket.send(Message::Text(json!({"token":bag}).to_string().into())).await.unwrap();
    let mut next_frame = async || {
        let message = tokio::time::timeout(Duration::from_secs(2), socket.next()).await.unwrap().unwrap().unwrap();
        serde_json::from_str::<Value>(message.to_text().unwrap()).unwrap()["data"].clone()
    };
    assert_eq!(next_frame().await, bag_snapshot);
    publish("/v1/telemetry/inventory", json!({"at":at,"server":"Legion","name":"Blade","game_session":login,"sequence":1,
        "carried":{"size":16,"items":[]},"equipment":equipment})).await;
    assert_eq!(next_frame().await["sections"]["inventory"], json!([]));
    assert_eq!(guest(&app, &bag_icon, Some(&bag)).await.status(), 404);

    let update = async |method: &str, path: &str, body: &str| {
        api.clone().oneshot(Request::builder().method(method).uri(path)
            .header("cookie", format!("sroster_session={owner}")).header("x-csrf-token", "csrf")
            .header("content-type", "application/json").body(Body::from(body.to_owned())).unwrap()).await.unwrap().status()
    };
    assert_eq!(update("PUT", "/api/links/3/sections/worn", r#"{"included":false}"#).await, 204);
    assert_eq!(guest(&app, &worn_icon, Some(&worn)).await.status(), 404);
    assert_eq!(update("PUT", "/api/links/3/sections/worn", r#"{"included":true}"#).await, 204);
    assert_eq!(guest(&app, &worn_icon, Some(&worn)).await.status(), 200);
    assert_eq!(update("POST", "/api/links/3/revoke", "{}").await, 204);
    assert_eq!(guest(&app, &worn_icon, Some(&worn)).await.status(), 404);
    server.abort();
}

#[tokio::test]
async fn public_profile_stream_follows_link_sections_expiry_and_revocation() {
    use axum::http::StatusCode;
    use futures_util::{SinkExt, StreamExt};
    use std::time::Duration;
    use tokio::net::{TcpListener, TcpStream};
    use tokio_tungstenite::{
        MaybeTlsStream, WebSocketStream, connect_async,
        tungstenite::{Message, client::IntoClientRequest, protocol::frame::coding::CloseCode},
    };

    type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
    async fn receive(socket: &mut Socket) -> Message {
        loop {
            let message = socket.next().await.unwrap().unwrap();
            if !matches!(&message, Message::Text(text) if text.as_str() == r#"{"type":"heartbeat"}"#) {
                return message;
            }
        }
    }
    async fn next(socket: &mut Socket, seconds: u64) -> Message {
        tokio::time::timeout(Duration::from_secs(seconds), receive(socket)).await.unwrap()
    }
    async fn frame(socket: &mut Socket, seconds: u64) -> Value {
        let message = next(socket, seconds).await;
        let value: Value = serde_json::from_str(message.to_text().unwrap()).unwrap();
        assert_eq!(value["type"], "frame");
        value["data"].clone()
    }
    async fn authorize(socket: &mut Socket, token: &str) {
        socket.send(Message::Text(json!({"token":token}).to_string().into())).await.unwrap();
    }
    async fn rejected(socket: &mut Socket) {
        assert!(matches!(next(socket, 2).await,
            Message::Close(Some(close)) if close.code == CloseCode::Policy));
    }

    let (_tmp, app, _) = fixture().await;
    let owner = auth::random();
    let credential = format!("sroster_{}", auth::random());
    let owner_digest = auth::digest(&owner);
    let installation_digest = auth::digest(&credential);
    let at = chrono::Utc::now().timestamp() - 5;
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'csrf',unixepoch()+600)", [owner_digest])?;
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [installation_digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let owner_request = async |method: &str, path: &str, body: Value| {
        api.clone().oneshot(Request::builder().method(method).uri(path)
            .header("cookie", format!("sroster_session={owner}"))
            .header("x-csrf-token", "csrf").header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap()
    };
    let issue = async |label: &str| {
        let response = owner_request("POST", "/api/characters/1/links", json!({"label":label})).await;
        assert_eq!(response.status(), StatusCode::CREATED);
        let data: Value = serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap();
        (data["id"].as_i64().unwrap(), data["url"].as_str().unwrap().split_once('#').unwrap().1.to_owned())
    };
    let profile = async |token: &str| {
        api.clone().oneshot(Request::get("/api/public/profile")
            .header("authorization", format!("Bearer {token}"))
            .body(Body::empty()).unwrap()).await.unwrap()
    };
    let publish = async |path: &str, payload: Value| {
        let response = api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(payload.to_string())).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
    };
    let login = "a".repeat(32);
    publish("/v1/report", json!({"version":1,"at":at,"server":"Legion","name":"Blade","level":114,
        "game_session":login,"game_account_id":42,
        "weapon":"Earlier weapon",
        "region":25000,"location_epoch":0,"zone":"Earlier zone","x":28.5,"y":15.5,"z":7,
        "inventory":[{"name":"Earlier potion","slot":13,"quantity":6,"model":21}]})).await;
    let (link, token) = issue("Guest").await;
    let (_, other_token) = issue("Another guest").await;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let connect = async |origin: &str| {
        let mut request = format!("ws://{address}/api/public/profile/live").into_client_request().unwrap();
        request.headers_mut().insert("origin", origin.parse().unwrap());
        connect_async(request).await
    };
    let wrong = connect("https://unrelated.invalid").await.unwrap_err();
    assert!(matches!(wrong, tokio_tungstenite::tungstenite::Error::Http(response)
        if response.status() == StatusCode::FORBIDDEN));
    let (mut invalid, _) = connect(&app.origin).await.unwrap();
    authorize(&mut invalid, &auth::random()).await;
    rejected(&mut invalid).await;
    let (mut stream, _) = connect(&app.origin).await.unwrap();
    authorize(&mut stream, &token).await;
    let (mut other, _) = connect(&app.origin).await.unwrap();
    authorize(&mut other, &other_token).await;
    let initial = frame(&mut stream, 2).await;
    assert_eq!(frame(&mut other, 2).await, initial);
    let fallback = profile(&token).await;
    assert_eq!(fallback.status(), StatusCode::OK);
    assert_eq!(initial, serde_json::from_slice::<Value>(&to_bytes(fallback.into_body(), 4096).await.unwrap()).unwrap());
    assert_eq!(initial["sections"], json!({}));

    let location = format!("/api/links/{link}/sections/location");
    assert_eq!(owner_request("PUT", &location, json!({"included":true})).await.status(), StatusCode::NO_CONTENT);
    let reported_location = frame(&mut stream, 2).await;
    assert_eq!(reported_location["sections"]["location"], json!({"x":28.5,"y":15.5,"zone":"Earlier zone"}));
    let movement = |sequence, region, x, zone: Option<&str>| {
        let mut body = json!({"at":at,"server":"Legion","name":"Blade","game_session":login,
            "sequence":sequence,"teleport":0,"position":{"region":region,"x":x,"y":16.25,"z":8.75},
            "values":{"hp":234,"gold":678}});
        if let Some(zone) = zone {
            body["values"]["zone"] = json!(zone);
        }
        body
    };
    let measurements = "/v1/telemetry/live";
    publish(measurements, movement(1, 25000, 30.5, None)).await;
    assert_eq!(frame(&mut stream, 2).await["sections"]["location"], json!({"x":30.5,"y":16.25,"zone":"Earlier zone"}));
    publish(measurements, movement(2, 25001, 31.5, None)).await;
    assert_eq!(frame(&mut stream, 2).await["sections"]["location"], json!({"x":31.5,"y":16.25}));
    publish(measurements, movement(3, 25001, 31.5, Some("Current zone"))).await;
    let live_location = frame(&mut stream, 2).await;
    assert_eq!(live_location["sections"], json!({"location":{"x":31.5,"y":16.25,"zone":"Current zone"}}));
    let current = profile(&token).await;
    assert_eq!(live_location, serde_json::from_slice::<Value>(&to_bytes(current.into_body(), 4096).await.unwrap()).unwrap());
    let private = profile(&other_token).await;
    assert_eq!(initial, serde_json::from_slice::<Value>(&to_bytes(private.into_body(), 4096).await.unwrap()).unwrap());
    assert!(tokio::time::timeout(Duration::from_millis(150), receive(&mut other)).await.is_err());
    assert_eq!(frame(&mut stream, 8).await, reported_location);

    publish(measurements, movement(4, 25000, 33.5, Some("Current zone"))).await;
    assert_eq!(frame(&mut stream, 2).await["sections"]["location"]["x"], 33.5);
    let mut missing_position = movement(5, 25001, 34.5, Some("Unbound zone"));
    missing_position.as_object_mut().unwrap().remove("position");
    publish(measurements, missing_position).await;
    assert_eq!(frame(&mut stream, 2).await, reported_location);
    publish(measurements, movement(6, 25000, 35.5, Some("Current zone"))).await;
    assert_eq!(frame(&mut stream, 2).await["sections"]["location"]["x"], 35.5);
    let mut teleported = movement(7, 25000, 35.5, None);
    teleported["teleport"] = json!(1);
    teleported.as_object_mut().unwrap().remove("position");
    publish(measurements, teleported).await;
    assert_eq!(frame(&mut stream, 2).await["sections"]["location"], json!({}));
    assert!(!initial.to_string().contains("location_epoch"));
    assert_eq!(owner_request("PUT", &location, json!({"included":false})).await.status(), StatusCode::NO_CONTENT);
    assert_eq!(frame(&mut stream, 2).await, initial);

    let level_sample = |sequence, level| json!({"server":"Legion","name":"Blade","at":at,
        "game_session":login,"sequence":sequence,"teleport":1,"values":{"level":level,"gold":987}});
    publish(measurements, level_sample(8, 115)).await;
    let mut leveled = initial.clone();
    leveled["character"]["level"] = json!(115);
    assert_eq!(frame(&mut stream, 2).await, leveled);
    assert_eq!(frame(&mut other, 2).await, leveled);
    publish(measurements, level_sample(6, 124)).await;
    assert_eq!(leveled, serde_json::from_slice::<Value>(
        &to_bytes(profile(&other_token).await.into_body(), 4096).await.unwrap()).unwrap());
    publish(measurements, level_sample(9, 0)).await;
    assert_eq!(frame(&mut stream, 2).await, initial);
    assert_eq!(frame(&mut other, 2).await, initial);

    let section = format!("/api/links/{link}/sections/inventory");
    assert_eq!(owner_request("PUT", &section, json!({"included":true})).await.status(), StatusCode::NO_CONTENT);
    let durable = frame(&mut stream, 2).await;
    assert_eq!(durable["sections"]["inventory"], json!([{"name":"Earlier potion","slot":13,"quantity":6}]));
    publish("/v1/telemetry/inventory", json!({"at":at,"server":"Legion","name":"Blade","game_session":login,
        "sequence":1,"carried":{"size":16,"items":[{"name":"Live potion","slot":13,"quantity":4,"model":27}]},
        "equipment":{"size":13,"items":[{"name":"Private worn item","slot":0,"quantity":1}]}})).await;
    assert_eq!(frame(&mut stream, 2).await["sections"]["inventory"],
        json!([{"name":"Live potion","slot":13,"quantity":4}]));
    assert!(tokio::time::timeout(Duration::from_millis(150), receive(&mut other)).await.is_err());
    assert_eq!(frame(&mut stream, 8).await, durable);

    assert_eq!(owner_request("PUT", &section, json!({"included":false})).await.status(), StatusCode::NO_CONTENT);
    assert_eq!(frame(&mut stream, 2).await, initial);

    let worn = format!("/api/links/{link}/sections/worn");
    assert_eq!(owner_request("PUT", &worn, json!({"included":true})).await.status(), StatusCode::NO_CONTENT);
    assert_eq!(frame(&mut stream, 2).await["sections"], json!({"worn":null}));
    publish("/v1/containers", json!({"at":at,"server":"Legion","name":"Blade","containers":{
        "equipment":{"size":13,"items":[
            {"name":"Saved blade","slot":6,"model":731,"code":"ITEM_FIXTURE_BLADE","quantity":1,"plus":5,"durability":0},
            {"name":"Private job suit","slot":8,"model":732,"quantity":1}]},
        "storage":{"size":16,"items":[{"name":"Private storage","slot":0,"quantity":1}]}
    }})).await;
    let saved_worn = frame(&mut stream, 2).await;
    assert_eq!(saved_worn["sections"], json!({"worn":[{"name":"Saved blade","slot":6,"quantity":1,"plus":5,"durability":0}]}));
    publish("/v1/telemetry/inventory", json!({"at":at,"server":"Legion","name":"Blade","game_session":login,
        "sequence":2,"carried":{"size":16,"items":[{"name":"Private bag","slot":13,"quantity":2}]},
        "equipment":{"size":13,"items":[
            {"name":"Native arrows","slot":7,"model":733,"quantity":88,"facts":{"level":1}},
            {"name":"Current blade","slot":6,"model":734,"quantity":1,"plus":7,"durability":20},
            {"name":"Headgear","slot":0,"quantity":1,"durability":5},
            {"name":"Ring","slot":11,"quantity":1,"durability":0},
            {"name":"Private job suit","slot":8,"model":732,"quantity":1,"durability":1}]}})).await;
    let live_worn = frame(&mut stream, 2).await;
    assert_eq!(live_worn["sections"], json!({"worn":[
        {"name":"Headgear","slot":0,"quantity":1,"durability":5},
        {"name":"Current blade","slot":6,"quantity":1,"plus":7,"durability":20},
        {"name":"Native arrows","slot":7,"quantity":88},
        {"name":"Ring","slot":11,"quantity":1,"durability":0},
    ]}));
    let current = profile(&token).await;
    assert_eq!(live_worn, serde_json::from_slice::<Value>(&to_bytes(current.into_body(), 4096).await.unwrap()).unwrap());
    let summary_link = owner_request("POST", "/api/characters/1/links", json!({
        "label":"Equipment summary","sections":["equipment"]
    })).await;
    assert_eq!(summary_link.status(), StatusCode::CREATED);
    let summary_link: Value = serde_json::from_slice(&to_bytes(summary_link.into_body(), 4096).await.unwrap()).unwrap();
    let summary_token = summary_link["url"].as_str().unwrap().split_once('#').unwrap().1;
    let (mut summary_stream, _) = connect(&app.origin).await.unwrap();
    authorize(&mut summary_stream, summary_token).await;
    let live_summary = frame(&mut summary_stream, 2).await;
    assert_eq!(live_summary["sections"], json!({"equipment":{
        "weapon":"Current blade +7","shield":"Native arrows","durability":5
    }}));
    assert_eq!(live_summary, serde_json::from_slice::<Value>(
        &to_bytes(profile(summary_token).await.into_body(), 4096).await.unwrap()).unwrap());

    publish("/v1/telemetry/inventory", json!({"at":at,"server":"Legion","name":"Blade","game_session":login,
        "sequence":3,"carried":{"size":16,"items":[]},"equipment":{"size":13,"items":[]}})).await;
    assert_eq!(frame(&mut stream, 2).await["sections"], json!({"worn":[]}));
    assert_eq!(frame(&mut summary_stream, 2).await["sections"],
        json!({"equipment":{"weapon":null,"shield":null,"durability":null}}));
    app.db(|db| {
        db.execute("UPDATE live_inventory_frames SET at=unixepoch()-6 WHERE character=1 AND kind='equipment'", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    assert_eq!(frame(&mut stream, 2).await, saved_worn);
    let fallback = frame(&mut summary_stream, 2).await;
    assert_eq!(fallback["sections"], json!({"equipment":{"weapon":"Earlier weapon"}}));
    assert_eq!(fallback, serde_json::from_slice::<Value>(
        &to_bytes(profile(summary_token).await.into_body(), 4096).await.unwrap()).unwrap());
    publish("/v1/telemetry/inventory", json!({"at":at,"server":"Legion","name":"Blade","game_session":login,
        "sequence":4,"carried":{"size":16,"items":[]},"equipment":{"size":13,"items":[
            {"name":"Damaged blade","slot":6,"quantity":1,"durability":0}
        ]}})).await;
    assert_eq!(frame(&mut stream, 2).await["sections"]["worn"][0]["name"], "Damaged blade");
    assert_eq!(frame(&mut summary_stream, 2).await["sections"],
        json!({"equipment":{"weapon":"Damaged blade","shield":null,"durability":0}}));
    let next_login = "b".repeat(32);
    let activity_report = |at, login: &str| json!({"version":1,"at":at,"server":"Legion","name":"Blade","level":114,
        "game_session":login,"game_account_id":43,"region":25000,"location_epoch":0,
        "mobs":["Reported monster"],"bank_gold":123});
    publish("/v1/report", activity_report(at+1, &next_login)).await;
    assert_eq!(frame(&mut stream, 2).await["sections"], json!({"worn":null}));
    assert_eq!(frame(&mut summary_stream, 2).await["sections"], json!({"equipment":{}}));
    let equipment = format!("/api/links/{}/sections/equipment", summary_link["id"]);
    assert_eq!(owner_request("PUT", &equipment, json!({"included":false})).await.status(), StatusCode::NO_CONTENT);
    assert_eq!(frame(&mut summary_stream, 2).await, initial);
    assert_eq!(owner_request("PUT", &worn, json!({"included":false})).await.status(), StatusCode::NO_CONTENT);
    assert_eq!(frame(&mut stream, 2).await, initial);

    let activity = format!("/api/links/{link}/sections/activity");
    assert_eq!(owner_request("PUT", &activity, json!({"included":true})).await.status(), StatusCode::NO_CONTENT);
    let reported_activity = frame(&mut stream, 2).await;
    assert_eq!(reported_activity["sections"], json!({"activity":{"online":true,"mobs":["Reported monster"]}}));
    let monster_sample = |sequence, mobs: Value| json!({"server":"Legion","name":"Blade","at":at+1,
        "game_session":next_login,"sequence":sequence,"teleport":0,"values":{"mobs":mobs,"hp":199,"gold":94}});
    publish(measurements, monster_sample(1, json!(["Current monster"]))).await;
    let current = frame(&mut stream, 2).await;
    assert_eq!(current["sections"], json!({"activity":{"online":true,"mobs":["Current monster"]}}));
    assert_eq!(current, serde_json::from_slice::<Value>(
        &to_bytes(profile(&token).await.into_body(), 4096).await.unwrap()).unwrap());
    let basic = profile(&other_token).await;
    assert_eq!(initial, serde_json::from_slice::<Value>(&to_bytes(basic.into_body(), 4096).await.unwrap()).unwrap());
    let mut sparse_crossing = monster_sample(2, Value::Null);
    sparse_crossing["position"] = json!({"region":25001,"x":30,"y":40,"z":0});
    sparse_crossing["values"].as_object_mut().unwrap().remove("mobs");
    publish(measurements, sparse_crossing).await;
    assert_eq!(frame(&mut stream, 2).await["sections"]["activity"]["mobs"], Value::Null);
    let mut sparse_teleport = monster_sample(3, Value::Null);
    sparse_teleport["teleport"] = json!(1);
    sparse_teleport["position"] = json!({"region":25000,"x":30,"y":40,"z":0});
    sparse_teleport["values"].as_object_mut().unwrap().remove("mobs");
    publish(measurements, sparse_teleport).await;
    let during_teleport: Value = serde_json::from_slice(
        &to_bytes(profile(&token).await.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(during_teleport["sections"], json!({"activity":{"online":true,"mobs":null}}));
    let with_level = |mut sample: Value| {
        sample["values"]["level"] = json!(115);
        sample
    };
    let mut empty = with_level(monster_sample(4, json!([])));
    empty["teleport"] = json!(1);
    publish(measurements, empty).await;
    let empty_mobs = frame(&mut stream, 2).await;
    assert_eq!(empty_mobs["sections"]["activity"]["mobs"], json!([]));
    assert_eq!(empty_mobs["character"], leveled["character"]);
    assert_eq!(frame(&mut other, 2).await, leveled);
    assert_eq!(frame(&mut stream, 8).await, reported_activity);
    assert_eq!(frame(&mut other, 2).await, initial);

    let lost = |login: &str| json!({"server":"Legion","name":"Blade","at":at+1,"events":[
        {"id":uuid::Uuid::new_v4(),"kind":"game_disconnect","at":at+2,"disconnect_session":login}
    ]});
    let mut resumed = with_level(monster_sample(5, json!(["Current monster"])));
    resumed["teleport"] = json!(1);
    publish(measurements, resumed).await;
    let mut current_with_level = current.clone();
    current_with_level["character"]["level"] = json!(115);
    assert_eq!(frame(&mut stream, 2).await, current_with_level);
    assert_eq!(frame(&mut other, 2).await, leveled);
    publish("/v1/events", lost(&login)).await;
    assert_eq!(current_with_level, serde_json::from_slice::<Value>(
        &to_bytes(profile(&token).await.into_body(), 4096).await.unwrap()).unwrap());
    publish("/v1/events", lost(&next_login)).await;
    let offline = frame(&mut stream, 2).await;
    assert_eq!(offline["character"], initial["character"]);
    assert_eq!(offline["sections"], json!({"activity":{"online":false,"mobs":["Reported monster"]}}));
    assert_eq!(frame(&mut other, 2).await, initial);
    publish("/v1/report", activity_report(at+3, &next_login)).await;
    assert_eq!(offline, serde_json::from_slice::<Value>(
        &to_bytes(profile(&token).await.into_body(), 4096).await.unwrap()).unwrap());
    publish("/v1/report", activity_report(at+4, &"c".repeat(32))).await;
    assert_eq!(frame(&mut stream, 2).await, reported_activity);

    let private_read = async |path: &str| {
        let response = owner_request("GET", path, Value::Null).await;
        assert_eq!(response.status(), StatusCode::OK);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap()
    };
    let before = private_read("/api/party").await;
    assert_eq!(before["online"], 1);
    assert_eq!(before["members"][0]["publisher_fresh"], true);
    assert_eq!(before["training"]["nearby_monsters"], json!(["Reported monster"]));

    assert_eq!(owner_request("POST", "/api/installations/1/revoke", json!({})).await.status(), StatusCode::NO_CONTENT);
    assert_eq!(frame(&mut stream, 2).await, offline);
    assert_eq!(offline, serde_json::from_slice::<Value>(
        &to_bytes(profile(&token).await.into_body(), 4096).await.unwrap()).unwrap());
    let roster = private_read("/api/party").await;
    assert_eq!(roster["online"], 0);
    assert_eq!(roster["training"], json!({"areas":[],"nearby_monsters":[]}));
    assert_eq!(private_read("/api/party/training").await, roster["training"]);
    let detail = private_read("/api/characters/1").await;
    for member in [&roster["members"][0], &detail["character"]] {
        assert_eq!(member["name"], "Blade");
        assert_eq!(member["publisher_fresh"], false);
        assert_eq!(member["online"], false);
        assert!(member["game_disconnected_at"].is_null());
    }

    assert_eq!(owner_request("PUT", &activity, json!({"included":false})).await.status(), StatusCode::NO_CONTENT);
    assert_eq!(frame(&mut stream, 2).await, initial);

    let revoke = format!("/api/links/{link}/revoke");
    assert_eq!(owner_request("POST", &revoke, json!({})).await.status(), StatusCode::NO_CONTENT);
    rejected(&mut stream).await;
    assert_eq!(profile(&token).await.status(), StatusCode::NOT_FOUND);
    assert_eq!(profile(&other_token).await.status(), StatusCode::OK);
    assert!(tokio::time::timeout(Duration::from_millis(150), receive(&mut other)).await.is_err());
    server.abort();
}

#[tokio::test]
async fn revoked_or_expired_permissions_cannot_restore_pending_commands() {
    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let publisher = format!("sroster_{}", auth::random());
    let login = "a".repeat(32);
    let owner_hash = auth::digest(&owner);
    let publisher_hash = auth::digest(&publisher);
    let reported_login = login.clone();
    let code = uuid::Uuid::new_v4().simple().to_string();
    let stored_code = code.clone();
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [owner_hash])?;
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [publisher_hash])?;
        db.execute("UPDATE sroster_player SET friend_code=?1 WHERE id=2", [stored_code])?;
        db.execute_batch(
            "INSERT INTO sroster_gameaccount VALUES(7,'Legion',10,1);
             UPDATE sroster_character SET account_id=7,
               latest=json_set(latest,'$.bot_controls',json('true'),'$.sort_controls',json('true')) WHERE id=1;",
        )?;
        crate::social::bind_report(db, 1, 1, Some(7), None, Some(&reported_login))?;
        Ok(())
    }).await.unwrap();
    let service = router(app.clone());
    let post = async |path: &str, session: &str, body: Value| {
        let response = service.clone().oneshot(Request::post(path)
            .header("cookie", format!("sroster_session={session}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap();
        let status = response.status().as_u16();
        let body = to_bytes(response.into_body(), 8192).await.unwrap();
        (status, serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null))
    };
    let native = async |path: &str| {
        let response = service.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {publisher}"))
            .header("content-type", "application/json")
            .body(Body::from(json!({"server":"Legion","name":"Blade","game_session":login,
                "authorize_dispatch":true,"success":true}).to_string())).unwrap()).await.unwrap();
        let status = response.status().as_u16();
        let body = to_bytes(response.into_body(), 8192).await.unwrap();
        (status, serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null))
    };
    let queue = async |action: &str, key: uuid::Uuid| {
        let (status, body) = post("/api/characters/1/commands", &friend,
            json!({"action":action,"request_id":key})).await;
        assert_eq!(status, 202);
        body["id"].as_str().unwrap().to_owned()
    };
    let receipt = async |id: &str| {
        let response = service.clone().oneshot(Request::get(format!("/api/characters/1/commands?id={id}"))
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        let body: Value = serde_json::from_slice(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap();
        body["commands"][0]["status"].as_str().unwrap().to_owned()
    };
    let account = json!({"scope":"account","access":"play","targets":[7],"friend_code":code,"duration_seconds":3600});
    let narrower = json!({"scope":"character","access":"read","permissions":["run_bot"],"targets":[1],"friend_code":code});
    assert_eq!(post("/api/grants", &owner, account.clone()).await.0, 204);
    assert_eq!(post("/api/grants", &owner, narrower).await.0, 204);

    let claim = "/v1/commands/next";
    let authorized = queue("start_bot", uuid::Uuid::new_v4()).await;
    assert_eq!(native(claim).await.1["command"]["id"], authorized);
    assert_eq!(native(&format!("/v1/commands/{authorized}/authorize")).await.0, 204);
    let waiting_for_authorization = queue("sort_inventory", uuid::Uuid::new_v4()).await;
    assert_eq!(native(claim).await.1["command"]["id"], waiting_for_authorization);
    let covered = queue("stop_bot", uuid::Uuid::new_v4()).await;
    let retry_key = uuid::Uuid::new_v4();
    let withdrawn = queue("sort_inventory", retry_key).await;

    let grant = app.db(|db| Ok(db.query_row("SELECT id FROM sroster_friendgrant WHERE account_id=7 AND grantee_id=2",
        [], |row| row.get::<_, i64>(0))?)).await.unwrap();
    assert_eq!(post(&format!("/api/grants/{grant}/revoke"), &owner, json!({})).await.0, 204);
    assert_eq!(receipt(&authorized).await, "dispatched");
    assert_eq!(receipt(&covered).await, "queued");
    assert_eq!(receipt(&waiting_for_authorization).await, "cancelled");
    assert_eq!(receipt(&withdrawn).await, "cancelled");

    assert_eq!(post("/api/grants", &owner, account.clone()).await.0, 204);
    assert_eq!(queue("sort_inventory", retry_key).await, withdrawn);
    assert_eq!(native(&format!("/v1/commands/{waiting_for_authorization}/authorize")).await.0, 404);
    assert_eq!(native(&format!("/v1/commands/{authorized}/ack")).await.0, 204);
    assert_eq!(native(claim).await.1["command"]["id"], covered);
    assert!(native(claim).await.1["command"].is_null());

    let expired = queue("sort_inventory", uuid::Uuid::new_v4()).await;
    app.db(|db| {
        db.execute("UPDATE friend_grant_expirations SET expires_at=unixepoch()", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(post("/api/grants", &owner, account.clone()).await.0, 204);
    assert_eq!(receipt(&expired).await, "cancelled");

    let downgraded = queue("sort_inventory", uuid::Uuid::new_v4()).await;
    let mut read_account = account;
    read_account["access"] = json!("read");
    assert_eq!(post("/api/grants", &owner, read_account).await.0, 204);
    assert_eq!(receipt(&downgraded).await, "cancelled");
}

#[tokio::test]
async fn a_gameplay_grant_expires_independently_of_overlapping_read_access() {
    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let publisher = format!("sroster_{}", auth::random());
    let owner_hash = auth::digest(&owner);
    let pub_hash = auth::digest(&publisher);
    let code = uuid::Uuid::new_v4().simple().to_string();
    let friend_code = code.clone();
    app.db(move|db|{
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)",[owner_hash])?;
        db.execute("UPDATE sroster_player SET friend_code=?1 WHERE id=2",[friend_code])?;
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1",[pub_hash])?;
        db.execute_batch("INSERT INTO sroster_gameaccount VALUES(7,'Legion',10,1);
            UPDATE sroster_character SET account_id=7,latest=json_set(latest,'$.bot_controls',json('true'));
            INSERT INTO sroster_character(name,server,owner_id,installation_id,account_id,received_at,reported_at,latest,xp_samples)
                VALUES('Future','Legion',1,1,7,CURRENT_TIMESTAMP,unixepoch(),'{}','[]');")?;
        Ok(())
    }).await.unwrap();
    let service = router(app.clone());
    let change = async |path: &str, token: &str, data: Value| {
        service
            .clone()
            .oneshot(
                Request::post(path)
                    .header("cookie", format!("sroster_session={token}"))
                    .header("x-csrf-token", "fixture-csrf")
                    .header("content-type", "application/json")
                    .body(Body::from(data.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap()
            .status()
    };
    let get = async |path: &str, session: &str| {
        let res = service
            .clone()
            .oneshot(
                Request::get(path)
                    .header("cookie", format!("sroster_session={session}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        serde_json::from_slice::<Value>(&to_bytes(res.into_body(), 32000).await.unwrap()).unwrap()
    };
    let grant = json!({"friend_code":code,"targets":[7],"scope":"account","access":"play"});
    let mut timed = grant.clone();
    timed["duration_seconds"] = json!(3600);
    assert_eq!(change("/api/grants", &owner, timed).await, 204);
    assert_eq!(get("/api/characters/1", &friend).await["access"], "play");
    assert_eq!(get("/api/characters/2", &friend).await["access"], "play");
    let command = json!({"action":"stop_bot","request_id":uuid::Uuid::new_v4()});
    assert_eq!(
        change("/api/characters/1/commands", &friend, command).await,
        202
    );
    app.db(|db| {
        db.execute(
            "UPDATE friend_grant_expirations SET expires_at=unixepoch()",
            [],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    // Older clients can edit access without extending its lifetime.
    assert_eq!(change("/api/grants", &owner, grant.clone()).await, 204);
    let list = get("/api/grants", &owner).await;
    assert!(
        list["grants"]
            .as_array()
            .unwrap()
            .iter()
            .any(|g| g["expired"] == true)
    );
    let members = get("/api/party", &friend).await;
    assert_eq!(members["members"].as_array().unwrap().len(), 1);
    assert_eq!(members["members"][0]["access"], "read");
    let poll = Request::post("/v1/commands/next")
        .header("authorization", format!("Bearer {publisher}"))
        .header("content-type", "application/json")
        .body(Body::from(r#"{"server":"Legion","name":"Blade"}"#))
        .unwrap();
    let result = service.clone().oneshot(poll).await.unwrap();
    assert_eq!(result.status(), 200);
    assert_eq!(
        serde_json::from_slice::<Value>(&to_bytes(result.into_body(), 4096).await.unwrap())
            .unwrap()["command"],
        Value::Null
    );
    let mut renewed = grant;
    renewed["duration_seconds"] = Value::Null;
    assert_eq!(change("/api/grants", &owner, renewed).await, 204);
    assert_eq!(get("/api/characters/2", &friend).await["access"], "play");
}

#[tokio::test]
async fn character_selection_grants_are_atomic_and_cannot_be_reshared() {
    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let owner_hash = auth::digest(&owner);
    let friend_code = uuid::Uuid::new_v4().simple().to_string();
    let unrelated_code = uuid::Uuid::new_v4().simple().to_string();
    let codes = (friend_code.clone(), unrelated_code.clone());
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)",[owner_hash])?;
        db.execute("UPDATE sroster_player SET friend_code=?1 WHERE id=2",[codes.0])?;
        db.execute("INSERT INTO sroster_player VALUES(3,'issuer','other','Other',?1)",[codes.1])?;
        db.execute_batch("DELETE FROM sroster_friendgrant;
          INSERT INTO sroster_installation(id,name,credential_digest,created_at,owner_id)
          VALUES(2,'Other PC','synthetic-other',CURRENT_TIMESTAMP,3);
          INSERT INTO sroster_character(name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
          VALUES('Second','Legion',1,1,CURRENT_TIMESTAMP,unixepoch(),'{}','[]'),
                ('Another owner','Legion',3,2,CURRENT_TIMESTAMP,unixepoch(),'{}','[]');")?;
        Ok(())
    }).await.unwrap();
    let service = router(app.clone());
    let share = async |as_user: &str, recipient: &str, ids: Value| {
        let body = json!({"scope":"character","access":"read","targets":ids,"friend_code":recipient,"duration_seconds":3600});
        service
            .clone()
            .oneshot(
                Request::post("/api/grants")
                    .header("cookie", format!("sroster_session={as_user}"))
                    .header("x-csrf-token", "fixture-csrf")
                    .header("content-type", "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap()
            .status()
    };
    let grants = async || {
        app.db(|db| {
            Ok(
                db.query_row("SELECT count(*) FROM active_friend_grants", [], |r| {
                    r.get::<_, u32>(0)
                })?,
            )
        })
        .await
        .unwrap()
    };
    assert_eq!(share(&owner, &friend_code, json!([1, 3])).await, 404);
    assert_eq!(grants().await, 0);
    assert_eq!(share(&owner, &friend_code, json!([1, 2])).await, 204);
    assert_eq!(grants().await, 2);
    assert_eq!(share(&friend, &unrelated_code, json!([1, 2])).await, 404);
    assert_eq!(grants().await, 2);
}
