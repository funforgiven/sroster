use axum::{body::{Body, to_bytes}, http::Request};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{Message, client::IntoClientRequest}};
use tower::ServiceExt;

use crate::{auth, router, tests::fixture};

async fn next(socket: &mut WebSocketStream<MaybeTlsStream<TcpStream>>) -> (String, Value) {
    tokio::time::timeout(Duration::from_secs(3), async {
        while let Some(message) = socket.next().await {
            let Message::Text(text) = message.unwrap() else { continue; };
            let frame: Value = serde_json::from_str(text.as_str()).unwrap();
            if frame["view"]["topic"] == "saved_item_rules" {
                return (frame["view"]["catalog"].as_str().unwrap().to_owned(), frame["data"].clone());
            }
        }
        panic!("Saved item rule subscription closed");
    }).await.unwrap()
}

#[tokio::test]
async fn saved_item_rule_markers_follow_committed_rows_permissions_and_native_presence() {
    let (_temp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let digest = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 6;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let publish = async |path: &str, payload: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}")).header("content-type", "application/json")
        .body(Body::from(payload.to_string())).unwrap()).await.unwrap().status();
    let read = async |suffix: &str| {
        let response = api.clone().oneshot(Request::get(format!("/api/characters/1/{suffix}"))
            .header("cookie", format!("sroster_session={friend}")).body(Body::empty()).unwrap()).await.unwrap();
        let status = response.status().as_u16();
        let bytes = to_bytes(response.into_body(), 65_536).await.unwrap();
        (status, serde_json::from_slice::<Value>(&bytes).unwrap())
    };
    let session = "a".repeat(32);
    let town = "b".repeat(64);
    let trade = "c".repeat(64);
    let stall = "d".repeat(64);
    let next_trade = "e".repeat(64);
    let report = |time, trade_revision: &str, locale| json!({"version":1,"server":"Legion","name":"Blade","at":time,
        "level":114,"game_session":session,"game_account_id":17,"bot_controls":true,"game_locale":locale,
        "town_buy_revision":town,"town_buy_edit":true,"trade_items_revision":trade_revision,"trade_items_edit":true,
        "stall_rules_revision":stall,"stall_rules_edit":true});
    let frame = |time, revision: &str, key: &str, rows: Value| json!({"server":"Legion","name":"Blade",
        "at":time,"revision":revision,(key):rows});
    assert_eq!(publish("/v1/report", report(at, &trade, 22)).await, 204);

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut connect = format!("ws://{address}/api/live").into_client_request().unwrap();
    connect.headers_mut().insert("origin", app.origin.parse().unwrap());
    connect.headers_mut().insert("cookie", format!("sroster_session={friend}").parse().unwrap());
    let (mut socket, _) = connect_async(connect).await.unwrap();
    let catalogs = ["town_buy", "trade_items", "stall_rules"];
    let views: Vec<_> = catalogs.iter().map(|catalog| json!({"topic":"saved_item_rules","character":1,"catalog":catalog})).collect();
    socket.send(Message::Text(json!({"type":"subscribe","views":views}).to_string().into())).await.unwrap();
    for catalog in catalogs {
        let (actual, marker) = next(&mut socket).await;
        assert_eq!(actual, catalog);
        assert_eq!(marker["status"], "waiting");
        assert_eq!(marker["fresh"], false);
    }

    let town_items = json!([{"id":1,"name":"Health potion","quantity":3,"enabled":true},
        {"id":2,"name":"Mana potion","quantity":5,"enabled":true},
        {"id":3,"name":"IŞIK","code":"ITEM_FIXTURE_I","quantity":2,"enabled":true}]);
    for (catalog, path, key, revision, rows, query) in [
        ("town_buy", "town-buy", "items", &town, town_items.clone(), "?q=mana&enabled=true&limit=1"),
        ("trade_items", "trade-items", "items", &trade, json!([{"id":2,"name":"Silk","quantity":0},
            {"id":3,"name":"IŞIK","code":"ITEM_FIXTURE_I","quantity":2}]), "?sort=quantity"),
        ("stall_rules", "stall-rules", "rows", &stall, json!([{"id":2,"name":"Blade","stall_price":"10"},
            {"id":3,"name":"IŞIK","code":"ITEM_FIXTURE_I","stall_price":"12"}]), "?q=blade"),
    ] {
        assert_eq!(publish(&format!("/v1/{path}"), frame(at, revision, key, rows)).await, 204);
        let (actual, marker) = next(&mut socket).await;
        assert_eq!(actual, catalog);
        assert_eq!(marker, json!({"status":"ready","revision":revision,"fresh":true,"editable":false,"search_locale":null}));
        let (status, page) = read(&format!("{path}{query}")).await;
        assert_eq!(status, 200);
        assert_eq!(page[key][0]["id"], 2);
        for field in ["status", "revision", "fresh", "editable"] {
            assert_eq!(marker[field], page[field]);
        }
    }

    assert_eq!(publish("/v1/report", report(at + 1, &trade, 56)).await, 204);
    for (catalog, path, key, revision) in [
        ("town_buy", "town-buy", "items", &town),
        ("trade_items", "trade-items", "items", &trade),
        ("stall_rules", "stall-rules", "rows", &stall),
    ] {
        let (actual, marker) = next(&mut socket).await;
        assert_eq!(actual, catalog);
        assert_eq!(marker["revision"], revision.as_str());
        assert_eq!(marker["search_locale"], "tr");
        assert_eq!(read(&format!("{path}?q=%C4%B1%C5%9F%C4%B1k")).await.1[key][0]["name"], "IŞIK");
        assert_eq!(read(&format!("{path}?q=i%C5%9Fik")).await.1[key], json!([]));
        assert_eq!(read(&format!("{path}?q=item_fixture_i")).await.1[key][0]["id"], 3);
        assert_eq!(read(&format!("{path}?q=3")).await.1[key][0]["id"], 3);
    }

    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET permissions='[\"town\"]' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    let (catalog, marker) = next(&mut socket).await;
    assert_eq!(catalog, "town_buy");
    assert_eq!(marker["editable"], true);
    // An access change clears browser snapshots and replays all active views.
    for (catalog, path) in [("trade_items", "trade-items"), ("stall_rules", "stall-rules")] {
        let (actual, marker) = next(&mut socket).await;
        assert_eq!(actual, catalog);
        assert_eq!(marker["editable"], false);
        assert_eq!(read(path).await.1["editable"], false);
    }

    assert_eq!(publish("/v1/report", report(at + 2, &next_trade, 56)).await, 204);
    let (catalog, waiting) = next(&mut socket).await;
    assert_eq!(catalog, "trade_items");
    assert_eq!(waiting["status"], "waiting");
    assert_eq!(publish("/v1/trade-items", frame(at + 2, &trade, "items", json!([]))).await, 409);
    assert_eq!(publish("/v1/trade-items", frame(at + 2, &next_trade, "items", json!([]))).await, 204);
    assert_eq!(next(&mut socket).await.1["status"], "ready");
    assert_eq!(read("trade-items").await.1["items"], json!([]));
    assert_eq!(publish("/v1/town-buy", frame(at + 2, &town, "items", town_items)).await, 204);
    assert!(tokio::time::timeout(Duration::from_millis(125), next(&mut socket)).await.is_err());

    assert_eq!(publish("/v1/events", json!({"server":"Legion","name":"Blade","at":at+2,"events":[
        {"id":uuid::Uuid::new_v4(),"at":at+3,"kind":"game_disconnect","disconnect_session":session}
    ]})).await, 204);
    for catalog in catalogs {
        let (actual, marker) = next(&mut socket).await;
        assert_eq!(actual, catalog);
        assert_eq!(marker["status"], "ready");
        assert_eq!(marker["fresh"], false);
        assert_eq!(marker["editable"], false);
    }
    let saved = read("town-buy?q=mana").await.1;
    assert_eq!(saved["items"][0]["quantity"], 5);
    assert_eq!(saved["editable"], false);
    assert_eq!(saved["fresh"], false);

    app.db(|db| { db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?; Ok(()) }).await.unwrap();
    app.notify();
    for _ in catalogs {
        assert!(next(&mut socket).await.1.is_null());
    }
    assert_eq!(read("town-buy").await.0, 404);
    server.abort();
}
