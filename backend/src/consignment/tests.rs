use crate::{auth, router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::Request};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{Message, client::IntoClientRequest}};
use tower::ServiceExt;

async fn private_view(socket: &mut WebSocketStream<MaybeTlsStream<TcpStream>>, expected: Value) -> Value {
    tokio::time::timeout(Duration::from_secs(3), async {
        while let Some(message) = socket.next().await {
            if let Message::Text(text) = message.unwrap() {
                let wire: Value = serde_json::from_str(text.as_str()).unwrap();
                if wire["type"] == "view" {
                    assert_eq!(wire["view"], expected);
                    return wire["data"].clone();
                }
            }
        }
        panic!("Private view subscription closed");
    }).await.unwrap()
}

async fn listing_frame(socket: &mut WebSocketStream<MaybeTlsStream<TcpStream>>) -> Value {
    private_view(socket, json!({"topic":"consignment","character":1})).await
}

#[tokio::test]
async fn native_updates_reach_open_view_and_cannot_restore_a_withdrawn_list() {
    let (_tmp, app, friend) = fixture().await;
    let bearer = format!("sroster_{}", auth::random());
    let digest = auth::digest(&bearer);
    let at = chrono::Utc::now().timestamp() - 10;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let post = async |path: &str, payload: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {bearer}"))
        .header("content-type", "application/json")
        .body(Body::from(payload.to_string())).unwrap()).await.unwrap().status();
    let old = "a".repeat(32);
    let new = "b".repeat(32);
    let for_report = |offset: i64, session: &str, revision, enabled: bool, observation: Value| json!({
        "version":1,"name":"Blade","server":"Legion","level":114,"at":at+offset,
        "game_account_id":17,"game_session":session,"consignment_observation":enabled,
        "consignment_revision":revision,"consignment":observation
    });
    let for_live = |offset: i64, session: &str, revision, observation: Value| json!({
        "name":"Blade","server":"Legion","at":at+offset,"game_session":session,
        "revision":revision,"observation":observation
    });
    let list = json!({"game_session":old,"observed_at":at+1,"items":[{
        "id":2,"model":731,"name":"Native listing","state":1,"quantity":1,"price":"18446744073709551615"}]});
    let live_path = "/v1/telemetry/consignment";
    assert_eq!(post("/v1/report", for_report(0, &old, 0, true, Value::Null)).await, 204);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut req = format!("ws://{address}/api/live").into_client_request().unwrap();
    req.headers_mut().insert("origin", app.origin.parse().unwrap());
    req.headers_mut().insert("cookie", format!("sroster_session={friend}").parse().unwrap());
    let (mut socket, _) = connect_async(req).await.unwrap();
    socket.send(Message::Text(json!({"type":"subscribe","views":[
        {"topic":"consignment","character":1}]}).to_string().into())).await.unwrap();
    let waiting = listing_frame(&mut socket).await;
    assert_eq!(waiting["status"], "waiting");

    assert_eq!(post(live_path, for_live(0, &new, 2, Value::Null)).await, 409);
    let mut detailed = for_live(0, &old, 2, list.clone());
    detailed["details"] = json!([
        {"id":2,"model":731,"code":"ITEM_NATIVE_GEAR","tid1":1,"tid2":6,"plus":7,
            "facts":{"degree":12},"roll_source":{"family":6,"variance":31,"blue_options":0}},
        {"id":3,"model":731,"code":"UNLISTED","tid1":1,"tid2":6,"plus":12}
    ]);
    assert_eq!(post(live_path, detailed).await, 204);
    let sold = listing_frame(&mut socket).await;
    assert_eq!(sold["items"][0]["state"], "sold");
    assert_eq!(sold["items"][0]["price"], "18446744073709551615");
    assert_eq!(sold["observed_at"], at+1);
    assert!(sold.get("game_session").is_none());
    assert_eq!(sold["items"][0]["details"]["plus"], 7);
    assert_eq!(sold["items"][0]["details"]["facts"]["degree"], 12);
    assert_eq!(sold["items"][0]["details"]["blue_options"], 0);
    assert!(sold["items"][0]["details"].get("roll_source").is_none());
    let card = async |listing| {
        let response = api.clone().oneshot(Request::get(format!("/api/characters/1/cards/consignment/{listing}"))
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 8192).await.unwrap();
        (status, serde_json::from_slice::<Value>(&bytes).unwrap())
    };
    let (status, saved_card) = card(2).await;
    assert_eq!(status, 200);
    assert_eq!(saved_card["item"]["plus"], 7);
    assert_eq!(saved_card["item"]["total_gold"], "18446744073709551615");
    assert_eq!(saved_card["can_share"], false);
    assert!(saved_card.get("game_session").is_none());
    assert_eq!(card(3).await.0, 404);

    let read = async || {
        let response = api.clone().oneshot(Request::get("/api/characters/1/consignment")
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap()
    };
    assert_eq!(sold, read().await);
    assert_eq!(post("/v1/report", for_report(1, &old, 0, true, Value::Null)).await, 204);
    assert_eq!(sold, read().await); // Full report started before the fast own-list read.
    assert_eq!(post(live_path, for_live(0, &old, 3, Value::Null)).await, 409);
    assert_eq!(post(live_path, for_live(1, &old, 3, Value::Null)).await, 204);
    assert_eq!(listing_frame(&mut socket).await, waiting);
    assert_eq!(card(2).await.0, 404);
    assert_eq!(post(live_path, for_live(1, &old, 2, list.clone())).await, 204);
    assert_eq!(post(live_path, for_live(1, &old, 3, list.clone())).await, 204);
    assert_eq!(post("/v1/report", for_report(2, &old, 2, true, list)).await, 204);
    assert_eq!(read().await, waiting);

    let empty = json!({"game_session":new,"observed_at":at+3,"items":[]});
    assert_eq!(post("/v1/report", for_report(3, &new, 1, true, Value::Null)).await, 204);
    assert_eq!(post(live_path, for_live(3, &old, 5, Value::Null)).await, 409);
    assert_eq!(post(live_path, for_live(3, &new, 2, empty)).await, 204);
    assert_eq!(listing_frame(&mut socket).await,
        json!({"status":"ready","observed_at":at+3,"fresh":true,"items":[],"cards":true}));
    assert_eq!(post("/v1/report", for_report(4, &new, 0, false, Value::Null)).await, 204);
    assert_eq!(listing_frame(&mut socket).await["status"], "unavailable");
    assert_eq!(post(live_path, for_live(4, &new, 3, Value::Null)).await, 409);

    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    assert!(listing_frame(&mut socket).await.is_null());
    server.abort();
}

#[tokio::test]
async fn consignment_binds_empty_and_populated_snapshots_to_the_current_game_session() {
    let (_tmp, app, friend) = fixture().await;
    let bearer = format!("sroster_{}", auth::random());
    let digest = auth::digest(&bearer);
    let at = chrono::Utc::now().timestamp() - 20;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let post = async |offset, account, session: &str, enabled, frame: Value| {
        let response = api.clone().oneshot(Request::post("/v1/report")
            .header("authorization", format!("Bearer {bearer}"))
            .header("content-type", "application/json")
            .body(Body::from(json!({"version":1,"server":"Legion","name":"Blade","level":114,
                "at":at+offset,"game_account_id":account,"game_session":session,
                "consignment_observation":enabled,"consignment":frame}).to_string()))
            .unwrap()).await.unwrap();
        assert_eq!(response.status(), 204);
    };
    let get = async |path: &str, viewer: &str| {
        let response = api.clone().oneshot(Request::get(path).header("cookie", format!("sroster_session={viewer}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 60_000).await.unwrap();
        (status, serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null))
    };
    let endpoint = "/api/characters/1/consignment";
    let read = async || {
        let (status, body) = get(endpoint, &friend).await;
        assert_eq!(status, 200);
        body
    };
    let first = "a".repeat(32);
    let second = "b".repeat(32);
    let frame = |session: &str, items| json!({"game_session":session,"observed_at":at,"items":items});
    let row = |id, state, price| json!({"id":id,"state":state,"price":price,"model":731,
        "name":"Native item","quantity":3,"expires_at":null});
    assert_eq!(read().await["status"], "unavailable");
    post(0, 17, &first, true, Value::Null).await;
    assert_eq!(read().await["status"], "waiting");
    post(1, 17, &first, true, frame(&first, json!([]))).await;
    assert_eq!(read().await, json!({"status":"ready","observed_at":at,"fresh":true,"items":[],"cards":true}));
    let items = json!([
        row(90, 3, Value::Null),
        row(80, 1, json!("18446744073709551615")),
        row(70, 2, json!("0")),
    ]);
    post(2, 17, &first, true, frame(&first, items.clone())).await;
    let populated = read().await;
    assert_eq!(populated["items"][0]["state"], "expired");
    assert_eq!(populated["items"][0]["price"], "0");
    assert_eq!(populated["items"][1]["state"], "sold");
    assert_eq!(populated["items"][1]["price"], "18446744073709551615");
    assert_eq!(populated["items"][2]["state"], "unknown");
    assert_eq!(populated["items"][2]["native_state"], 3);
    assert_eq!(populated["items"][2]["price"], Value::Null);
    assert!(populated.get("game_session").is_none());
    assert!(get("/api/characters/1", &friend).await.1["character"].get("consignment").is_none());
    assert_eq!(get(endpoint, "").await.0, 401);
    assert_eq!(get("/api/public/market", "").await.1["listings"], json!([]));
    app.db(|db| {
        db.execute("UPDATE sroster_character SET received_at=datetime('now','-91 seconds') WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read().await["fresh"], false);
    assert_eq!(read().await["items"], populated["items"]);

    post(3, 17, &second, true, frame(&first, items.clone())).await;
    assert_eq!(read().await["status"], "waiting");
    post(4, 17, &second, true, frame(&second, json!([row(1,0,json!("01"))]))).await;
    assert_eq!(read().await["status"], "waiting");
    post(5, 17, &second, true, frame(&second, items.clone())).await;
    let last = read().await;
    assert_eq!(last["items"].as_array().unwrap().len(), 3);
    let native = async |path: &str, body: Value| {
        api.clone().oneshot(Request::post(path).header("authorization", format!("Bearer {bearer}"))
            .header("content-type", "application/json").body(Body::from(body.to_string())).unwrap())
            .await.unwrap().status()
    };
    assert_eq!(native("/v1/events", json!({"server":"Legion","name":"Blade","at":at+5,"events":[
        {"id":uuid::Uuid::new_v4(),"kind":"game_disconnect","at":at+6,"disconnect_session":second}
    ]})).await, 204);
    assert_eq!(read().await["fresh"], false);
    assert_eq!(native("/v1/telemetry/consignment", json!({"server":"Legion","name":"Blade","at":at+5,
        "game_session":second,"revision":1,"observation":frame(&second, json!([]))})).await, 409);
    post(6, 17, &second, true, frame(&second, json!([]))).await;
    let stale = read().await;
    assert_eq!(stale["fresh"], false);
    assert_eq!(stale["items"], last["items"]);
    post(7, 18, &"c".repeat(32), false, Value::Null).await;
    assert_eq!(read().await["status"], "unavailable");
    post(8, 18, &"c".repeat(32), true, frame(&"c".repeat(32), items)).await;
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(get(endpoint, &friend).await.0, 404);
}

#[tokio::test]
async fn consignment_sales_follow_confirmed_transitions_and_current_recipient_scope() {
    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let owner_digest = auth::digest(&owner);
    let bearer = format!("sroster_{}", auth::random());
    let digest = auth::digest(&bearer);
    let at = chrono::Utc::now().timestamp() - 20;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [owner_digest])?;
        db.execute_batch(r#"INSERT INTO discord_alert_settings(player,revision,enabled,webhook)
            VALUES(2,1,1,X'01');
            INSERT INTO push_devices(id,player,endpoint_digest,browser_digest,session,subscription,vapid_public,name,created)
                VALUES('consignment',2,'endpoint','browser','fixture',X'02','vapid','Fixture',unixepoch());
            INSERT INTO telegram_alert_settings(player,revision,bot_id,destination_key,destination,kinds)
                VALUES(2,1,10,X'03',X'04','["consignment_sale"]');"#)?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let get = async |path: &str, viewer: &str| {
        let response = api.clone().oneshot(Request::get(path)
            .header("cookie", format!("sroster_session={viewer}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 24_000).await.unwrap()).unwrap()
    };
    for (session, shared) in [(&owner, false), (&friend, true)] {
        let settings = get("/api/alerts/settings", session).await;
        assert!(settings["available"].as_array().unwrap().contains(&json!("consignment_sale")));
        assert!(!settings["settings"]["kinds"].as_array().unwrap().contains(&json!("consignment_sale")));
        let response = api.clone().oneshot(Request::put("/api/alerts/settings")
            .header("cookie", format!("sroster_session={session}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(json!({"revision":0,"in_app":true,"shared":shared,
                "kinds":["consignment_sale"]}).to_string())).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
    }

    let post = async |path: &str, payload: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {bearer}"))
        .header("content-type", "application/json")
        .body(Body::from(payload.to_string())).unwrap()).await.unwrap().status();
    let session = "a".repeat(32);
    let relog = "b".repeat(32);
    let native_list = |seen: i64, login: &str, items: Value| json!({
        "game_session":login,"observed_at":at+seen,"items":items,
    });
    let report = async |offset: i64, login: &str, account, revision, observation: Value| {
        post("/v1/report", json!({"version":1,"name":"Blade","server":"Legion","level":114,
            "at":at+offset,"game_account_id":account,"game_session":login,"consignment_observation":true,
            "consignment_revision":revision,"consignment":observation})).await
    };
    let advance = async |anchor: i64, login: &str, revision, observation: Value| {
        post("/v1/telemetry/consignment", json!({"name":"Blade","server":"Legion","at":at+anchor,
            "game_session":login,"revision":revision,"observation":observation})).await
    };
    let listing = |id, model, state, name: Value, quantity: Value, price: Value, expiry| json!({
        "id":id,"model":model,"state":state,"name":name,"quantity":quantity,"price":price,"expires_at":expiry,
    });
    let expiry = at + 1800;
    let listed = listing(1, 731, 0, json!("İşaretli eşya"), json!(3), json!("18446744073709551615"), expiry);
    let already_sold = listing(2, 732, 1, json!("Earlier sale"), json!(1), json!("10"), expiry);
    let expiring = listing(3, 733, 0, json!("Expiring"), json!(1), json!("10"), expiry);
    let baseline = native_list(0, &session, json!([listed,already_sold,expiring]));
    assert_eq!(report(0, &session, 17, 1, baseline.clone()).await, 204);
    let history = "/api/history?range=all&kind=consignment_sale";
    assert_eq!(get("/api/alerts", &owner).await["alerts"], json!([]));
    assert_eq!(get(history, &friend).await["events"], json!([]));
    assert_eq!(post("/v1/events", json!({"server":"Legion","name":"Blade","at":at,
        "events":[{"id":uuid::Uuid::new_v4(),"at":at,"kind":"consignment_sale","amount":731}]})).await, 400);

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
    request.headers_mut().insert("origin", app.origin.parse().unwrap());
    request.headers_mut().insert("cookie", format!("sroster_session={friend}").parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    let inbox_view = json!({"topic":"alert_inbox"});
    socket.send(Message::Text(json!({"type":"subscribe","views":[inbox_view]}).to_string().into())).await.unwrap();
    assert_eq!(private_view(&mut socket, inbox_view.clone()).await["alerts"], json!([]));

    let mut changes = app.view_changes.subscribe();
    let sold = listing(1, 731, 1, Value::Null, json!(0), Value::Null, expiry);
    let expired = listing(3, 733, 2, json!("Expiring"), json!(1), json!("10"), expiry);
    let update = native_list(1, &session, json!([sold,already_sold,expired]));
    assert_eq!(advance(0, &session, 2, update.clone()).await, 204);
    assert!(matches!(changes.try_recv(), Ok(crate::live::Change::Consignment(1))));
    assert!(matches!(changes.try_recv(), Ok(crate::live::Change::HistoryEvents(1))));
    assert!(matches!(changes.try_recv(), Ok(crate::live::Change::AlertInbox(None))));
    let expected = json!({"name":"İşaretli eşya","model":731,"quantity":3,"listed_price":"18446744073709551615"});
    assert_eq!(private_view(&mut socket, inbox_view.clone()).await, get("/api/alerts", &friend).await);
    for viewer in [&owner, &friend] {
        let inbox = get("/api/alerts", viewer).await;
        assert_eq!(inbox["alerts"].as_array().unwrap().len(), 1);
        assert_eq!(inbox["alerts"][0]["consignment_sale"], expected);
        assert_eq!(inbox["alerts"][0]["at"], at+1);
        let journal = get(history, viewer).await;
        assert_eq!(journal["events"][0]["consignment_sale"], expected);
    }
    assert_eq!(advance(0, &session, 2, update.clone()).await, 204);
    assert_eq!(advance(0, &session, 3, native_list(2, &session, json!([listed]))).await, 204);
    assert_eq!(advance(0, &session, 4, native_list(3, &session, json!([sold]))).await, 204);
    assert_eq!(report(5, &session, 17, 3, baseline).await, 204);
    assert_eq!(get("/api/alerts", &friend).await["unread"], 1);

    app.db(|db| {
        for table in ["discord_alert_deliveries","push_alert_deliveries","telegram_alert_deliveries"] {
            let count = db.query_row(&format!("SELECT count(*) FROM {table} WHERE kind='consignment_sale' AND state='queued'"),
                [], |row| row.get::<_, i64>(0))?;
            assert_eq!(count, 1, "{table}");
        }
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    assert_eq!(get("/api/alerts", &friend).await["unread"], 0);
    assert_eq!(private_view(&mut socket, inbox_view).await, get("/api/alerts", &friend).await);
    assert_eq!(get(history, &friend).await["events"], json!([]));

    let new_listing = listing(4, 734, 0, Value::Null, Value::Null, json!("0"), expiry);
    let new_sale = listing(4, 734, 1, Value::Null, Value::Null, json!("0"), expiry);
    assert_eq!(report(6, &session, 17, 5, native_list(6, &session, json!([new_listing]))).await, 204);
    assert_eq!(report(7, &session, 17, 6, native_list(7, &session, json!([new_sale]))).await, 204);
    let journal = get(history, &owner).await;
    assert_eq!(journal["events"].as_array().unwrap().len(), 2);
    assert_eq!(journal["events"][0]["consignment_sale"],
        json!({"name":null,"model":734,"quantity":null,"listed_price":"0"}));
    assert_eq!(report(8, &relog, 17, 1, native_list(8, &relog, json!([new_sale]))).await, 204);
    assert_eq!(get("/api/alerts", &owner).await["unread"], 2);
    let other_account = "c".repeat(32);
    assert_eq!(report(9, &other_account, 18, 2, native_list(9, &other_account, json!([new_sale]))).await, 204);
    assert_eq!(get("/api/alerts", &owner).await["alerts"], json!([]));
    assert_eq!(get(history, &owner).await["events"], json!([]));
    server.abort();
}
