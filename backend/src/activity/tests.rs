use axum::{body::{Body, to_bytes}, http::Request};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::time::Duration;
use tokio_tungstenite::{connect_async, tungstenite::{Message, client::IntoClientRequest}};
use tower::ServiceExt;

use crate::{auth, router, tests::fixture};

#[tokio::test]
async fn private_activity_follows_the_accepted_character_report_and_current_grant() {
    let (_tmp, app, viewer) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let owner = auth::random();
    let owner_digest = auth::digest(&owner);
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'owner-csrf',unixepoch()+600)", [owner_digest])?;
        Ok(())
    }).await.unwrap();
    let service = router(app.clone());
    let get = async |path: &str, session: Option<&str>| {
        let mut request = Request::get(path);
        if let Some(token) = session {
            request = request.header("cookie", format!("sroster_session={token}"));
        }
        service.clone().oneshot(request.body(Body::empty()).unwrap()).await.unwrap()
    };
    let publish = async |report: Value| {
        service.clone().oneshot(Request::post("/v1/report")
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(report.to_string())).unwrap()).await.unwrap().status()
    };
    let path = "/api/characters/1/activity";
    let snapshot = async || -> Value {
        let response = get(path, Some(&viewer)).await;
        assert_eq!(response.status(), 200);
        serde_json::from_slice(&to_bytes(response.into_body(), 65536).await.unwrap()).unwrap()
    };
    assert_eq!(get(path, None).await.status(), 401);
    assert!(snapshot().await["observations"].is_null());
    let mut report = json!({"version":1,"at":chrono::Utc::now().timestamp()+1,"level":114,
        "server":"Legion","name":"Blade","game_account_id":17,"activity":{
            "quests":[{"id":1044,"name":"Primer","npcs":[{"model":278,"name":"Manager"}],
                "objectives_completed":true,"completed":false}],
            "pets":[{"kind":"pick","model":7493,"mounted":false}],
            "mastery":{"profile":"Default","disciplines":[{"id":3,"name":"Fire","level":64},{"id":4,"name":"Sword","level":0}],
                "skills":[{"id":99,"name":"Aura ","mastery":3,"level":18,"active":false,"can_cast":true,"book":20}],
                "catalog":[{"id":20,"mastery":3,"series":1,"name":"Aura ","required_level":20},
                    {"id":20,"mastery":4,"series":0,"name":"Second discipline","required_level":12}]},
            "town_shops":{"limited":false,"shops":[{"model":2005,"name":"Herbalist","items":[
                {"page":0,"slot":1,"model":132,"name":"Potion"},
                {"page":1,"slot":1,"model":132,"name":"Potion"}
            ]}]}
        }});
    assert_eq!(publish(report.clone()).await, 204);
    let first = snapshot().await;
    assert_eq!(first["fresh"], true);
    assert_eq!(first["observations"]["quests"][0]["npcs"][0]["name"], "Manager");
    assert_eq!(first["observations"]["pets"][0]["model"], 7493);
    assert_eq!(first["observations"]["mastery"]["catalog"], report["activity"]["mastery"]["catalog"]);
    assert_eq!(first["observations"]["mastery"]["skills"][0]["book"], 20);
    assert_eq!(first["observations"]["town_shops"], report["activity"]["town_shops"]);
    let detail = get("/api/characters/1", Some(&viewer)).await;
    let detail: Value = serde_json::from_slice(&to_bytes(detail.into_body(), 65536).await.unwrap()).unwrap();
    assert!(detail["character"].get("activity").is_none());
    let exported = async |session: &str| -> Value {
        let response = get("/api/account/export", Some(session)).await;
        assert_eq!(response.status(), 200);
        serde_json::from_slice(&to_bytes(response.into_body(), 65536).await.unwrap()).unwrap()
    };
    assert_eq!(exported(&viewer).await["activity"], json!([]));
    assert_eq!(exported(&owner).await["activity"][0]["observations"], first["observations"]);

    let at = report["at"].as_i64().unwrap();
    report["activity"] = json!({"quests":[],"pets":null,"town_shops":{"shops":[],"limited":false}});
    assert_eq!(publish(report.clone()).await, 204);
    assert_eq!(snapshot().await, first);
    report["at"] = json!(at + 1);
    assert_eq!(publish(report.clone()).await, 204);
    assert_eq!(snapshot().await["observations"], report["activity"]);
    app.db(|db| {
        db.execute("UPDATE sroster_character SET received_at=datetime('now','-91 seconds') WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(snapshot().await["fresh"], false);

    report["at"] = json!(at + 2);
    report["activity"]["pets"] = json!([{"kind":"pick","native_instance":17}]);
    assert_eq!(publish(report.clone()).await, 204);
    assert!(snapshot().await["observations"].is_null());
    report["at"] = json!(at + 3);
    report["activity"] = json!({"quests":[],"pets":[],"town_shops":{"limited":false,
        "shops":[{"model":2005,"name":"Herbalist","items":[
            {"page":0,"slot":1,"model":132,"name":"Potion"},
            {"page":0,"slot":1,"model":133,"name":"Potion"}
        ]}]
    }});
    assert_eq!(publish(report.clone()).await, 204);
    assert!(snapshot().await["observations"].is_null());
    report["at"] = json!(at + 4);
    report["game_account_id"] = json!(18);
    report.as_object_mut().unwrap().remove("activity");
    assert_eq!(publish(report).await, 204);
    assert!(snapshot().await["at"].is_null());
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(get(path, Some(&viewer)).await.status(), 404);
}

#[tokio::test]
async fn town_shops_follow_live_region_teleport_and_access() {
    let (_tmp, app, viewer) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let digest = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 3;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let service = router(app.clone());
    let publish = async |path: &str, value: Value| service.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}")).header("content-type", "application/json")
        .body(Body::from(value.to_string())).unwrap()).await.unwrap();
    let read = async || {
        let response = service.clone().oneshot(Request::get("/api/characters/1/activity?town_shops_only=true")
            .header("cookie", format!("sroster_session={viewer}")).body(Body::empty()).unwrap()).await.unwrap();
        let status = response.status();
        let data: Value = serde_json::from_slice(&to_bytes(response.into_body(), 65_536).await.unwrap()).unwrap();
        (status, data)
    };
    let session = "a".repeat(32);
    let stock = json!({"limited":false,"shops":[{"model":13,"name":"Herbalist","items":[
        {"page":0,"slot":2,"model":132,"name":"Potion"},{"page":1,"slot":3,"model":132,"name":"Potion"}
    ]}]});
    let report = |time, live, game_locale: Option<i64>| json!({"version":1,"at":time,"level":114,"server":"Legion","name":"Blade",
        "game_account_id":17,"game_session":session,"town_shops_live":live,
        "game_locale":game_locale,
        "activity":{"quests":[],"pets":[],"town_shops":stock}});
    let sample = |report_at, sequence, teleport, region, shops: Option<Value>| {
        let mut value = json!({"server":"Legion","name":"Blade","at":report_at,"game_session":session,
            "sequence":sequence,"teleport":teleport,"observed_at":chrono::Utc::now().timestamp(),
            "position":{"region":region,"x":20,"y":30,"z":0}});
        if let Some(shops) = shops { value["town_shops"] = json!({"rows":shops}); }
        value
    };
    assert_eq!(publish("/v1/report", report(at, false, None)).await.status(), 204);
    let legacy = read().await.1;
    assert_eq!(legacy["observations"]["town_shops"], stock);
    assert_eq!(legacy["search_locale"], Value::Null);
    let live_path = "/v1/telemetry/live";
    assert_eq!(publish(live_path, sample(at, 1, 0, 12, Some(stock.clone()))).await.status(), 409);
    let accepted = publish("/v1/report", report(at + 1, true, Some(crate::native_labels::TRSRO_LOCALE))).await;
    assert_eq!(accepted.status(), 204);
    assert_eq!(accepted.headers()["x-sroster-live-town-shops"], "1");
    let bootstrap = read().await.1;
    assert_eq!(bootstrap["observations"]["town_shops"], stock);
    assert_eq!(bootstrap["search_locale"], "tr");
    assert!(bootstrap.get("town_shops_live").is_none());

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let router = service.clone();
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
    request.headers_mut().insert("origin", app.origin.parse().unwrap());
    request.headers_mut().insert("cookie", format!("sroster_session={viewer}").parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    let view = json!({"topic":"town_shops","character":1});
    socket.send(Message::Text(json!({"type":"subscribe","views":[view]}).to_string().into())).await.unwrap();
    let next = async |socket: &mut tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>| {
        tokio::time::timeout(Duration::from_secs(3), async {
            while let Some(message) = socket.next().await {
                let Message::Text(text) = message.unwrap() else { continue; };
                let frame: Value = serde_json::from_str(text.as_str()).unwrap();
                if frame["view"] == view { return frame["data"].clone(); }
            }
            panic!("Town shop subscription closed");
        }).await.unwrap()
    };
    assert_eq!(next(&mut socket).await, bootstrap);
    assert_eq!(publish(live_path, sample(at + 1, 2, 0, 12, Some(stock.clone()))).await.status(), 204);
    let live = next(&mut socket).await;
    assert_eq!(live, read().await.1);
    assert_eq!(live["observations"]["town_shops"], stock);
    assert!(live["observations"]["pets"].is_null());
    assert_eq!(live["search_locale"], "tr");
    assert_eq!(live["town_shops_live"], true);

    assert_eq!(publish(live_path, sample(at + 1, 3, 0, 12, None)).await.status(), 204);
    assert_eq!(read().await.1, live);
    assert_eq!(publish(live_path, sample(at + 1, 4, 1, 12, None)).await.status(), 204);
    assert!(next(&mut socket).await["observations"].is_null());
    assert_eq!(publish(live_path, sample(at + 1, 3, 0, 12, Some(stock.clone()))).await.status(), 204);
    assert!(read().await.1["observations"].is_null());

    let empty = json!({"shops":[],"limited":false});
    assert_eq!(publish(live_path, sample(at + 1, 5, 1, 13, Some(empty.clone()))).await.status(), 204);
    assert_eq!(next(&mut socket).await["observations"]["town_shops"], empty);
    assert_eq!(publish(live_path, sample(at + 1, 6, 1, 13, Some(Value::Null))).await.status(), 204);
    let unavailable = next(&mut socket).await;
    assert!(unavailable["observations"].get("town_shops").is_none());
    assert!(unavailable.get("search_locale").is_none());
    assert_eq!(unavailable["town_shops_live"], true);

    assert_eq!(publish(live_path, sample(at + 1, 7, 1, 13, Some(stock))).await.status(), 204);
    assert_eq!(next(&mut socket).await["town_shops_live"], true);
    assert_eq!(publish("/v1/events", json!({"server":"Legion","name":"Blade","at":at+1,"events":[
        {"id":uuid::Uuid::new_v4(),"at":at+2,"kind":"game_disconnect","disconnect_session":session}
    ]})).await.status(), 204);
    assert!(next(&mut socket).await["observations"].is_null());
    app.db(|db| { db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?; Ok(()) }).await.unwrap();
    app.notify();
    assert!(next(&mut socket).await.is_null());
    assert_eq!(read().await.0, 404);
    server.abort();
}

#[tokio::test]
async fn mastery_view_streams_changed_native_choices_and_staleness() {
    let (_tmp, app, viewer) = fixture().await;
    let other_session = auth::random();
    let other_digest = auth::digest(&other_session);
    let token = format!("sroster_{}", auth::random());
    let digest = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 6;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        db.execute("INSERT INTO web_sessions VALUES(?1,2,'fixture-csrf',unixepoch()+600)", [other_digest])?;
        Ok(())
    }).await.unwrap();
    let service = router(app.clone());
    let response = service.clone().oneshot(Request::get("/api/session")
        .header("cookie", format!("sroster_session={viewer}")).body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(response.status(), 200);
    let session: Value = serde_json::from_slice(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap();
    let cache_scope = session["cache_scope"].as_str().unwrap();
    let publish = async |path: &str, value: Value| service.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}")).header("content-type", "application/json")
        .body(Body::from(value.to_string())).unwrap()).await.unwrap().status();
    let read_with = async |filter: &str, cookie: &str| {
        let response = service.clone().oneshot(Request::get(format!("/api/characters/1/activity?{filter}"))
            .header("cookie", format!("sroster_session={cookie}"))
            .header("x-sroster-cache-scope", cache_scope).body(Body::empty()).unwrap()).await.unwrap();
        let status = response.status();
        let data: Value = serde_json::from_slice(&to_bytes(response.into_body(), 65_536).await.unwrap()).unwrap();
        (status, data)
    };
    let read = async |filter: &str| read_with(filter, &viewer).await;
    let session = "a".repeat(32);
    let revision = "b".repeat(64);
    let book = json!({"id":9,"mastery":3,"series":0,"name":"Future skill","required_level":65});
    let report = |time, session: &str, catalog: Value, game_locale: Option<i64>| json!({"version":1,"at":time,"level":114,
        "server":"Legion","name":"Blade","game_account_id":17,"game_session":session,"profile":"Hunt",
        "mastery_edit_revision":revision,"bot_controls":true,"game_locale":game_locale,"activity":{"quests":[],
            "pets":[{"kind":"horse","model":6}],"town_shops":{"shops":[],"limited":false},
            "mastery":{"profile":"Hunt","disciplines":[{"id":3,"name":"Fire","level":64}],
                "skills":[{"id":99,"name":"Aura ","mastery":3,"level":18}],"catalog":catalog,
                "auto":{"gap":2,"masteries":[],"skills":["Legacy"]},"edit_revision":revision}}});
    assert_eq!(publish("/v1/report", report(at, &session, json!([book]), None)).await, 204);
    assert_eq!(read("mastery_only=true&pets_only=true").await.0, 400);
    for focus in ["", "mastery_only=true", "pets_only=true", "quests_only=true", "town_shops_only=true"] {
        let (status, data) = read_with(focus, &other_session).await;
        assert_eq!(status, 409);
        assert_eq!(data["error"], "The browser session changed. Try again.");
    }

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let router = service.clone();
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
    request.headers_mut().insert("origin", app.origin.parse().unwrap());
    request.headers_mut().insert("cookie", format!("sroster_session={viewer}").parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    let view = json!({"topic":"masteries","character":1});
    socket.send(Message::Text(json!({"type":"subscribe","views":[view]}).to_string().into())).await.unwrap();
    let next = async |socket: &mut tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>| {
        tokio::time::timeout(Duration::from_secs(3), async {
            while let Some(message) = socket.next().await {
                let Message::Text(text) = message.unwrap() else { continue; };
                let frame: Value = serde_json::from_str(text.as_str()).unwrap();
                if frame["view"] == view { return frame["data"].clone(); }
            }
            panic!("Masteries subscription closed");
        }).await.unwrap()
    };
    let first = next(&mut socket).await;
    assert_eq!(first, read("mastery_only=true").await.1);
    assert_eq!(first["search_locale"], Value::Null);
    assert!(first["observations"]["pets"].is_null());
    assert!(first["observations"]["quests"].is_null());
    assert!(first["observations"].get("town_shops").is_none());
    assert_eq!(first["observations"]["mastery"]["skills"][0]["name"], "Aura ");

    assert_eq!(publish("/v1/report", report(at + 1, &session, json!([book]), None)).await, 204);
    assert!(tokio::time::timeout(Duration::from_millis(125), next(&mut socket)).await.is_err());
    let tr = Some(crate::native_labels::TRSRO_LOCALE);
    assert_eq!(publish("/v1/report", report(at + 2, &session, json!([book]), tr)).await, 204);
    let localized = next(&mut socket).await;
    assert_eq!(localized, read("mastery_only=true").await.1);
    assert_eq!(localized["search_locale"], "tr");
    assert_eq!(localized["observations"], first["observations"]);
    assert!(read("pets_only=true").await.1.get("search_locale").is_none());

    assert_eq!(publish("/v1/report", report(at + 3, &session, json!([]), tr)).await, 204);
    let changed = next(&mut socket).await;
    assert_eq!(changed, read("mastery_only=true").await.1);
    assert_eq!(changed["observations"]["mastery"]["catalog"], json!([]));
    assert_eq!(changed["observations"]["mastery"]["edit_revision"], revision);

    app.db(|db| {
        db.execute("UPDATE sroster_installation SET revoked_at=CURRENT_TIMESTAMP WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    assert_eq!(next(&mut socket).await["fresh"], false);
    app.db(|db| {
        db.execute("UPDATE sroster_installation SET revoked_at=NULL WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    assert_eq!(next(&mut socket).await["fresh"], true);

    assert_eq!(publish("/v1/events", json!({"server":"Legion","name":"Blade","at":at+3,"events":[
        {"id":uuid::Uuid::new_v4(),"at":at+4,"kind":"game_disconnect","disconnect_session":session}
    ]})).await, 204);
    let disconnected = next(&mut socket).await;
    assert_eq!(disconnected["fresh"], false);
    assert_eq!(disconnected["observations"], changed["observations"]);
    let mut recovered = report(at + 5, &"c".repeat(32), Value::Null, tr);
    recovered.as_object_mut().unwrap().remove("activity");
    assert_eq!(publish("/v1/report", recovered).await, 204);
    assert!(next(&mut socket).await["observations"].is_null());

    app.db(|db| { db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?; Ok(()) }).await.unwrap();
    app.notify();
    assert!(next(&mut socket).await.is_null());
    assert_eq!(read("mastery_only=true").await.0, 404);
    server.abort();
}

#[tokio::test]
async fn pet_view_streams_private_summons_and_distinguishes_empty_from_unavailable() {
    let (_tmp, app, viewer) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 3;
    let session = "a".repeat(32);
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let service = router(app.clone());
    let send = async |path: &str, body: Value| service.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(body.to_string())).unwrap()).await.unwrap().status();
    let read = async |path: &str| {
        let response = service.clone().oneshot(Request::get(path)
            .header("cookie", format!("sroster_session={viewer}")).body(Body::empty()).unwrap()).await.unwrap();
        let status = response.status();
        let data: Value = serde_json::from_slice(&to_bytes(response.into_body(), 32_768).await.unwrap()).unwrap();
        (status, data)
    };
    let report = |at, session: &str, account| json!({"server":"Legion","name":"Blade","version":1,"level":114,
        "at":at,"game_account_id":account,"game_session":session,"activity":{
            "quests":[{"id":5,"name":"Native quest","npcs":[]}],
            "pets":[{"kind":"horse","model":6,"code":"COS_TEST_HORSE","name":"Native horse","mounted":false}]
        }});
    let mut full = report(at, &session, 17);
    full["pet_model_names"] = json!([{ "model":6,"code":"COS_TEST_HORSE","name":"Yağız at" },
        { "model":6,"code":"COS_OTHER_HORSE","name":"Other horse" }]);
    assert_eq!(send("/v1/report", full).await, 204);
    let regular = "/api/characters/1/activity";
    let pets = "/api/characters/1/activity?pets_only=true";
    let fallback = read(pets).await.1;
    assert!(fallback["observations"]["quests"].is_null());
    assert_eq!(fallback["observations"]["pets"][0]["kind"], "horse");
    assert_eq!(fallback["observations"]["pets"][0]["name"], "Native horse");
    assert_eq!(fallback["observations"]["pets"][0]["model_name"], "Yağız at");
    assert_eq!(fallback["pet_presence"], json!({
        "attack":false,"transport":true,"pickup":false,"fellow":false,"unknown":false
    }));

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let router = service.clone();
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
    request.headers_mut().insert("origin", app.origin.parse().unwrap());
    request.headers_mut().insert("cookie", format!("sroster_session={viewer}").parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    socket.send(Message::Text(r#"{"type":"subscribe","views":[{"topic":"pets","character":1}]}"#.into())).await.unwrap();
    let mut frame = async || {
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                if let Message::Text(text) = socket.next().await.unwrap().unwrap() {
                    let event: Value = serde_json::from_str(text.as_str()).unwrap();
                    if event["type"] == "view" && event["view"]["topic"] == "pets" {
                        return event["data"].clone();
                    }
                }
            }
        }).await.unwrap()
    };
    assert_eq!(frame().await, fallback);

    let path = "/v1/telemetry/live";
    let frame_data = |sequence, rows: Value| json!({"server":"Legion","name":"Blade","at":at,
        "game_session":session,"sequence":sequence,"teleport":0,"observed_at":at+1,"pets":{"rows":rows}});
    assert_eq!(send(path, frame_data(1, json!([{"kind":"horse","hp":101,"hp_max":100}]))).await, 400);
    let rows = json!([{"kind":"horse","model":6,"code":"COS_TEST_HORSE","hp":0,"hp_max":100,"mounted":true}]);
    let mut live = frame_data(2, rows.clone());
    live["pet_model_names"] = json!([{ "model":6,"code":"COS_TEST_HORSE","name":"Yağız at" }]);
    assert_eq!(send(path, live).await, 204);
    let current = frame().await;
    assert_eq!(current["pets_live"], true);
    assert_eq!(current["at"], at + 1);
    assert_eq!(current["observations"]["pets"][0]["hp"], 0);
    assert_eq!(current["observations"]["pets"][0]["mounted"], true);
    assert_eq!(current["observations"]["pets"][0]["model_name"], "Yağız at");
    assert!(current["observations"]["pets"][0]["name"].is_null());
    assert_eq!(current, read(pets).await.1);
    let other_activity = read(regular).await.1;
    assert_eq!(other_activity["observations"]["quests"][0]["name"], "Native quest");
    assert_eq!(other_activity["observations"]["pets"], current["observations"]["pets"]);
    assert_eq!(other_activity["pet_presence"], current["pet_presence"]);
    assert!(!read("/api/telemetry").await.1.to_string().contains("pets"));

    assert_eq!(send(path, frame_data(1, json!([]))).await, 204);
    assert_eq!(read(pets).await.1, current);
    let mut duplicate = frame_data(3, rows);
    duplicate["pet_model_names"] = json!([{ "model":6,"code":"COS_TEST_HORSE","name":"Yağız at" },
        { "model":6,"code":"COS_TEST_HORSE","name":"Conflicting label" }]);
    assert_eq!(send(path, duplicate).await, 204);
    let conflicting = frame().await;
    assert!(conflicting["observations"]["pets"][0].get("model_name").is_none());
    assert_eq!(conflicting["observations"]["pets"][0]["hp"], 0);
    let mixed = json!([{"kind":"pick","model":7493},{"kind":"unknown"}]);
    assert_eq!(send(path, frame_data(4, mixed)).await, 204);
    let partial = frame().await;
    assert_eq!(partial["pet_presence"], json!({
        "attack":null,"transport":null,"pickup":true,"fellow":null,"unknown":true
    }));
    assert_eq!(partial, read(pets).await.1);
    assert_eq!(send(path, frame_data(5, Value::Null)).await, 204);
    let unavailable = frame().await;
    assert!(unavailable["observations"]["pets"].is_null());
    assert_eq!(unavailable["pet_presence"], json!({
        "attack":null,"transport":null,"pickup":null,"fellow":null,"unknown":null
    }));
    assert_eq!(send(path, frame_data(6, json!([]))).await, 204);
    let empty = frame().await;
    assert_eq!(empty["observations"]["pets"], json!([]));
    assert_eq!(empty["pet_presence"], json!({
        "attack":false,"transport":false,"pickup":false,"fellow":false,"unknown":false
    }));

    let mut older_publisher = frame_data(7, Value::Null);
    older_publisher.as_object_mut().unwrap().remove("pets");
    older_publisher["values"] = json!({"hp":100});
    assert_eq!(send(path, older_publisher).await, 204);
    assert_eq!(frame().await, fallback);
    assert_eq!(send(path, frame_data(8, json!([]))).await, 204);
    assert_eq!(frame().await["observations"]["pets"], json!([]));

    assert_eq!(send("/v1/events", json!({"server":"Legion","name":"Blade","at":at,"events":[
        {"id":uuid::Uuid::new_v4(),"kind":"game_disconnect","at":at+1,"disconnect_session":session}
    ]})).await, 204);
    let mut saved_pets = fallback.clone();
    saved_pets["fresh"] = json!(false);
    assert_eq!(frame().await, saved_pets);
    assert_eq!(read(pets).await.1, saved_pets);
    for route in [regular, "/api/characters/1/activity?quests_only=true"] {
        let (status, activity) = read(route).await;
        assert_eq!(status, 200);
        assert_eq!(activity["fresh"], false);
        assert_eq!(activity["at"], at);
        assert_eq!(activity["observations"]["quests"][0]["name"], "Native quest");
    }

    assert_eq!(send("/v1/report", report(at + 2, &"b".repeat(32), 18)).await, 204);
    let rejoined = frame().await;
    assert!(rejoined.get("pets_live").is_none());
    assert_eq!(rejoined["at"], at + 2);
    assert_eq!(rejoined["fresh"], true);
    assert_eq!(rejoined["observations"]["pets"][0]["kind"], "horse");
    assert_eq!(rejoined["pet_presence"], fallback["pet_presence"]);
    assert!(rejoined["observations"]["pets"][0].get("model_name").is_none());
    assert_eq!(send(path, frame_data(9, json!([]))).await, 409);
    app.db(|db| { db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?; Ok(()) }).await.unwrap();
    app.notify();
    assert!(frame().await.is_null());
    assert_eq!(read(pets).await.0, 404);
    server.abort();
}

#[tokio::test]
async fn active_quests_stream_current_membership_and_clear_revoked_views() {
    let (_tmp, app, viewer) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 3;
    let session = "a".repeat(32);
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, body: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(body.to_string())).unwrap()).await.unwrap();
    let path = "/api/characters/1/activity?quests_only=true";
    let read = async || api.clone().oneshot(Request::get(path).header("cookie", format!("sroster_session={viewer}"))
        .body(Body::empty()).unwrap()).await.unwrap();
    let regular = json!({"id":5,"name":"Regular quest","code":"Q_REGULAR",
        "npcs":[{"model":104,"name":"Distant quest NPC"}]});
    let report = |at, session: &str, locale| json!({"server":"Legion","name":"Blade","at":at,"version":1,"level":114,
        "game_session":session,"game_account_id":17,"game_locale":locale,
        "activity":{"quests":[regular],"pets":[{"kind":"horse"}]}});
    let accepted = send("/v1/report", report(at, &session, 56)).await;
    assert_eq!(accepted.status(), 204);
    assert_eq!(accepted.headers()["x-sroster-live-quests"].to_str().unwrap(), "1");
    assert_eq!(accepted.headers()["x-sroster-quest-objectives"].to_str().unwrap(), "1");

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
    request.headers_mut().insert("origin", app.origin.parse().unwrap());
    request.headers_mut().insert("cookie", format!("sroster_session={viewer}").parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    socket.send(Message::Text(r#"{"type":"subscribe","views":[{"topic":"active_quests","character":1}]}"#.into())).await.unwrap();
    let mut view = async || {
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                if let Message::Text(text) = socket.next().await.unwrap().unwrap() {
                    let event: Value = serde_json::from_str(text.as_str()).unwrap();
                    if event["type"] == "view" && event["view"]["topic"] == "active_quests" {
                        return event["data"].clone();
                    }
                }
            }
        }).await.unwrap()
    };
    let fallback = view().await;
    assert_eq!(fallback["search_locale"], "tr");
    assert_eq!(fallback["observations"]["quests"][0]["id"], 5);
    assert_eq!(fallback["observations"]["quests"][0]["npcs"], regular["npcs"]);
    assert!(fallback["observations"]["quests"][0].get("objectives").is_none());
    assert!(fallback["observations"]["pets"].is_null());
    let fast = "/v1/telemetry/live";
    let frame = |sequence, rows: Value| json!({"server":"Legion","name":"Blade","at":at,
        "game_session":session,"sequence":sequence,"teleport":0,"observed_at":at+1,"quests":{"rows":rows}});
    let quest = json!({"id":17,"name":"Işık Seferi","code":"Q_LIVE",
        "npcs":[{"model":253,"name":"İzci"},{"model":254,"name":null}],
        "objectives_completed":true,"completed":false});
    assert_eq!(send(fast, frame(1, json!([quest, quest]))).await.status(), 400);
    assert_eq!(send(fast, frame(2, json!([quest]))).await.status(), 204);
    let live = view().await;
    assert_eq!(live["at"], at + 1);
    assert_eq!(live["search_locale"], "tr");
    assert_eq!(live["quests_live"], true);
    assert_eq!(live["observations"]["quests"], json!([quest]));
    let response: Value = serde_json::from_slice(&to_bytes(read().await.into_body(), 32768).await.unwrap()).unwrap();
    assert_eq!(response, live);
    let mut renamed = quest.clone();
    renamed["npcs"][0]["name"] = json!("Current nearby target");
    assert_eq!(send(fast, frame(3, json!([renamed]))).await.status(), 204);
    let changed = view().await;
    assert_eq!(changed["observations"]["quests"], json!([renamed]));
    let response: Value = serde_json::from_slice(&to_bytes(read().await.into_body(), 32768).await.unwrap()).unwrap();
    assert_eq!(response["observations"], changed["observations"]);
    assert_eq!(response["quests_live"], true);
    let objective = json!({"id":0,"code":"Q_STEP_1","notice":"Collect a quest item",
        "progress":0,"completed":false});
    let mut with_objectives = renamed.clone();
    with_objectives["objectives"] = json!([objective, objective]);
    assert_eq!(send(fast, frame(4, json!([with_objectives]))).await.status(), 400);
    with_objectives["objectives"] = json!([objective, {"id":9,"code":null,"notice":null,
        "progress":null,"completed":null}]);
    assert_eq!(send(fast, frame(4, json!([with_objectives]))).await.status(), 204);
    assert_eq!(view().await["observations"]["quests"], json!([with_objectives]));
    with_objectives["objectives"][0]["progress"] = json!(3);
    with_objectives["objectives"][0]["completed"] = json!(true);
    assert_eq!(send(fast, frame(5, json!([with_objectives]))).await.status(), 204);
    let progressed = view().await;
    assert_eq!(progressed["observations"]["quests"], json!([with_objectives]));
    let response: Value = serde_json::from_slice(&to_bytes(read().await.into_body(), 32768).await.unwrap()).unwrap();
    assert_eq!(response, progressed);
    with_objectives["objectives"] = json!([]);
    assert_eq!(send(fast, frame(6, json!([with_objectives]))).await.status(), 204);
    assert_eq!(view().await["observations"]["quests"], json!([with_objectives]));

    assert_eq!(send(fast, frame(1, json!([]))).await.status(), 204);
    assert_eq!(send(fast, frame(7, Value::Null)).await.status(), 204);
    let unavailable = view().await;
    assert!(unavailable["observations"]["quests"].is_null());
    assert!(unavailable.get("search_locale").is_none());
    assert_eq!(send(fast, frame(8, json!([]))).await.status(), 204);
    let empty = view().await;
    assert_eq!(empty["observations"]["quests"], json!([]));
    assert_eq!(empty["search_locale"], "tr");

    assert_eq!(send("/v1/report", report(at + 1, &"b".repeat(32), 22)).await.status(), 204);
    let rejoined = view().await;
    assert!(rejoined.get("quests_live").is_none());
    assert_eq!(rejoined["search_locale"], Value::Null);
    assert_eq!(rejoined["observations"]["quests"][0]["id"], 5);
    assert!(rejoined["observations"]["quests"][0].get("objectives").is_none());
    assert_eq!(send(fast, frame(9, json!([]))).await.status(), 409);
    app.db(|db| { db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?; Ok(()) }).await.unwrap();
    app.notify();
    assert!(view().await.is_null());
    assert_eq!(read().await.status(), 404);
    server.abort();
}
