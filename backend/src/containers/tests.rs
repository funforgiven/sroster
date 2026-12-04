use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::{auth, router, tests::fixture};

#[tokio::test]
async fn inventory_renewals_require_the_complete_fresh_frame_and_leave_item_rows_untouched() {
    let (_tmp, app, _) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let anchor = chrono::Utc::now().timestamp() - 15;
    let session = "a".repeat(32);
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [anchor-1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let post = async |path: &str, data: Value| {
        api.clone().oneshot(Request::post(path).header(header::AUTHORIZATION,format!("Bearer {credential}"))
            .header(header::CONTENT_TYPE,"application/json").body(Body::from(data.to_string())).unwrap()).await.unwrap()
    };
    let report = |at| json!({"server":"Legion","name":"Blade","version":1,"level":114,
        "at":at,"game_account_id":17,"game_session":session});
    let ack = post("/v1/report", report(anchor)).await;
    assert_eq!(ack.status(), 204);
    assert_eq!(ack.headers()["x-sroster-inventory-renewal"], "1");
    let send = async |data: Value| post("/v1/telemetry/inventory",data).await.status();
    let full = |seq, name| json!({"server":"Legion","name":"Blade","at":anchor,"game_session":session,
        "sequence":seq,"observed_at":anchor+seq,"carried":{"size":16,"items":[{"slot":13,"name":name,"quantity":1}]},
        "equipment":{"size":13,"items":[]},"containers":{"pickup_pet":null,"job_pouch":null,"avatar":null},
        "job_goods":{"pouch_units":null}});
    let renew = |seq,previous| json!({"server":"Legion","name":"Blade","at":anchor,"game_session":session,
        "sequence":seq,"renew_sequence":previous,"observed_at":anchor+seq});
    let stored = async || app.db(|db| {
        Ok(db.prepare("SELECT kind,at,changed_at,observed_at,sequence,contents,job_units FROM live_inventory_frames
            WHERE character=1 ORDER BY kind")?.query_map([],|r| Ok((
                r.get::<_,String>(0)?,r.get::<_,i64>(1)?,r.get::<_,i64>(2)?,r.get::<_,i64>(3)?,
                r.get::<_,i64>(4)?,r.get::<_,Option<String>>(5)?,r.get::<_,Option<String>>(6)?,
            )))?.collect::<rusqlite::Result<Vec<_>>>()?)
    }).await.unwrap();
    assert_eq!(send(renew(2,1)).await, 409);
    assert_eq!(send(full(1,"Potion")).await, 204);
    let rows = stored().await;
    assert_eq!(rows.len(), 5);
    let mut mixed = renew(2,1);
    mixed["containers"] = json!({"transport":null});
    assert_eq!(send(mixed).await, 400);
    let mut wrong_session = renew(2,1);
    wrong_session["game_session"] = json!("b".repeat(32));
    assert_eq!(send(wrong_session).await, 409);
    let mut changes = app.view_changes.subscribe();
    assert_eq!(send(renew(2,1)).await, 204);
    assert_eq!(send(renew(2,1)).await, 204);
    assert_eq!(send(renew(4,1)).await, 409);
    assert_eq!(send(renew(5,4)).await, 409);
    assert_eq!(send(renew(3,2)).await, 204);
    let lease_time = app.db(|db| {
        db.execute("UPDATE live_inventory_leases SET renewed_at=unixepoch()-1 WHERE character=1", [])?;
        Ok(db.query_row("SELECT renewed_at FROM live_inventory_leases WHERE character=1", [], |r| r.get::<_,i64>(0))?)
    }).await.unwrap();
    assert_eq!(send(full(2,"Stale replay")).await, 204);
    assert_eq!(send(full(3,"Conflicting replay")).await, 204);
    assert_eq!(send(renew(3,2)).await, 204);
    assert_eq!(stored().await, rows);
    assert!(matches!(changes.try_recv(), Err(tokio::sync::broadcast::error::TryRecvError::Empty)));
    app.db(move |db| {
        let observed = anchor+3;
        assert_eq!(db.query_row("SELECT renewed_at FROM live_inventory_leases WHERE character=1", [],
            |r| r.get::<_,i64>(0))?, lease_time);
        assert_eq!(db.query_row("SELECT count(*) FROM current_live_inventory WHERE character=1 AND observed_at=?1",
            [observed], |r| r.get::<_,i64>(0))?, 5);
        assert!(db.prepare("SELECT 1 FROM current_live_inventory WHERE kind='job_pouch' AND contents IS NULL
            AND job_units='null'")?.exists([])?);
        assert!(db.prepare("SELECT 1 FROM inventory_containers WHERE character=1 AND kind='avatar'
            AND at=?1 AND contents IS NULL")?.exists([observed])?);
        db.execute("UPDATE live_inventory_leases SET renewed_at=unixepoch()-6 WHERE character=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(send(renew(3,2)).await, 409);
    assert_eq!(send(renew(4,3)).await, 409);
    assert_eq!(send(full(5,"Recovered")).await, 204);
    assert!(stored().await.iter().any(|row| row.0 == "carried" && row.4 == 5
        && row.5.as_deref().is_some_and(|contents| contents.contains("Recovered"))));
    assert_eq!(send(renew(3,2)).await, 409);
    assert_eq!(send(renew(6,5)).await, 204);
    // A partial replacement of one member of the acknowledged set invalidates the whole lease.
    assert_eq!(send(json!({"server":"Legion","name":"Blade","at":anchor,"game_session":session,
        "sequence":7,"observed_at":anchor+7,"containers":{"pickup_pet":null}})).await, 204);
    assert_eq!(send(renew(8,6)).await, 409);
    assert_eq!(send(full(9,"Current")).await, 204);
    let new_credential = format!("sroster_{}", auth::random());
    let rotated = auth::digest(&new_credential);
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [rotated])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(send(renew(10,9)).await, 401);
    let rotated_post = async |path: &str, data: Value| api.clone().oneshot(Request::post(path)
        .header(header::AUTHORIZATION,format!("Bearer {new_credential}"))
        .header(header::CONTENT_TYPE,"application/json").body(Body::from(data.to_string())).unwrap()).await.unwrap().status();
    assert_eq!(rotated_post("/v1/telemetry/inventory",renew(10,9)).await, 409);
    assert_eq!(rotated_post("/v1/report",report(anchor+1)).await, 204);
    assert_eq!(rotated_post("/v1/telemetry/inventory",renew(10,9)).await, 409);
}

#[tokio::test]
async fn disconnect_ends_live_inventory_and_restores_saved_views_until_a_new_login() {
    use futures_util::{SinkExt, StreamExt};
    use std::time::Duration;
    use tokio::net::TcpStream;
    use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::{Message, client::IntoClientRequest}};

    let (_tmp, app, reader) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let token = auth::random();
    let token_digest = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 8;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        db.execute("INSERT INTO sroster_publiclink(character_id,digest,label,sections,created_at)
            VALUES(1,?1,'Guest','[\"inventory\",\"worn\"]',CURRENT_TIMESTAMP)", [token_digest])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, body: Value| api.clone().oneshot(Request::post(path)
        .header(header::AUTHORIZATION, format!("Bearer {credential}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string())).unwrap()).await.unwrap().status();
    let read = async |path: &str| {
        let req = if path == "/api/public/profile" {
            Request::get(path).header(header::AUTHORIZATION, format!("Bearer {token}"))
        } else {
            Request::get(path).header(header::COOKIE, format!("sroster_session={reader}"))
        };
        let reply = api.clone().oneshot(req.body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(reply.status(), StatusCode::OK);
        serde_json::from_slice::<Value>(&to_bytes(reply.into_body(), 16000).await.unwrap()).unwrap()
    };
    let old = "a".repeat(32);
    let new = "b".repeat(32);
    let report = |anchor, login: &str| json!({"server":"Legion","name":"Blade","version":1,"level":114,
        "at":anchor,"game_account_id":17,"game_session":login,"job_goods":{"pouch_units":4},
        "inventory":[{"slot":13,"name":"Saved blade","model":21,"quantity":1,"plus":2}]});
    let bag = |name: &str, plus| json!({"size":16,"items":[{"slot":13,"name":name,"model":21,"quantity":1,"plus":plus}]});
    let gear = |name: &str| json!({"size":13,"items":[{"slot":6,"name":name,"model":73,"quantity":1}]});
    let pet = |name: &str| json!({"size":4,"items":[{"slot":1,"name":name,"quantity":1}]});
    let frame = |anchor: i64, login: &str, sequence, name: &str| json!({"server":"Legion","name":"Blade","at":anchor,
        "game_session":login,"sequence":sequence,"observed_at":anchor+1,"carried":bag(name,7),"equipment":gear("Current sword"),
        "containers":{"pickup_pet":pet("Current pet potion"),"job_pouch":{"size":2,"items":[]}},"job_goods":{"pouch_units":0}});
    let events = |anchor, entry: Value| json!({"server":"Legion","name":"Blade","at":anchor,"events":[entry]});
    assert_eq!(send("/v1/report", report(at, &old)).await, 204);
    assert_eq!(send("/v1/containers", json!({"server":"Legion","name":"Blade","at":at,"containers":{
        "equipment":gear("Saved sword"),"pickup_pet":pet("Saved pet potion")
    }})).await, 204);
    assert_eq!(send("/v1/events", events(at, json!({"id":uuid::Uuid::new_v4(),"at":at-1,"kind":"alchemy_attempt",
        "amount":6,"alchemy_session":old,"alchemy_attempt":{"slot":13,"success":true,"model":21}}))).await, 204);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut request = format!("ws://{address}/api/public/profile/live").into_client_request().unwrap();
    request.headers_mut().insert("origin", app.origin.parse().unwrap());
    let (mut stream, _) = connect_async(request).await.unwrap();
    stream.send(Message::Text(json!({"token":token}).to_string().into())).await.unwrap();
    let public_frame = async |stream: &mut WebSocketStream<MaybeTlsStream<TcpStream>>| {
        let message = tokio::time::timeout(Duration::from_secs(2), stream.next()).await.unwrap().unwrap().unwrap();
        serde_json::from_str::<Value>(message.to_text().unwrap()).unwrap()["data"].clone()
    };
    let initial = public_frame(&mut stream).await;
    assert_eq!(initial["sections"]["inventory"][0]["name"], "Saved blade");
    let path = "/v1/telemetry/inventory";
    assert_eq!(send(path, frame(at, &old, 1, "Current blade")).await, 204);
    let current = public_frame(&mut stream).await;
    assert_eq!(current["sections"]["inventory"][0]["name"], "Current blade");
    assert_eq!(current["sections"]["worn"][0]["name"], "Current sword");
    assert_eq!(read("/api/party").await["members"][0]["job_goods"]["pouch_units"], 0);
    let alchemy = "/api/characters/1/alchemy";
    assert_eq!(read(alchemy).await["items"][0]["current_plus"], 7);

    assert_eq!(send("/v1/events", events(at, json!({"id":uuid::Uuid::new_v4(),"at":at+2,
        "kind":"game_disconnect","disconnect_session":old}))).await, 204);
    let fallback = public_frame(&mut stream).await;
    assert_eq!(fallback, read("/api/public/profile").await);
    assert_eq!(fallback["sections"], initial["sections"]);
    let containers = read("/api/characters/1/containers").await;
    assert!(containers["containers"]["carried"].get("live").is_none());
    assert_eq!(containers["containers"]["pickup_pet"]["contents"]["items"][0]["name"], "Saved pet potion");
    assert_eq!(read("/api/items?source=carried").await["items"][0]["item"]["name"], "Saved blade");
    assert_eq!(read("/api/characters/1/cards/carried/13").await["item"]["name"], "Saved blade");
    assert_eq!(read("/api/party").await["members"][0]["job_goods"]["pouch_units"], 4);
    let stall = read("/api/characters/1/stall-inventory").await;
    assert_eq!(stall["fresh"], false);
    assert_eq!(stall["rows"][0]["item"]["name"], "Saved blade");
    assert_eq!(read(alchemy).await["items"][0]["current_plus"], Value::Null);

    assert_eq!(send(path, frame(at, &old, 2, "Delayed blade")).await, 409);
    assert_eq!(send("/v1/report", report(at + 1, &old)).await, 204);
    assert_eq!(send(path, frame(at + 1, &old, 3, "Delayed blade")).await, 409);
    assert_eq!(send("/v1/report", report(at + 3, &new)).await, 204);
    assert_eq!(send(path, frame(at + 3, &new, 1, "Rejoined blade")).await, 204);
    assert_eq!(read("/api/public/profile").await["sections"]["inventory"][0]["name"], "Rejoined blade");
    server.abort();
}

#[tokio::test]
async fn live_cargo_updates_the_private_container_search_and_card_in_the_same_scope() {
    let (_temp, app, reader) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let public = auth::random();
    let public_digest = auth::digest(&public);
    let at = chrono::Utc::now().timestamp() - 4;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        db.execute("INSERT INTO sroster_publiclink(character_id,digest,label,sections,created_at)
            VALUES(1,?1,'Guest','[\"inventory\"]',CURRENT_TIMESTAMP)", [public_digest])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, body: Value| api.clone().oneshot(Request::post(path)
        .header(header::AUTHORIZATION, format!("Bearer {credential}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string())).unwrap()).await.unwrap().status();
    let read = async |path: &str| {
        let req = if path == "/api/public/profile" {
            Request::get(path).header(header::AUTHORIZATION, format!("Bearer {public}"))
        } else {
            Request::get(path).header(header::COOKIE, format!("sroster_session={reader}"))
        };
        let response = api.clone().oneshot(req.body(Body::empty()).unwrap()).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 32_768).await.unwrap();
        (status, serde_json::from_slice::<Value>(&bytes).unwrap())
    };
    let login = "a".repeat(32);
    let regular_goods = json!({"pouch_units":3,"transport_units":5});
    let report = |time, session: &str| json!({"server":"Legion","name":"Blade","version":1,"level":114,"at":time,
        "game_account_id":17,"game_session":session,"job_goods":regular_goods,
        "inventory":[{"slot":13,"name":"Carried potion","quantity":1}]});
    let saved = json!({"slot":2,"name":"Stored pet potion","model":731,"quantity":1});
    let new = json!({"slot":2,"name":"Live pet potion","model":731,"quantity":3});
    let cargo = json!({"pickup_pet":{"size":4,"items":[new]},"transport":{"size":4,"items":[]},"job_pouch":null});
    let upload = |sequence, session: &str, containers: Value| json!({"server":"Legion","name":"Blade","at":at,
        "game_session":session,"sequence":sequence,"containers":containers});
    assert_eq!(send("/v1/report", report(at, &login)).await, 204);
    assert_eq!(send("/v1/containers", json!({"server":"Legion","name":"Blade","at":at,"containers":{
        "pickup_pet":{"size":4,"items":[saved]},"transport":{"size":4,"items":[]},
        "job_pouch":{"size":2,"items":[{"slot":0,"name":"Job goods","quantity":3}]}
    }})).await, 204);
    let path = "/v1/telemetry/inventory";
    assert_eq!(send(path, upload(1, &"b".repeat(32), cargo.clone())).await, 409);
    assert_eq!(send(path, upload(1, &login, json!({"storage":null}))).await, 400);
    let mut partial = upload(1, &login, cargo.clone());
    partial["carried"] = json!({"size":16,"items":[]});
    assert_eq!(send(path, partial).await, 400);
    let mut unpaired = upload(1, &login, json!({"pickup_pet":null}));
    unpaired["job_goods"] = json!({"transport_units":0});
    assert_eq!(send(path, unpaired).await, 400);
    let mut live_cargo = upload(2, &login, cargo);
    live_cargo["job_goods"] = json!({"pouch_units":null,"transport_units":9_007_199_254_740_992u64});
    assert_eq!(send(path, live_cargo.clone()).await, 400);
    let mut roster_changes = app.changes.subscribe();
    live_cargo["job_goods"]["transport_units"] = json!(0);
    assert_eq!(send(path, live_cargo.clone()).await, 204);
    assert!(roster_changes.has_changed().unwrap());
    roster_changes.borrow_and_update();
    live_cargo["sequence"] = json!(3);
    assert_eq!(send(path, live_cargo).await, 204);
    assert!(!roster_changes.has_changed().unwrap());
    let mut replay = upload(1, &login, json!({"pickup_pet":null,"job_pouch":null,"transport":null}));
    replay["job_goods"] = json!({"pouch_units":17,"transport_units":20});
    assert_eq!(send(path, replay).await, 204);
    assert!(!roster_changes.has_changed().unwrap());
    let live_goods = json!({"transport_units":0});
    assert_eq!(read("/api/party").await.1["members"][0]["job_goods"], live_goods);
    assert_eq!(read("/api/characters/1").await.1["character"]["job_goods"], live_goods);

    let inventory = "/api/characters/1/containers";
    let current = read(inventory).await.1;
    let containers = &current["containers"];
    assert_eq!(containers["pickup_pet"]["report_at"], at);
    assert_eq!(containers["pickup_pet"]["live"], true);
    assert_eq!(containers["pickup_pet"]["contents"]["items"], json!([new]));
    assert_eq!(containers["transport"]["contents"]["items"], json!([]));
    assert!(containers["job_pouch"]["contents"].is_null());
    let card = "/api/characters/1/cards/pickup_pet/2";
    assert_eq!(read(card).await.1["item"]["name"], new["name"]);
    let search = "/api/items?source=pickup_pet&q=potion";
    assert_eq!(read(search).await.1["items"][0]["item"], new);
    assert_eq!(read("/api/items?source=job_pouch").await.1["items"], json!([]));
    assert_eq!(read("/api/characters/1/containers?carried_and_worn=true").await.1["containers"], json!({}));
    let anonymous = read("/api/public/profile").await.1;
    assert_eq!(anonymous["sections"]["inventory"][0]["name"], "Carried potion");
    assert!(!anonymous.to_string().contains("job_goods"));

    app.db(|db| {
        db.execute("UPDATE live_inventory_frames SET at=unixepoch()-7", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read(card).await.1["item"]["name"], saved["name"]);
    assert_eq!(read(search).await.1["items"][0]["item"], saved);
    assert_eq!(read("/api/party").await.1["members"][0]["job_goods"], regular_goods);
    assert_eq!(send(path, upload(4, &login, json!({"pickup_pet":null}))).await, 204);
    assert_eq!(read(card).await.0, StatusCode::NOT_FOUND);

    let mut ambiguous = report(at + 1, &login);
    ambiguous["job_goods"] = json!({"pouch_units":0,"transport_units":13});
    assert_eq!(send("/v1/report", ambiguous).await, 204);
    assert_eq!(send("/v1/containers", json!({"server":"Legion","name":"Blade","at":at+1,"containers":{
        "pickup_pet":null,"transport":null,"job_pouch":{"size":2,"items":[]},
    }})).await, 204);
    let fallback = read(inventory).await.1;
    for kind in ["pickup_pet", "transport"] {
        assert_eq!(fallback["containers"][kind]["at"], at + 1);
        assert!(fallback["containers"][kind]["contents"].is_null());
        assert!(fallback["containers"][kind].get("live").is_none());
    }
    assert_eq!(fallback["containers"]["job_pouch"]["contents"]["items"], json!([]));
    assert_eq!(read("/api/party").await.1["members"][0]["job_goods"], json!({"pouch_units":0,"transport_units":13}));
    assert_eq!(read(card).await.0, StatusCode::NOT_FOUND);
    assert_eq!(read(search).await.1["items"], json!([]));

    let next_login = "c".repeat(32);
    assert_eq!(send("/v1/report", report(at+2, &next_login)).await, 204);
    assert_eq!(send(path, upload(5, &login, json!({"pickup_pet":null}))).await, 409);
    assert!(read(inventory).await.1["containers"].get("pickup_pet").is_none());

    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read(inventory).await.0, StatusCode::NOT_FOUND);
    assert_eq!(read(search).await.1["items"], json!([]));
    assert_eq!(read("/api/party").await.1["members"], json!([]));
}

#[tokio::test]
async fn carried_inventory_sources_agree_across_search_cards_stall_and_public_links() {
    let (_temp, app, reader) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let public = auth::random();
    let installation_digest = auth::digest(&credential);
    let public_digest = auth::digest(&public);
    let at = chrono::Utc::now().timestamp() - 5;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [installation_digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        db.execute("INSERT INTO sroster_publiclink(character_id,digest,label,sections,created_at)
            VALUES(1,?1,'Guest','[\"inventory\"]',CURRENT_TIMESTAMP)", [public_digest])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, body: Value| {
        let response = api.clone().oneshot(Request::post(path)
            .header(header::AUTHORIZATION, format!("Bearer {credential}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
    };
    let read = async |path: &str| {
        let request = if path == "/api/public/profile" {
            Request::get(path).header(header::AUTHORIZATION, format!("Bearer {public}"))
        } else {
            Request::get(path).header(header::COOKIE, format!("sroster_session={reader}"))
        };
        let response = api.clone().oneshot(request.body(Body::empty()).unwrap()).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 32_768).await.unwrap();
        (status, serde_json::from_slice::<Value>(&bytes).unwrap())
    };
    let report = |anchor, account, login: &str, item: &Value| json!({"version":1,"server":"Legion","name":"Blade",
        "level":114,"at":anchor,"game_account_id":account,"game_session":login,"inventory":[item]});
    let container = |anchor, contents: Value| json!({"server":"Legion","name":"Blade","at":anchor,
        "containers":{"carried":contents}});
    let legacy = json!({"slot":13,"name":"Legacy potion","model":21,"quantity":7});
    let saved = json!({"slot":13,"name":"Saved potion","model":22,"quantity":4});
    let live = json!({"slot":13,"name":"Live potion","model":23,"quantity":2});
    let session = "a".repeat(32);
    let bag_url = "/api/characters/1/containers?carried_and_worn=true";
    let counts_url = "/api/characters/1/containers?carried_and_worn=true&include_counts=true";
    let card_url = "/api/characters/1/cards/carried/13";
    let search_url = "/api/items?q=potion&source=on_character";
    let stall_url = "/api/characters/1/stall-inventory";
    let guest_url = "/api/public/profile";
    let show = async |item: &Value| {
        let (status, card) = read(card_url).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(card["item"]["name"], item["name"]);
        let (_, search) = read(search_url).await;
        assert_eq!(search["items"][0]["item"], *item);
        assert_eq!(search["places"], 1);
        assert_eq!(search["quantity_total"], json!(item["quantity"].as_u64().unwrap().to_string()));
        let counts = read(counts_url).await.1;
        assert_eq!(counts["counts"]["carried"]["groups"], json!([{"slots":[item["slot"]],
            "quantity_total":item["quantity"].as_u64().unwrap().to_string(),"unknown_quantity_places":0}]));
        assert_eq!(read(stall_url).await.1["rows"][0]["item"], *item);
        let public = read(guest_url).await.1;
        assert!(public.get("counts").is_none());
        assert_eq!(public["sections"]["inventory"],
            json!([{"slot":item["slot"],"name":item["name"],"quantity":item["quantity"]}]));
    };

    send("/v1/report", report(at, 17, &session, &legacy)).await;
    assert!(read(bag_url).await.1["containers"].get("carried").is_none());
    let legacy_counts = read(counts_url).await.1;
    assert!(legacy_counts["containers"].get("carried").is_none());
    assert_eq!(legacy_counts["counts"]["carried"]["report_at"], at);
    show(&legacy).await;
    send("/v1/containers", container(at, json!({"size":16,"items":[saved]}))).await;
    let (_, bag) = read(bag_url).await;
    assert_eq!(bag["containers"]["carried"]["report_at"], at);
    assert_eq!(bag["containers"]["carried"]["contents"]["items"], json!([saved]));
    show(&saved).await;
    send("/v1/telemetry/inventory", json!({"server":"Legion","name":"Blade","at":at,"game_session":session,
        "sequence":1,"carried":{"size":16,"items":[live]},"equipment":{"size":13,"items":[]}})).await;
    assert_eq!(read(bag_url).await.1["containers"]["carried"]["live"], true);
    show(&live).await;
    app.db(|db| {
        db.execute("UPDATE live_inventory_frames SET at=unixepoch()-7", [])?;
        Ok(())
    }).await.unwrap();
    show(&saved).await;

    send("/v1/report", report(at + 1, 17, &session, &legacy)).await;
    assert!(read(bag_url).await.1["containers"].get("carried").is_none());
    show(&legacy).await;
    send("/v1/containers", container(at + 1, Value::Null)).await;
    let unavailable = &read(bag_url).await.1["containers"]["carried"];
    assert_eq!(unavailable["report_at"], at + 1);
    assert!(unavailable["contents"].is_null());
    assert!(read(counts_url).await.1["counts"]["carried"]["groups"].is_null());
    assert_eq!(read(card_url).await.0, StatusCode::NOT_FOUND);
    assert_eq!(read(search_url).await.1["items"], json!([]));
    assert!(read(stall_url).await.1["rows"].is_null());
    assert!(read(guest_url).await.1["sections"]["inventory"].is_null());

    send("/v1/report", report(at + 2, 17, &session, &legacy)).await;
    send("/v1/containers", container(at + 2, json!({"size":16,"items":[]}))).await;
    assert_eq!(read(bag_url).await.1["containers"]["carried"]["contents"]["items"], json!([]));
    assert_eq!(read(counts_url).await.1["counts"]["carried"]["groups"], json!([]));
    assert_eq!(read(card_url).await.0, StatusCode::NOT_FOUND);
    assert_eq!(read(search_url).await.1["items"], json!([]));
    assert_eq!(read(stall_url).await.1["total"], 0);
    assert_eq!(read(guest_url).await.1["sections"]["inventory"], json!([]));

    send("/v1/report", report(at + 3, 18, &"b".repeat(32), &legacy)).await;
    assert!(read(bag_url).await.1["containers"].get("carried").is_none());
    show(&legacy).await;
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read(bag_url).await.0, StatusCode::NOT_FOUND);
    assert_eq!(read(card_url).await.0, StatusCode::NOT_FOUND);
    assert_eq!(read(stall_url).await.0, StatusCode::NOT_FOUND);
    assert_eq!(read(search_url).await.1["items"], json!([]));
    assert_eq!(read(guest_url).await.1["sections"]["inventory"][0]["name"], "Legacy potion");
}

#[tokio::test]
async fn live_inventory_checks_scope_and_orders_changes_without_replacing_the_full_report() {
    let (_temp, app, reader) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let at = chrono::Utc::now().timestamp() - 10;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, body: Value| api.clone().oneshot(Request::post(path)
        .header(header::AUTHORIZATION, format!("Bearer {credential}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string())).unwrap()).await.unwrap().status();
    let read = async |path: &str| {
        let response = api.clone().oneshot(Request::get(path)
            .header(header::COOKIE, format!("sroster_session={reader}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 32_768).await.unwrap();
        (status, serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null))
    };
    let session = "a".repeat(32);
    let saved = json!({"slot":13,"name":"Durable bag item","model":21,"quantity":1,"plus":0});
    let live = json!({"slot":13,"name":"Live bag item","model":22,"code":"ITEM_LIVE","quantity":1,"plus":0});
    let armor = json!({"slot":2,"name":"Live armor","model":31,"quantity":1,"plus":5});
    let suit = json!({"slot":8,"name":"Live suit","model":32,"quantity":1,"plus":0});
    let rolls = |mut item: Value, family, variance| {
        item["roll_source"] = json!({"family":family,"variance":variance});
        item["stat_rolls"] = json!({"critical":99}); // Publisher-supplied percentages are ignored.
        item
    };
    let with_percentages = |mut item: Value| {
        item["stat_rolls"] = json!({"physical_absorption":100,"magical_absorption":0});
        item
    };
    let attributes = json!([{"id":321,"label":"Strength 4 Increase"}]);
    let mut live_input = rolls(live.clone(), 5, 31u64);
    live_input["stat_values"] = json!({"magical_absorption":[99,99]});
    live_input["roll_source"]["stat_values"] = json!({"physical_absorption":[13.3,13.3],"critical":[99,99]});
    live_input["roll_source"]["blue_options"] = json!(2);
    live_input["roll_source"]["blue_attributes"] = attributes.clone();
    let mut live_output = with_percentages(live.clone());
    live_output["stat_values"] = json!({"physical_absorption":[13.3,13.3]});
    live_output["blue_options"] = json!(2);
    live_output["blue_attributes"] = attributes.clone();
    let mut saved_input = rolls(saved.clone(), 12, 31);
    saved_input["roll_source"]["blue_options"] = json!(0);
    saved_input["blue_attributes"] = attributes.clone();
    let mut saved_output = with_percentages(saved.clone());
    saved_output["blue_options"] = json!(0);
    let report = |anchor| json!({"version":1,"level":114,"server":"Legion","name":"Blade",
        "at":anchor,"game_account_id":17,"game_session":session,"inventory":[saved_input]});
    let frame = |anchor, sequence, slots: Value| json!({"server":"Legion","name":"Blade",
        "at":anchor,"game_session":session,"sequence":sequence,"carried":{"size":16,"items":slots},
        "equipment":{"size":13,"items":[rolls(armor.clone(), 1, 1 << 25),rolls(suit.clone(), 6, 0)],
                     "job_slot_observed":true}});
    let upload = "/v1/telemetry/inventory";
    let containers = "/api/characters/1/containers?carried_and_worn=true";
    let card = "/api/characters/1/cards/carried/13";
    let search = "/api/items?source=carried";
    let stall = "/api/characters/1/stall-inventory";
    let pet_card = "/api/characters/1/cards/pickup_pet/1";
    let storage_card = "/api/characters/1/cards/storage/1";
    let pet_item = json!({"slot":1,"name":"Pet's shield","model":51,"quantity":1,"plus":2});

    assert_eq!(send("/v1/report", report(at)).await, StatusCode::NO_CONTENT);
    assert_eq!(send("/v1/containers", json!({"server":"Legion","name":"Blade","at":at,
        "containers":{"equipment":{"size":13,"items":[rolls(armor.clone(), 1, 31)]},
            "storage":{"size":16,"items":[rolls(pet_item.clone(), 4, 31 << 15)]},
            "pickup_pet":{"size":3,"items":[rolls(pet_item.clone(), 4, 31 << 15)]},
            "transport":{"size":3,"items":[rolls(pet_item.clone(), 4, 31 << 15)]}}})).await, StatusCode::NO_CONTENT);
    assert_eq!(read(containers).await.1["containers"]["equipment"]["contents"]["items"][0]["stat_rolls"]["durability_capacity"], 100);
    let (status, pet) = read(pet_card).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(pet["item"]["stat_rolls"]["block_rate"], 100);
    assert!(pet["item"].get("roll_source").is_none());
    let (status, storage) = read(storage_card).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(storage["item"]["stat_rolls"]["block_rate"], 100);
    assert!(storage["item"].get("roll_source").is_none());
    let (_, search_pet) = read("/api/items?source=pickup_pet").await;
    assert_eq!(search_pet["items"][0]["item"]["stat_rolls"]["block_rate"], 100);
    assert_eq!(read("/api/items?source=transport").await.1["items"][0]["item"], pet_item);
    let mut wrong_session = frame(at, 1, json!([live_input]));
    wrong_session["game_session"] = json!("b".repeat(32));
    assert_eq!(send(upload, wrong_session).await, StatusCode::CONFLICT);
    assert_eq!(send(upload, frame(at, 1, json!([live,live]))).await, StatusCode::BAD_REQUEST);
    for slot in [12, 16] {
        let mut invalid = live.clone();
        invalid["slot"] = json!(slot);
        assert_eq!(send(upload, frame(at, 1, json!([invalid]))).await, StatusCode::BAD_REQUEST);
    }
    let (_, durable_card) = read(card).await;
    assert_eq!(durable_card["item"]["name"], "Durable bag item");
    assert_eq!(durable_card["item"]["stat_rolls"], with_percentages(saved.clone())["stat_rolls"]);
    assert_eq!(durable_card["item"]["blue_options"], 0);
    assert!(durable_card["item"].get("blue_attributes").is_none());
    assert_eq!(send(upload, frame(at, 2, json!([live_input]))).await, StatusCode::NO_CONTENT);
    let (status, body) = read(containers).await;
    assert_eq!(status, StatusCode::OK);
    let actual = &body["containers"];
    assert_eq!(actual["carried"]["contents"], json!({"size":16,"items":[live_output]}));
    assert_eq!(actual["carried"]["live"], true);
    let mut armor_with_roll = armor.clone();
    armor_with_roll["stat_rolls"] = json!({"durability_capacity":0,"physical_reinforcement":0,"magical_reinforcement":0,
        "physical_defense":0,"magical_defense":0,"parry_rate":3});
    assert_eq!(actual["equipment"]["contents"]["items"], json!([armor_with_roll]));
    assert_eq!(actual["job_equipment"]["contents"]["items"], json!([suit]));
    assert!(actual.get("storage").is_none());
    let (_, live_card) = read(card).await;
    assert_eq!(live_card["item"]["name"], "Live bag item");
    assert_eq!(live_card["item"]["stat_rolls"], with_percentages(live.clone())["stat_rolls"]);
    assert_eq!(live_card["item"]["stat_values"], live_output["stat_values"]);
    assert_eq!(live_card["item"]["blue_options"], 2);
    assert_eq!(live_card["item"]["blue_attributes"], attributes);
    assert!(live_card["item"].get("roll_source").is_none());
    assert_ne!(live_card["fingerprint"], durable_card["fingerprint"]);
    assert_eq!(read(search).await.1["items"][0]["item"], live_output);
    assert_eq!(read(stall).await.1["rows"][0]["item"], live_output);
    assert_eq!(read("/api/characters/1").await.1["character"]["inventory"], json!([saved_output]));

    let mut rerolled_blue = live_input.clone();
    rerolled_blue["roll_source"]["blue_attributes"][0]["label"] = json!("Strength 6 Increase");
    assert_eq!(send(upload, frame(at, 3, json!([rerolled_blue]))).await, StatusCode::NO_CONTENT);
    let (_, changed_blue_card) = read(card).await;
    assert_eq!(changed_blue_card["item"]["stat_rolls"], live_card["item"]["stat_rolls"]);
    assert_eq!(changed_blue_card["item"]["blue_attributes"][0]["label"], "Strength 6 Increase");
    assert_ne!(changed_blue_card["fingerprint"], live_card["fingerprint"]);
    let mut malformed_blue = rolls(live.clone(), 5, 31 << 5);
    malformed_blue["roll_source"]["blue_options"] = json!(1);
    malformed_blue["roll_source"]["blue_attributes"] = json!([{"id":0,"label":"Invalid native option"}]);
    assert_eq!(send(upload, frame(at, 4, json!([malformed_blue]))).await, StatusCode::NO_CONTENT);
    let (_, changed_roll_card) = read(card).await;
    assert_eq!(changed_roll_card["item"]["stat_rolls"], json!({"physical_absorption":0,"magical_absorption":100}));
    assert_eq!(changed_roll_card["item"]["blue_options"], 1);
    assert!(changed_roll_card["item"].get("blue_attributes").is_none());
    assert_eq!(send(upload, frame(at, 1, json!([]))).await, StatusCode::NO_CONTENT);
    assert_eq!(read(card).await.1["item"]["name"], "Live bag item");
    assert_eq!(send(upload, frame(at, 5, json!([]))).await, StatusCode::NO_CONTENT);
    assert_eq!(read(card).await.0, StatusCode::NOT_FOUND);
    assert_eq!(read(search).await.1["items"], json!([]));
    assert_eq!(read(stall).await.1["rows"], json!([]));

    app.db(|db| {
        db.execute("UPDATE live_inventory_frames SET at=unixepoch()-7", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(send(upload, frame(at, 5, json!([]))).await, StatusCode::NO_CONTENT);
    assert_eq!(read(card).await.1["item"]["name"], "Durable bag item");
    assert_eq!(send(upload, frame(at, 6, json!([]))).await, StatusCode::NO_CONTENT);
    assert_eq!(read(card).await.0, StatusCode::NOT_FOUND);
    assert_eq!(send("/v1/report", report(at + 1)).await, StatusCode::NO_CONTENT);
    assert_eq!(read(card).await.1["item"]["name"], "Durable bag item");
    assert_eq!(send(upload, frame(at, 5, json!([]))).await, StatusCode::CONFLICT);
    assert_eq!(send(upload, frame(at + 1, 1, json!([live]))).await, StatusCode::NO_CONTENT);
    assert_eq!(read(card).await.1["item"]["name"], "Live bag item");
    let mut malformed = live.clone();
    malformed["roll_source"] = json!({"family":5,"variance":"31"});
    assert_eq!(send(upload, frame(at + 1, 2, json!([malformed]))).await, StatusCode::NO_CONTENT);
    assert!(read(card).await.1["item"].get("stat_rolls").is_none());
    let invalid_variance = rolls(live, 5, 1 << 10);
    assert_eq!(send(upload, frame(at + 1, 3, json!([invalid_variance]))).await, StatusCode::NO_CONTENT);
    assert!(read(card).await.1["item"].get("stat_rolls").is_none());
    app.db(|db| {
        db.execute("UPDATE sroster_character SET received_at=datetime('now','-91 seconds') WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(send(upload, frame(at + 1, 2, json!([]))).await, StatusCode::CONFLICT);
    assert_eq!(read(card).await.1["item"]["name"], "Durable bag item");
    app.db(|db| {
        db.execute("UPDATE sroster_character SET received_at=CURRENT_TIMESTAMP WHERE id=1", [])?;
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read(containers).await.0, StatusCode::NOT_FOUND);
    assert_eq!(read(card).await.0, StatusCode::NOT_FOUND);
    assert_eq!(read(pet_card).await.0, StatusCode::NOT_FOUND);
    assert_eq!(read(storage_card).await.0, StatusCode::NOT_FOUND);
    assert_eq!(read(search).await.1["items"], json!([]));
    assert_eq!(read(stall).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn current_avatar_container_is_private_and_distinguishes_empty_from_unavailable() {
    use futures_util::{SinkExt, StreamExt};
    use tokio::net::{TcpListener, TcpStream};
    use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::{Message, client::IntoClientRequest}};

    async fn avatar_view(socket: &mut WebSocketStream<MaybeTlsStream<TcpStream>>) -> Value {
        tokio::time::timeout(std::time::Duration::from_secs(3), async {
            while let Some(Ok(Message::Text(message))) = socket.next().await {
                let frame: Value = serde_json::from_str(message.as_str()).unwrap();
                if frame["type"] == "view" && frame["view"]["topic"] == "containers" {
                    return frame["data"].clone();
                }
            }
            panic!("Avatar container view closed");
        }).await.unwrap()
    }

    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let credential = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 20;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [credential])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, body: Value| api.clone().oneshot(Request::post(path)
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string())).unwrap()).await.unwrap().status();
    let read = async |path: &str, session: &str| {
        let response = api.clone().oneshot(Request::get(path)
            .header(header::COOKIE, format!("sroster_session={session}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 32_768).await.unwrap();
        (status, serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null))
    };
    let first = "a".repeat(32);
    let second = "b".repeat(32);
    let report = |time, session: &str, avatar| json!({"version":1,"level":114,"server":"Legion","name":"Blade",
        "at":time,"game_account_id":17,"game_session":session,"avatar":avatar});
    let avatar_path = "/api/characters/1/containers";
    let card_path = "/api/characters/1/cards/avatar/3";
    let spirit_path = "/api/characters/1/cards/avatar/4";
    let expires = at + 3601;
    let dress = json!({"slot":3,"name":"Native avatar","model":31,"quantity":1,"plus":7,"avatar_kind":"dress"});
    let spirit = json!({"slot":4,"name":"Native spirit","model":32,"quantity":1,"plus":0,"avatar_kind":"spirit"});
    let label = json!([{"id":321,"label":"Strength 7 Increase"}]);
    let mut observed = dress.clone();
    observed["roll_source"] = json!({"family":13,"variance":31,"blue_options":2,"blue_attributes":label,"expires_at":expires});
    let mut observed_spirit = spirit.clone();
    observed_spirit["roll_source"] = json!({"family":14,"expires_at":expires});
    let frame = json!({"size":5,"items":[observed,observed_spirit]});
    let mut projected = dress.clone();
    projected["blue_options"] = json!(2);
    projected["blue_attributes"] = label;
    let mut projected_spirit = spirit;
    projected_spirit["expires_at"] = json!(expires);
    let contents = json!({"size":5,"items":[projected,projected_spirit]});

    assert_eq!(send("/v1/report", report(at, &first, frame.clone())).await, StatusCode::NO_CONTENT);
    let (_, body) = read(avatar_path, &friend).await;
    assert_eq!(body["containers"]["avatar"]["contents"], contents);
    assert_eq!(body["containers"]["avatar"]["changed_at"], at);
    let card = read(card_path, &friend).await.1;
    assert_eq!(card["item"]["name"], "Native avatar");
    assert_eq!(card["item"]["blue_attributes"], contents["items"][0]["blue_attributes"]);
    assert_eq!(card["item"].get("durability"), Some(&Value::Null));
    for field in ["stat_rolls", "roll_source", "expires_at"] {
        assert!(card["item"].get(field).is_none());
    }
    assert_eq!(read(card_path, "").await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(read(spirit_path, &friend).await.1["item"]["expires_at"], expires);
    assert_eq!(read(spirit_path, "").await.0, StatusCode::UNAUTHORIZED);
    let search = read("/api/items?q=avatar&source=on_character", &friend).await.1;
    assert_eq!(search["items"][0]["source"], "avatar");
    assert_eq!(search["items"][0]["item"]["blue_options"], 2);
    let search = read("/api/items?q=spirit&source=avatar", &friend).await.1;
    assert_eq!(search["items"][0]["item"]["expires_at"], expires);
    assert_eq!(send("/v1/containers", json!({"server":"Legion","name":"Blade","at":at,
        "containers":{"avatar":null}})).await, StatusCode::BAD_REQUEST);
    assert_eq!(send("/v1/report", report(at+1, &first, frame.clone())).await, StatusCode::NO_CONTENT);
    assert_eq!(read(avatar_path, &friend).await.1["containers"]["avatar"]["changed_at"], at);

    assert_eq!(send("/v1/report", report(at+2, &second, frame.clone())).await, StatusCode::NO_CONTENT);
    assert_eq!(read(avatar_path, &friend).await.1["containers"]["avatar"]["changed_at"], at+2);
    let bad_slots = json!({"size":5,"items":[dress,dress]});
    assert_eq!(send("/v1/report", report(at+3, &second, bad_slots)).await, StatusCode::NO_CONTENT);
    assert_eq!(read(avatar_path, &friend).await.1["containers"]["avatar"]["contents"], Value::Null);
    assert_eq!(read(card_path, &friend).await.0, StatusCode::NOT_FOUND);
    let empty = json!({"size":5,"items":[]});
    assert_eq!(send("/v1/report", report(at+4, &second, empty.clone())).await, StatusCode::NO_CONTENT);
    assert_eq!(read(avatar_path, &friend).await.1["containers"]["avatar"]["contents"], empty);
    let mut older_publisher = report(at+5, &second, Value::Null);
    older_publisher.as_object_mut().unwrap().remove("avatar");
    assert_eq!(send("/v1/report", older_publisher).await, StatusCode::NO_CONTENT);
    assert!(read(avatar_path, &friend).await.1["containers"].get("avatar").is_none());
    let mut unmatched = frame.clone();
    unmatched["items"][0]["roll_source"]["family"] = json!(14);
    assert_eq!(send("/v1/report", report(at+6, &second, unmatched)).await, StatusCode::NO_CONTENT);
    assert_eq!(read(avatar_path, &friend).await.1["containers"]["avatar"]["contents"]["items"][0], dress);
    assert_eq!(send("/v1/report", report(at+7, &second, frame.clone())).await, StatusCode::NO_CONTENT);

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
    request.headers_mut().insert("origin", app.origin.parse().unwrap());
    request.headers_mut().insert("cookie", format!("sroster_session={friend}").parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    socket.send(Message::Text(r#"{"type":"subscribe","views":[{"topic":"containers","character":1,"carried_and_worn":true}]}"#.into())).await.unwrap();
    assert_eq!(avatar_view(&mut socket).await["containers"]["avatar"]["contents"], contents);

    let live = |anchor, observed, sequence, login: &str, avatar| json!({"server":"Legion","name":"Blade","at":anchor,
        "observed_at":observed,"game_session":login,"sequence":sequence,"containers":{"avatar":avatar}});
    let upload = "/v1/telemetry/inventory";
    assert_eq!(send(upload, live(at+7, at+7, 1, &second, empty.clone())).await, 400);
    assert_eq!(send(upload, live(at+7, at+9, 1, &first, empty.clone())).await, 409);
    let mut upgraded = frame.clone();
    upgraded["items"][0]["plus"] = json!(8);
    upgraded["items"][1]["roll_source"]["expires_at"] = json!(0);
    assert_eq!(send(upload, live(at+7, at+8, 1, &second, upgraded)).await, 204);
    let equipped = avatar_view(&mut socket).await;
    assert_eq!(equipped["containers"]["avatar"]["contents"]["items"][0]["plus"], 8);
    assert_eq!(equipped["containers"]["avatar"]["contents"]["items"][1]["expires_at"], 0);
    assert_eq!(read(spirit_path, &friend).await.1["item"]["expires_at"], 0);
    assert_eq!(read(card_path, &friend).await.1["item"]["blue_options"], 2);
    assert_eq!(read("/api/items?q=avatar&source=avatar", &friend).await.1["items"][0]["item"]["plus"], 8);
    assert_eq!(send(upload, live(at+7, at+9, 2, &second, empty.clone())).await, 204);
    let unequipped = avatar_view(&mut socket).await;
    assert_eq!(unequipped["containers"]["avatar"]["contents"], empty);
    assert_eq!(unequipped["containers"]["avatar"]["changed_at"], at+9);
    assert_eq!(unequipped, read("/api/characters/1/containers?carried_and_worn=true", &friend).await.1);
    assert_eq!(read(card_path, &friend).await.0, 404);
    assert_eq!(read("/api/items?source=avatar", &friend).await.1["items"], json!([]));

    let mut delayed = report(at+8, &second, Value::Null);
    delayed.as_object_mut().unwrap().remove("avatar");
    assert_eq!(send("/v1/report", delayed).await, 204);
    assert_eq!(read(avatar_path, &friend).await.1["containers"]["avatar"]["contents"], empty);
    assert_eq!(send(upload, live(at+8, at+9, 3, &second, frame.clone())).await, 204);
    assert_eq!(read(avatar_path, &friend).await.1["containers"]["avatar"]["contents"], empty);
    assert_eq!(send(upload, live(at+8, at+10, 4, &second, Value::Null)).await, 204);
    assert_eq!(avatar_view(&mut socket).await["containers"]["avatar"]["contents"], Value::Null);

    assert_eq!(send("/v1/report", report(at+11, &"c".repeat(32), frame)).await, 204);
    assert_eq!(avatar_view(&mut socket).await["containers"]["avatar"]["contents"], contents);
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    assert!(avatar_view(&mut socket).await.is_null());
    assert_eq!(read(avatar_path, &friend).await.0, StatusCode::NOT_FOUND);
    assert_eq!(read(card_path, &friend).await.0, StatusCode::NOT_FOUND);
    assert_eq!(read(spirit_path, &friend).await.0, StatusCode::NOT_FOUND);
    assert_eq!(read("/api/items?q=avatar&source=avatar", &friend).await.1["items"], json!([]));
    server.abort();
}

#[tokio::test]
async fn confirmed_job_equipment_is_a_distinct_private_container() {
    let (_temp, app, reader) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let at = chrono::Utc::now().timestamp() - 10;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let upload = async |at, containers| {
        api.clone().oneshot(Request::post("/v1/containers")
            .header(header::AUTHORIZATION, format!("Bearer {credential}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({"server":"Legion","name":"Blade","at":at,"containers":containers}).to_string()))
            .unwrap()).await.unwrap().status()
    };
    let read = async |path: &str, cookie: &str| {
        let response = api.clone().oneshot(Request::get(path)
            .header(header::COOKIE, format!("sroster_session={cookie}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 32_768).await.unwrap();
        (status, serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null))
    };
    let sample = "/api/characters/1/containers";
    let card = "/api/characters/1/cards/job_equipment/8";

    for invalid in [
        json!({"job_equipment":{"size":9,"items":[]}}),
        json!({"storage":{"size":13,"items":[],"job_slot_observed":true}}),
        json!({"equipment":{"size":8,"items":[],"job_slot_observed":true}}),
        json!({"equipment":{"size":13,"items":[{"slot":8,"name":"Unknown"}],"job_slot_observed":true}}),
    ] {
        assert_eq!(upload(at, invalid).await, StatusCode::BAD_REQUEST);
    }
    assert!(read(sample, &reader).await.1["containers"].get("job_equipment").is_none());
    let suit = json!({"slot":8,"name":"Hunter suit","model":31,"quantity":1,"facts":{"level":20}});
    let armor = json!({"slot":2,"name":"Armor","model":32});
    let cargo = json!({"slot":0,"name":"Job goods","quantity":7});
    assert_eq!(upload(at, json!({
        "equipment":{"size":13,"items":[armor,suit],"job_slot_observed":true},
        "job_pouch":{"size":1,"items":[cargo]}
    })).await, StatusCode::NO_CONTENT);
    assert_eq!(upload(at, json!({"equipment":null})).await, StatusCode::NO_CONTENT);
    let response = read(sample, &reader).await;
    assert_eq!(response.0, StatusCode::OK);
    let containers = &response.1["containers"];
    assert_eq!(containers["equipment"]["contents"], json!({"size":13,"items":[armor]}));
    assert_eq!(containers["job_equipment"]["contents"], json!({"size":9,"items":[suit]}));
    assert_eq!(containers["job_pouch"]["contents"]["items"], json!([cargo]));
    assert!(containers["equipment"]["contents"].get("job_slot_observed").is_none());
    let reading = read(card, &reader).await;
    assert_eq!(reading.0, StatusCode::OK);
    assert_eq!(reading.1["item"]["name"], "Hunter suit");
    assert_eq!(reading.1["can_share"], false);
    assert_eq!(read(card, "").await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(read("/api/characters/1/cards/equipment/8", &reader).await.0, StatusCode::NOT_FOUND);
    for source in ["all", "on_character", "job_equipment"] {
        let results = read(&format!("/api/items?q=hunter&source={source}"), &reader).await;
        assert_eq!(results.0, StatusCode::OK);
        assert_eq!(results.1["places"], 1);
        assert_eq!(results.1["quantity_total"], "1");
        assert_eq!(results.1["items"][0]["source"], "job_equipment");
    }

    for (delta, frame, expected, changed_at) in [
        (1, json!({"size":13,"items":[suit,armor],"job_slot_observed":true}), json!([suit]), at),
        (2, json!({"size":13,"items":[armor],"job_slot_observed":true}), json!([]), at + 2),
        (3, json!({"size":13,"items":[suit,armor]}), Value::Null, at + 3),
    ] {
        app.db(move |db| {
            db.execute("UPDATE sroster_character SET reported_at=?1", [at + delta])?;
            Ok(())
        }).await.unwrap();
        assert_eq!(upload(at + delta, json!({"equipment":frame})).await, StatusCode::NO_CONTENT);
        let result = read(sample, &reader).await.1;
        let job = &result["containers"]["job_equipment"];
        assert_eq!(job["at"], at + delta);
        assert_eq!(job["changed_at"], changed_at);
        assert_eq!(job["contents"]["items"], expected);
    }
    assert_eq!(read(card, &reader).await.0, StatusCode::NOT_FOUND);
    assert_eq!(read("/api/characters/1/cards/equipment/8", &reader).await.0, StatusCode::OK);

    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read(sample, &reader).await.0, StatusCode::NOT_FOUND);
    let results = read("/api/items?q=hunter", &reader).await.1;
    assert_eq!(results["items"], json!([]));
}
