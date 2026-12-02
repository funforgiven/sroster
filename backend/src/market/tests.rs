use super::*;
use crate::{router, tests::fixture};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::Request,
};
use chrono::Utc;
use futures_util::{SinkExt, StreamExt};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{Error as SocketError, Message, client::IntoClientRequest},
};
use tower::ServiceExt;

const STALL: &str = "/api/characters/1/stall";
const MARKET: &str = "/api/public/market";

struct MarketTest {
    _temp: tempfile::TempDir,
    app: App,
    api: Router,
    owner: String,
    friend: String,
    publisher: String,
    at: i64,
}

impl MarketTest {
    async fn new() -> Self {
        let (temp, app, friend) = fixture().await;
        let owner = auth::random();
        let publisher = format!("sroster_{}", auth::random());
        let owner_hash = auth::digest(&owner);
        let publisher_hash = auth::digest(&publisher);
        let at = Utc::now().timestamp();
        app.db(move |db| {
            db.execute(
                "UPDATE sroster_installation SET credential_digest=?1 WHERE id=1",
                [publisher_hash],
            )?;
            db.execute(
                "UPDATE sroster_character SET reported_at=?1 WHERE id=1",
                [at],
            )?;
            db.execute(
                "INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)",
                [owner_hash],
            )?;
            Ok(())
        })
        .await
        .unwrap();
        Self {
            _temp: temp,
            api: router(app.clone()),
            app,
            owner,
            friend,
            publisher,
            at,
        }
    }

    async fn send(&self, req: Request<Body>) -> (StatusCode, Value) {
        let resp = self.api.clone().oneshot(req).await.unwrap();
        let status = resp.status();
        let bytes = to_bytes(resp.into_body(), 1_000_000).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }
    async fn get(&self, uri: &str, session: &str) -> (StatusCode, Value) {
        self.send(
            Request::get(uri)
                .header("cookie", format!("sroster_session={session}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
    }
    async fn consent(&self, session: &str, csrf: &str, revision: i64, enabled: bool) -> StatusCode {
        self.send(
            Request::put(STALL)
                .header("cookie", format!("sroster_session={session}"))
                .header("content-type", "application/json")
                .header("x-csrf-token", csrf)
                .body(Body::from(
                    json!({ "revision":revision, "enabled":enabled }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .0
    }
    async fn report(&self, frame: &Value, credential: &str) -> StatusCode {
        self.send(
            Request::post("/v1/stall")
                .header("authorization", format!("Bearer {credential}"))
                .header("content-type", "application/json")
                .body(Body::from(frame.to_string()))
                .unwrap(),
        )
        .await
        .0
    }
    async fn native(&self, offset: i64, session: &str, stock: Value) -> StatusCode {
        self.native_with_details(offset, session, stock, None).await
    }
    async fn native_with_details(&self, offset: i64, session: &str, stock: Value, details: Option<Value>) -> StatusCode {
        let mut report = json!({
            "server":"Legion","name":"Blade","at":self.at+offset,"version":1,"level":114,
            "game_account_id":17,"game_session":session,"stall_stock":stock,
        });
        if let Some(details) = details {
            report["stall_item_details"] = details;
        }
        self.send(
            Request::post("/v1/report")
                .header("authorization", format!("Bearer {}", self.publisher))
                .header("content-type", "application/json")
                .body(Body::from(report.to_string()))
                .unwrap(),
        ).await.0
    }
    fn frame(&self, items: Value) -> Value {
        json!({ "server":"Legion", "name":"Blade", "at":self.at, "open":true, "items":items })
    }
    async fn sql(&self, sql: &'static str) {
        self.app
            .db(move |db| {
                db.execute_batch(sql)?;
                Ok(())
            })
            .await
            .unwrap();
    }
}

fn item(slot: u16, name: &str, category: &str, price: i64) -> Value {
    json!({ "slot":slot,"name":name,"category":category,"quantity":7,"unit_gold":price })
}

async fn market_frame(socket: &mut WebSocketStream<MaybeTlsStream<TcpStream>>, seconds: u64) -> Value {
    let message = tokio::time::timeout(Duration::from_secs(seconds), socket.next())
        .await.unwrap().unwrap().unwrap();
    serde_json::from_str(message.to_text().unwrap()).unwrap()
}

async fn private_stall_frame(socket: &mut WebSocketStream<MaybeTlsStream<TcpStream>>) -> Value {
    tokio::time::timeout(Duration::from_secs(3), async {
        while let Some(message) = socket.next().await {
            if let Message::Text(text) = message.unwrap() {
                let frame: Value = serde_json::from_str(text.as_str()).unwrap();
                if frame["type"] == "view" {
                    assert_eq!(frame["view"], json!({"topic":"stall_stock","character":1}));
                    return frame["data"].clone();
                }
            }
        }
        panic!("Stall subscription closed");
    }).await.unwrap()
}

#[tokio::test]
async fn public_market_icons_require_a_current_matched_listing_and_public_art() {
    use sha2::{Digest, Sha256};
    use resvg::tiny_skia::{Color, Pixmap};

    let mut t = MarketTest::new().await;
    let art_dir = tempfile::tempdir().unwrap();
    let mut picture = Pixmap::new(2, 2).unwrap();
    picture.fill(Color::from_rgba8(86, 130, 153, 255));
    let png = picture.encode_png().unwrap();
    let key = format!("{:x}", Sha256::digest(&png));
    std::fs::write(art_dir.path().join(format!("{key}.png")), &png).unwrap();
    let install_art = |t: &mut MarketTest, public| {
        let manifest = json!({"version":1,"sets":[{"server":"Legion","public":public,"items":[
            {"model":731,"name":"Native blade","code":"ITEM_TEST_BLADE","file":key}
        ]}]});
        std::fs::write(art_dir.path().join("manifest.json"), manifest.to_string()).unwrap();
        t.app.item_art = Some(art::Art::load(art_dir.path()).unwrap().into());
        t.api = router(t.app.clone());
    };
    let session = "a".repeat(32);
    let stock = json!({"open":true,"items":[
        {"slot":0,"model":731,"name":"Native blade","quantity":1,"total_gold":100,"tid1":1,"tid2":6},
        {"slot":1,"model":732,"name":"Native blade","quantity":1,"total_gold":150,"tid1":1,"tid2":6},
        {"slot":2,"model":731,"name":"Other blade","quantity":1,"total_gold":200,"tid1":1,"tid2":6}
    ]});
    let details = json!([{"slot":0,"model":731,"plus":4,"durability":90,"code":"ITEM_TEST_BLADE"}]);
    assert_eq!(t.native_with_details(1, &session, stock, Some(details)).await, 204);
    let image_path = format!("{MARKET}/icons/{key}?server=Legion&name=Native%20blade");
    install_art(&mut t, true);
    assert_eq!(t.get(&image_path, "").await.0, 404);
    assert_eq!(t.consent(&t.owner, "fixture-csrf", 0, true).await, 204);
    install_art(&mut t, false);
    assert_eq!(t.get(&image_path, "").await.0, 404);
    assert!(t.get(MARKET, "").await.1["listings"][0].get("icon").is_none());

    install_art(&mut t, true);
    let listed = t.get(MARKET, "").await.1;
    let listing_key = listed["listings"][0]["listing_key"].as_str().unwrap();
    assert_eq!(listing_key.len(), 43);
    assert_eq!(listed["listings"][0], json!({"seller":"Blade","name":"Native blade","category":"weapons",
        "quantity":1,"total_gold":"100","unit_gold":100,"icon":key,"listing_key":listing_key}));
    assert!(listed["listings"][1].get("icon").is_none());
    assert!(listed["listings"][2].get("icon").is_none());
    for (server, name) in [("Another", "Native%20blade"), ("Legion", "Other%20blade")] {
        let wrong = format!("{MARKET}/icons/{key}?server={server}&name={name}");
        assert_eq!(t.get(&wrong, "").await.0, 404);
    }
    let icon = t.api.clone().oneshot(Request::get(image_path.as_str()).body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(icon.status(), 200);
    assert_eq!(icon.headers()["content-type"], "image/png");
    assert_eq!(icon.headers()["cache-control"], "no-store");
    assert_eq!(to_bytes(icon.into_body(), 65536).await.unwrap().as_ref(), png.as_slice());

    assert_eq!(t.consent(&t.owner, "fixture-csrf", 1, false).await, 204);
    assert_eq!(t.get(MARKET, "").await.1["listings"], json!([]));
    assert_eq!(t.get(&image_path, "").await.0, 404);
    assert_eq!(t.consent(&t.owner, "fixture-csrf", 2, true).await, 204);
    t.sql("UPDATE character_stalls SET received=unixepoch()-91").await;
    assert_eq!(t.get(&image_path, "").await.0, 404);
}

#[tokio::test]
async fn native_stock_changes_reach_private_and_public_views_before_the_next_report() {
    let t = MarketTest::new().await;
    let session = "a".repeat(32);
    let other = "b".repeat(32);
    let stock = |price| json!({"open":true,"items":[{
        "slot":2,"model":731,"name":"Native blade","quantity":3,"total_gold":price,"tid1":1,"tid2":6
    }]});
    let post = async |path: &str, payload: Value| t.send(Request::post(path)
        .header("authorization", format!("Bearer {}", t.publisher)).header("content-type", "application/json")
        .body(Body::from(payload.to_string())).unwrap()).await.0;
    let report = |offset: i64, revision, stock: Value, enabled| json!({
        "server":"Legion","name":"Blade","at":t.at+offset,"version":1,"level":114,"game_account_id":17,
        "game_session":session,"stall_stock_observation":enabled,"stall_stock_revision":revision,"stall_stock":stock
    });
    let upload = |offset: i64, game_session: &str, revision, stock: Value| json!({
        "server":"Legion","name":"Blade","at":t.at+offset,"game_session":game_session,"revision":revision,"stock":stock
    });
    let path = "/v1/telemetry/stall";
    assert_eq!(post("/v1/report", report(1, 0, Value::Null, true)).await, 204);
    assert_eq!(t.consent(&t.owner, "fixture-csrf", 0, true).await, 204);

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let api = t.api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, api).await.unwrap() });
    let connect = async |path: &str, viewer: Option<&str>| {
        let mut request = format!("ws://{address}{path}").into_client_request().unwrap();
        request.headers_mut().insert("origin", t.app.origin.parse().unwrap());
        if let Some(viewer) = viewer {
            request.headers_mut().insert("cookie", format!("sroster_session={viewer}").parse().unwrap());
        }
        connect_async(request).await.unwrap().0
    };
    let mut private = connect("/api/live", Some(&t.friend)).await;
    private.send(Message::Text(json!({"type":"subscribe","views":[
        {"topic":"stall_stock","character":1}
    ]}).to_string().into())).await.unwrap();
    assert_eq!(private_stall_frame(&mut private).await, json!({"latest":null,"items":[],"publication":null}));
    let mut public = connect("/api/public/market/live?server=Legion", None).await;
    assert_eq!(market_frame(&mut public, 2).await["listings"], json!([]));
    let mut items = connect("/api/items/live?source=stall&q=blade", Some(&t.friend)).await;
    assert_eq!(market_frame(&mut items, 2).await["items"], json!([]));

    assert_eq!(post(path, upload(1, &other, 2, stock(100))).await, 409);
    assert_eq!(post(path, upload(1, &session, 2, stock(100))).await, 204);
    let listed = private_stall_frame(&mut private).await;
    assert_eq!(listed, t.get(STALL, &t.friend).await.1);
    assert_eq!(listed["latest"]["at"], t.at + 1);
    assert_eq!(listed["items"][0]["total_gold"], "100");
    assert_eq!(listed["items"][0]["slot"], 2);
    assert_eq!(listed["publication"], Value::Null);
    let advertised = market_frame(&mut public, 2).await;
    assert_eq!(advertised["listings"][0]["total_gold"], "100");
    assert!(advertised["listings"][0].get("slot").is_none());
    assert_eq!(market_frame(&mut items, 2).await["items"][0]["item"], listed["items"][0]);

    assert_eq!(post(path, upload(1, &session, 3, stock(121))).await, 204);
    assert_eq!(private_stall_frame(&mut private).await["items"][0]["total_gold"], "121");
    assert_eq!(market_frame(&mut public, 2).await["listings"][0]["total_gold"], "121");
    assert_eq!(market_frame(&mut items, 2).await["items"][0]["item"]["total_gold"], "121");
    let empty = json!({"open":true,"items":[]});
    assert_eq!(post(path, upload(1, &session, 4, empty.clone())).await, 204);
    let sold = private_stall_frame(&mut private).await;
    assert_eq!(sold["latest"]["open"], true);
    assert_eq!(sold["items"], json!([]));
    let advertised_empty = market_frame(&mut public, 2).await;
    assert_eq!(advertised_empty["servers"], json!(["Legion"]));
    assert_eq!(advertised_empty["listings"], json!([]));
    assert_eq!(market_frame(&mut items, 2).await["items"], json!([]));

    assert_eq!(post("/v1/report", report(2, 3, stock(121), true)).await, 204);
    let rebased = private_stall_frame(&mut private).await;
    assert_eq!(rebased["latest"]["at"], t.at + 2);
    assert_eq!(rebased["items"], json!([]));
    assert_eq!(post(path, upload(1, &session, 5, Value::Null)).await, 409);
    assert_eq!(post(path, upload(2, &session, 5, Value::Null)).await, 204);
    assert_eq!(private_stall_frame(&mut private).await["latest"], Value::Null);
    assert_eq!(market_frame(&mut public, 2).await["servers"], json!([]));
    assert_eq!(post(path, upload(2, &session, 5, stock(99))).await, 204);
    assert_eq!(post("/v1/report", report(3, 4, empty, true)).await, 204);
    assert_eq!(t.get(STALL, &t.friend).await.1["latest"], Value::Null);
    assert_eq!(t.get(MARKET, "").await.1["listings"], json!([]));

    let closed = json!({"open":false,"items":[]});
    assert_eq!(post(path, upload(3, &session, 6, closed)).await, 204);
    assert_eq!(private_stall_frame(&mut private).await["latest"]["open"], false);
    assert_eq!(post("/v1/report", report(4, 0, Value::Null, false)).await, 204);
    assert_eq!(private_stall_frame(&mut private).await["latest"], Value::Null);
    assert_eq!(post(path, upload(4, &session, 7, stock(100))).await, 409);

    t.sql("DELETE FROM sroster_friendgrant WHERE grantee_id=2").await;
    t.app.notify();
    assert!(private_stall_frame(&mut private).await.is_null());
    server.abort();
}

#[tokio::test]
async fn disconnect_withdraws_current_stall_stock_and_a_new_login_requires_its_own_observation() {
    let t = MarketTest::new().await;
    let first = "a".repeat(32);
    let second = "b".repeat(32);
    let third = "c".repeat(32);
    let post = async |path: &str, payload: Value| t.send(Request::post(path)
        .header("authorization", format!("Bearer {}", t.publisher)).header("content-type", "application/json")
        .body(Body::from(payload.to_string())).unwrap()).await.0;
    let stock = |name: &str| json!({"open":true,"items":[{
        "slot":2,"model":731,"name":name,"quantity":3,"total_gold":100,"tid1":1,"tid2":6
    }]});
    let report = |offset, session: &str, revision, stock: Value| json!({
        "server":"Legion","name":"Blade","at":t.at+offset,"version":1,"level":114,"game_account_id":17,
        "game_session":session,"stall_stock_observation":true,"stall_stock_revision":revision,"stall_stock":stock
    });
    let upload = |offset, session: &str, revision, stock: Value| json!({
        "server":"Legion","name":"Blade","at":t.at+offset,"game_session":session,"revision":revision,"stock":stock
    });
    let disconnect = |offset, session: &str| json!({"server":"Legion","name":"Blade","at":t.at+offset,"events":[{
        "id":uuid::Uuid::new_v4(),"kind":"game_disconnect","at":t.at+3,"disconnect_session":session
    }]});
    let old_stock = stock("Original blade");
    assert_eq!(post("/v1/report", report(1, &first, 1, old_stock.clone())).await, 204);
    assert_eq!(t.consent(&t.owner, "fixture-csrf", 0, true).await, 204);

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let api = t.api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, api).await.unwrap() });
    let connect = async |path: &str, viewer: Option<&str>| {
        let mut request = format!("ws://{address}{path}").into_client_request().unwrap();
        request.headers_mut().insert("origin", t.app.origin.parse().unwrap());
        if let Some(viewer) = viewer {
            request.headers_mut().insert("cookie", format!("sroster_session={viewer}").parse().unwrap());
        }
        connect_async(request).await.unwrap().0
    };
    let mut private = connect("/api/live", Some(&t.friend)).await;
    private.send(Message::Text(json!({"type":"subscribe","views":[{"topic":"stall_stock","character":1}]})
        .to_string().into())).await.unwrap();
    assert_eq!(private_stall_frame(&mut private).await["items"][0]["name"], "Original blade");
    let mut public = connect("/api/public/market/live?server=Legion", None).await;
    assert_eq!(market_frame(&mut public, 2).await["listed_count"], 1);
    let mut items = connect("/api/items/live?source=stall", Some(&t.friend)).await;
    assert_eq!(market_frame(&mut items, 2).await["items"][0]["item"]["name"], "Original blade");
    let card = "/api/characters/1/cards/stall/2";
    assert_eq!(t.get(card, &t.friend).await.0, 200);

    assert_eq!(post("/v1/events", disconnect(1, &first)).await, 204);
    let closed = private_stall_frame(&mut private).await;
    assert_eq!(closed["latest"], json!({"at":t.at+1,"open":false,"fresh":true}));
    assert_eq!(closed["items"], json!([]));
    assert_eq!(closed, t.get(STALL, &t.friend).await.1);
    let market = market_frame(&mut public, 2).await;
    assert_eq!(market["servers"], json!([]));
    assert_eq!(market["listed_count"], 0);
    assert_eq!(market, t.get("/api/public/market?server=Legion", "").await.1);
    assert_eq!(market_frame(&mut items, 2).await["items"], json!([]));
    assert_eq!(t.get(card, &t.friend).await.0, 404);

    assert_eq!(post("/v1/report", report(2, &first, 2, old_stock.clone())).await, 204);
    assert_eq!(post("/v1/telemetry/stall", upload(2, &first, 3, old_stock)).await, 409);
    let legacy = |offset| json!({"server":"Legion","name":"Blade","at":t.at+offset,"open":true,
        "items":[item(3, "Legacy stock", "other", 20)]});
    assert_eq!(post("/v1/stall", legacy(2)).await, 409);
    assert_eq!(t.get(STALL, &t.friend).await.1, closed);
    assert_eq!(t.get(STALL, &t.owner).await.1["publication"], json!({"revision":1,"enabled":true}));

    assert_eq!(post("/v1/report", report(4, &second, 0, Value::Null)).await, 204);
    assert_eq!(t.get(MARKET, "").await.1["listings"], json!([]));
    assert_eq!(post("/v1/stall", legacy(4)).await, 204);
    assert_eq!(t.get(MARKET, "").await.1["listings"][0]["name"], "Legacy stock");
    assert_eq!(post("/v1/report", report(5, &third, 0, Value::Null)).await, 204);
    assert_eq!(t.get(MARKET, "").await.1["listings"], json!([]));
    assert_eq!(post("/v1/telemetry/stall", upload(5, &third, 1, stock("New blade"))).await, 204);
    assert_eq!(post("/v1/events", disconnect(5, &first)).await, 204);
    assert_eq!(t.get(MARKET, "").await.1["listings"][0]["name"], "New blade");
    server.abort();
}

#[tokio::test]
async fn public_market_stream_updates_filtered_pages_and_withdraws_stock() {
    let t = MarketTest::new().await;
    let session = "a".repeat(32);
    let native = |price| json!({"open":true,"items":[
        {"slot":0,"name":"Iron blade","model":731,"quantity":3,"total_gold":price,"tid1":1,"tid2":6},
        {"slot":1,"name":"Iron shield","model":732,"quantity":1,"total_gold":70,"tid1":1,"tid2":4},
        {"slot":2,"name":"Iron blade","model":731,"quantity":3,"total_gold":90,"tid1":1,"tid2":6},
    ]});
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let api = t.api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, api).await.unwrap() });
    let connect = async |query: &str, origin: &str| {
        let mut request = format!("ws://{address}{MARKET}/live?{query}").into_client_request().unwrap();
        request.headers_mut().insert("origin", origin.parse().unwrap());
        connect_async(request).await
    };
    let filter = "server=Legion&q=IRON&category=weapons&sort=dearest";
    assert!(matches!(connect(filter, "https://another.invalid").await,
        Err(SocketError::Http(response)) if response.status() == StatusCode::FORBIDDEN));
    assert!(matches!(connect("sort=unknown", &t.app.origin).await,
        Err(SocketError::Http(response)) if response.status() == StatusCode::BAD_REQUEST));
    let (mut socket, _) = connect(filter, &t.app.origin).await.unwrap();
    let (mut later_page, _) = connect(&format!("{filter}&offset=50"), &t.app.origin).await.unwrap();
    let empty = market_frame(&mut socket, 2).await;
    assert_eq!(empty, json!({"servers":[],"server":"Legion","listings":[],"next":null,
        "previous_offset":null,"listed_count":0,"matching_count":0}));
    let mut later_empty = empty.clone();
    later_empty["previous_offset"] = json!(0);
    assert_eq!(market_frame(&mut later_page, 2).await, later_empty);

    assert_eq!(t.native(1, &session, native(100)).await, 204);
    assert!(tokio::time::timeout(Duration::from_millis(150), socket.next()).await.is_err());
    assert_eq!(t.consent(&t.owner, "fixture-csrf", 0, true).await, 204);
    let listed = market_frame(&mut socket, 2).await;
    assert_eq!(listed, t.get(&format!("{MARKET}?{filter}"), "").await.1);
    let first_key = listed["listings"][0]["listing_key"].as_str().unwrap();
    let second_key = listed["listings"][1]["listing_key"].as_str().unwrap();
    assert_ne!(first_key, second_key);
    assert_eq!(listed["listings"][0], json!({"seller":"Blade","name":"Iron blade","category":"weapons",
        "quantity":3,"total_gold":"100","unit_gold":null,"listing_key":first_key}));
    let page = market_frame(&mut later_page, 2).await;
    assert_eq!(page["listed_count"], 3);
    assert_eq!(page["matching_count"], 2);
    assert_eq!(page["previous_offset"], 0);
    assert_eq!(page["listings"], empty["listings"]);

    assert_eq!(t.native(2, &session, native(80)).await, 204);
    let reordered = market_frame(&mut socket, 2).await;
    assert_eq!(reordered, t.get(&format!("{MARKET}?{filter}"), "").await.1);
    assert_eq!(reordered["listings"][0]["listing_key"], second_key);
    assert_eq!(reordered["listings"][1]["listing_key"], first_key);
    assert_eq!(reordered["listings"][1]["total_gold"], "80");

    let mut replaced_stock = native(80);
    replaced_stock["items"][0]["model"] = json!(733);
    assert_eq!(t.native(3, &session, replaced_stock).await, 204);
    let replaced = market_frame(&mut socket, 2).await;
    assert_eq!(replaced["listings"][0]["listing_key"], second_key);
    assert_ne!(replaced["listings"][1]["listing_key"], first_key);

    assert_eq!(t.native(4, &session, json!({"open":false,"items":[]})).await, 204);
    assert_eq!(market_frame(&mut socket, 2).await, empty);
    assert_eq!(market_frame(&mut later_page, 2).await, later_empty);

    assert_eq!(t.native(5, &session, native(100)).await, 204);
    assert_eq!(market_frame(&mut socket, 2).await, listed);
    let next_session = "b".repeat(32);
    assert_eq!(t.native(6, &next_session, native(100)).await, 204);
    let relogged = market_frame(&mut socket, 2).await;
    assert_ne!(relogged["listings"][0]["listing_key"], first_key);
    assert_ne!(relogged["listings"][1]["listing_key"], second_key);
    assert_eq!(t.consent(&t.owner, "fixture-csrf", 1, false).await, 204);
    assert_eq!(market_frame(&mut socket, 2).await, empty);
    assert_eq!(t.consent(&t.owner, "fixture-csrf", 2, true).await, 204);
    let republished = market_frame(&mut socket, 2).await;
    assert_ne!(republished["listings"][0]["listing_key"], relogged["listings"][0]["listing_key"]);
    assert_eq!(republished, t.get(&format!("{MARKET}?{filter}"), "").await.1);
    t.sql("UPDATE character_stalls SET at=unixepoch()-87 WHERE character=1").await;
    t.app.notify();
    // No new report arrives at expiration. The next frame clears both the stock and server directory.
    assert_eq!(market_frame(&mut socket, 6).await, empty);

    assert_eq!(t.native(7, &next_session, Value::Null).await, 204);
    let legacy = json!({"server":"Legion","name":"Blade","at":t.at+7,"open":true,
        "items":[item(0,"Iron sword","weapons",100)]});
    assert_eq!(t.report(&legacy, &t.publisher).await, 204);
    assert_eq!(market_frame(&mut socket, 2).await["listings"][0]["name"], "Iron sword");
    let revocation = Request::post("/api/installations/1/revoke")
        .header("cookie", format!("sroster_session={}", t.owner))
        .header("x-csrf-token", "fixture-csrf")
        .body(Body::empty()).unwrap();
    assert_eq!(t.send(revocation).await.0, 204);
    assert_eq!(market_frame(&mut socket, 2).await, empty);
    socket.send(Message::Text(r#"{"type":"heartbeat"}"#.into())).await.unwrap();
    assert_eq!(market_frame(&mut socket, 2).await, json!({"type":"heartbeat"}));
    server.abort();
}

#[tokio::test]
async fn public_market_pages_point_to_the_remaining_filtered_stock_after_withdrawal() {
    let t = MarketTest::new().await;
    let mut listings: Vec<_> = (0..121)
        .map(|slot| item(slot, &format!("Iron {slot:03}"), "weapons", i64::from(slot)))
        .collect();
    listings.push(item(180, "Iron shield", "shields", 500));
    assert_eq!(t.report(&t.frame(json!(listings)), &t.publisher).await, 204);
    assert_eq!(t.consent(&t.owner, "fixture-csrf", 0, true).await, 204);

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let api = t.api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, api).await.unwrap() });
    let filter = "server=Legion&q=IRON&category=weapons&sort=dearest";
    let third_path = format!("{MARKET}?{filter}&offset=100");
    let mut request = format!("ws://{address}{MARKET}/live?{filter}&offset=100").into_client_request().unwrap();
    request.headers_mut().insert("origin", t.app.origin.parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    let initial = market_frame(&mut socket, 2).await;
    assert_eq!(initial["listings"].as_array().unwrap().len(), 21);
    assert_eq!(initial["previous_offset"], 50);
    assert_eq!(initial, t.get(&third_path, "").await.1);

    t.sql("DELETE FROM stall_items WHERE character=1 AND category='weapons' AND slot>=67").await;
    let _ = t.app.view_changes.send(Change::StallStock(1));
    let reduced = market_frame(&mut socket, 2).await;
    assert_eq!(reduced["listings"], json!([]));
    assert_eq!(reduced["listed_count"], 68);
    assert_eq!(reduced["matching_count"], 67);
    assert_eq!(reduced["previous_offset"], 50);
    assert_eq!(reduced, t.get(&third_path, "").await.1);
    let remaining = t.get(&format!("{MARKET}?{filter}&offset={}", reduced["previous_offset"]), "").await.1;
    assert_eq!(remaining["listings"].as_array().unwrap().len(), 17);
    assert_eq!(remaining["listings"][0]["name"], "Iron 016");
    assert!(remaining["next"].is_null());

    t.sql("DELETE FROM stall_items WHERE character=1 AND category='weapons' AND slot>=50").await;
    let _ = t.app.view_changes.send(Change::StallStock(1));
    let boundary = market_frame(&mut socket, 2).await;
    assert_eq!(boundary["previous_offset"], 0);
    assert_eq!(boundary["matching_count"], 50);
    assert_eq!(t.consent(&t.owner, "fixture-csrf", 1, false).await, 204);
    let withdrawn = market_frame(&mut socket, 2).await;
    assert_eq!(withdrawn["matching_count"], 0);
    assert_eq!(withdrawn["previous_offset"], 0);
    assert_eq!(withdrawn, t.get(&third_path, "").await.1);
    server.abort();
}

#[tokio::test]
async fn native_stock_preserves_exact_stack_prices_and_withdraws_without_losing_consent() {
    let t = MarketTest::new().await;
    let session = "a".repeat(32);
    let native = |slot, name: &str, quantity, total_gold: i64, tid2| json!({
        "slot":slot,"name":name,"model":731u32 + u32::from(slot),"quantity":quantity,
        "total_gold":total_gold,"tid1":1,"tid2":tid2
    });
    let stock = json!({"open":true,"items":[
        native(1u8,"Third",3,101,6), native(2,"Second",3,100,4),
        native(3,"First",2,66,5), native(4,"Large exact price",1,9_007_199_254_740_993,2),
    ]});
    assert_eq!(t.native(1, &session, stock.clone()).await, 204);
    let details = t.get(STALL, &t.friend).await.1;
    assert_eq!(details["latest"]["open"], true);
    assert_eq!(details["items"][0], json!({
        "slot":1,"name":"Third","category":"weapons","model":732,"quantity":3,
        "total_gold":"101","unit_gold":null
    }));
    let search = t.get("/api/items?source=stall&q=third", &t.friend).await.1;
    assert_eq!(search["items"][0]["item"], details["items"][0]);
    assert_eq!(t.get(MARKET, "").await.1["listings"], json!([]));
    assert_eq!(t.consent(&t.owner, "fixture-csrf", 0, true).await, 204);
    let sorted = t.get(MARKET, "").await.1;
    let listings = sorted["listings"].as_array().unwrap();
    assert_eq!(listings.iter().map(|i| i["name"].as_str().unwrap()).collect::<Vec<_>>(),
        ["First", "Second", "Third", "Large exact price"]);
    assert_eq!(listings[0]["unit_gold"], 33);
    assert_eq!(listings[1]["unit_gold"], Value::Null);
    assert_eq!(listings[3]["total_gold"], "9007199254740993");
    assert!(listings.iter().all(|i| i.get("model").is_none() && i.get("slot").is_none()));
    let shields = t.get("/api/public/market?category=shields", "").await.1;
    assert_eq!(shields["matching_count"], 1);
    assert_eq!(shields["listings"][0]["name"], "Second");
    let descending = t.get("/api/public/market?sort=dearest", "").await.1;
    assert_eq!(descending["listings"][0]["name"], "Large exact price");
    assert_eq!(descending["listings"][1]["name"], "Third");

    let closed = json!({"open":false,"items":[]});
    assert_eq!(t.native(2, &session, closed.clone()).await, 204);
    assert_eq!(t.native(2, &session, stock.clone()).await, 204);
    assert_eq!(t.get(STALL, &t.owner).await.1["latest"]["open"], false);
    assert_eq!(t.get(MARKET, "").await.1["listings"], json!([]));
    assert_eq!(t.native(3, &session, stock.clone()).await, 204);
    assert_eq!(t.get(MARKET, "").await.1["listed_count"], 4);
    assert_eq!(t.native(4, &"b".repeat(32), Value::Null).await, 204);
    let unknown = t.get(STALL, &t.owner).await.1;
    assert_eq!(unknown["latest"], Value::Null);
    assert_eq!(unknown["items"], json!([]));
    assert_eq!(unknown["publication"], json!({"revision":1,"enabled":true}));
    assert_eq!(t.get(MARKET, "").await.1["listings"], json!([]));
    assert_eq!(t.native(5, "", stock).await, 204);
    assert_eq!(t.get(STALL, &t.owner).await.1["latest"], Value::Null);

    // Reestablish an active login before recording the legacy quote. A login
    // boundary closes all direct stock, regardless of its publication source.
    assert_eq!(t.native(6, &session, Value::Null).await, 204);
    let legacy = json!({"server":"Legion","name":"Blade","at":t.at+6,
        "open":true,"items":[item(1,"Legacy quote","other",100)]});
    assert_eq!(t.report(&legacy, &t.publisher).await, 204);
    assert_eq!(t.native(7, &session, Value::Null).await, 204);
    assert_eq!(t.get(STALL, &t.owner).await.1["items"], legacy["items"]);
}

#[tokio::test]
async fn native_stall_item_details_follow_private_slot_identity() {
    let t = MarketTest::new().await;
    let session = "a".repeat(32);
    let card = "/api/characters/1/cards/stall/2";
    let stock = json!({"open":true,"items":[
        {"slot":2,"model":731,"name":"Listed blade","tid1":1,"tid2":6,"quantity":1,"total_gold":100},
        {"slot":3,"model":731,"name":"Listed blade","tid1":1,"tid2":6,"quantity":1,"total_gold":120},
    ]});
    let details = |slot, model, label: &str| json!({"slot":slot,"model":model,"plus":7,"durability":83,
        "code":"ITEM_NATIVE_BLADE","facts":{"rare":true,"level":90},
        "roll_source":{"family":6,"variance":31u64 << 30,"blue_options":1,"blue_attributes":[{"id":321,"label":label}]}});
    assert_eq!(t.native_with_details(1, &session, stock.clone(), Some(json!([
        details(2,731,"Strength 4 Increase"), details(3,731,"Strength 6 Increase")
    ]))).await, 204);

    let items = t.get(STALL, &t.friend).await.1["items"].clone();
    assert_eq!(items[0]["plus"], 7);
    assert_eq!(items[0]["durability"], 83);
    assert_eq!(items[0]["facts"]["rare"], true);
    assert_eq!(items[0]["stat_rolls"]["critical"], 100);
    assert_eq!(items[0]["blue_options"], 1);
    assert_eq!(items[0]["blue_attributes"][0]["label"], "Strength 4 Increase");
    assert_eq!(items[1]["blue_attributes"][0]["label"], "Strength 6 Increase");
    assert!(items[0].get("roll_source").is_none());
    assert_eq!(t.get("/api/items?source=stall", &t.friend).await.1["items"][0]["item"], items[0]);
    let (status, first_card) = t.get(card, &t.friend).await;
    assert_eq!(status, 200);
    assert_eq!(first_card["item"]["blue_attributes"], items[0]["blue_attributes"]);
    assert_eq!(t.consent(&t.owner, "fixture-csrf", 0, true).await, 204);
    let public = t.get(MARKET, "").await.1;
    let listings = public["listings"].as_array().unwrap();
    assert_eq!(listings.len(), 2);
    for field in ["model", "code", "plus", "durability", "facts", "blue_options", "blue_attributes", "stat_rolls", "roll_source"] {
        assert!(listings.iter().all(|listing| listing.get(field).is_none()));
    }

    assert_eq!(t.native_with_details(2, &session, stock.clone(), Some(json!([
        details(2,731,"Strength 9 Increase"), details(3,999,"Wrong item")
    ]))).await, 204);
    let second_card = t.get(card, &t.friend).await.1;
    assert_eq!(second_card["item"]["blue_attributes"][0]["label"], "Strength 9 Increase");
    assert_ne!(second_card["fingerprint"], first_card["fingerprint"]);
    let stale_picture = format!("{card}/picture?theme=dark&show_name=false&expected={}",
        first_card["fingerprint"].as_str().unwrap());
    assert_eq!(t.get(&stale_picture, &t.friend).await.0, 409);
    assert!(t.get(STALL, &t.friend).await.1["items"][1].get("plus").is_none());
    assert_eq!(t.native_with_details(3, &session, stock.clone(), Some(json!([
        details(2,731,"Duplicate slot"), details(2,731,"Another duplicate")
    ]))).await, 204);
    assert!(t.get(STALL, &t.friend).await.1["items"][0].get("blue_options").is_none());
    assert_eq!(t.native(4, &session, stock).await, 204);
    assert!(t.get(STALL, &t.friend).await.1["items"][0].get("plus").is_none());
    t.sql("DELETE FROM sroster_friendgrant WHERE grantee_id=2").await;
    assert_eq!(t.get(card, &t.friend).await.0, 404);
    assert_eq!(t.get(MARKET, "").await.1["listed_count"], 2);
}

#[tokio::test]
async fn spirit_listings_keep_blue_attributes_without_a_durability_value() {
    let t = MarketTest::new().await;
    let session = "a".repeat(32);
    let stock = json!({"open":true,"items":[
        {"slot":0,"model":94,"name":"Listed spirit","tid1":1,"tid2":14,"quantity":1,"total_gold":100},
    ]});
    let detail = json!({"slot":0,"model":94,"plus":2,"roll_source":{"family":14,"blue_options":1,
        "blue_attributes":[{"id":321,"label":"Strength 3 Increase"}]}});
    let mut old_detail = detail.clone();
    old_detail["durability"] = json!(0x80000064u32);
    for (at, detail) in [(1, old_detail), (2, detail)] {
        assert_eq!(t.native_with_details(at, &session, stock.clone(), Some(json!([detail]))).await, 204);
        let items = t.get(STALL, &t.friend).await.1;
        let spirit = &items["items"][0];
        assert_eq!(spirit["plus"], 2);
        assert_eq!(spirit["blue_attributes"][0]["label"], "Strength 3 Increase");
        assert!(spirit.get("durability").is_none());
    }
}

#[tokio::test]
async fn stall_privacy_consent_and_scope_follow_the_current_character() {
    let t = MarketTest::new().await;
    let stock = t.frame(json!([item(3, "Épée", "weapons", 75)]));
    assert_eq!(t.report(&stock, &t.publisher).await, 204);
    assert_eq!(t.report(&t.frame(json!([])), &t.publisher).await, 204);
    let (status, private) = t.get(STALL, &t.owner).await;
    assert_eq!(status, 200);
    assert_eq!(private["items"], stock["items"]);
    assert_eq!(private["latest"]["fresh"], true);
    assert_eq!(
        private["publication"],
        json!({"revision":0,"enabled":false})
    );
    assert_eq!(t.get(STALL, &t.friend).await.1["publication"], Value::Null);
    assert_eq!(t.get(STALL, "").await.0, 401);
    assert_eq!(
        t.get(MARKET, "").await.1,
        json!({"servers":[],"server":null,"listings":[],"next":null,"previous_offset":null,"listed_count":0,"matching_count":0})
    );
    assert_eq!(t.consent(&t.friend, "fixture-csrf", 0, true).await, 404);
    t.sql("UPDATE sroster_friendgrant SET access='play'").await;
    assert_eq!(t.consent(&t.friend, "fixture-csrf", 0, true).await, 404);
    assert_eq!(t.consent(&t.owner, "bad", 0, true).await, 403);
    assert_eq!(t.consent(&t.owner, "fixture-csrf", 0, true).await, 204);
    assert_eq!(t.consent(&t.owner, "fixture-csrf", 0, false).await, 409);
    let (status, result) = t.get("/api/public/market?q=%C3%A9P%C3%89", "").await;
    assert_eq!(status, 200);
    let listing_key = result["listings"][0]["listing_key"].as_str().unwrap();
    assert_eq!(
        result,
        json!({"server":"Legion","servers":["Legion"],"next":null,"previous_offset":null,"listed_count":1,"matching_count":1,"listings":[{
        "name":"Épée","category":"weapons","quantity":7,"unit_gold":75,"seller":"Blade","listing_key":listing_key}]})
    );
    t.sql("DELETE FROM sroster_friendgrant").await;
    assert_eq!(t.get(STALL, &t.friend).await.0, 404);
    assert_eq!(t.consent(&t.owner, "fixture-csrf", 1, false).await, 204);
    let withdrawn = t.get("/api/public/market?server=Legion&q=%C3%A9P%C3%89", "").await.1;
    assert_eq!(withdrawn["server"], "Legion");
    assert_eq!(withdrawn["listings"], json!([]));
    assert_eq!(withdrawn["listed_count"], 0);
    assert_eq!(withdrawn["matching_count"], 0);
    assert_eq!(t.consent(&t.owner, "fixture-csrf", 2, true).await, 204);
    t.sql(
        "INSERT INTO sroster_gameaccount(id,server,number,owner_id) VALUES(1,'Legion',777,1);
           UPDATE sroster_character SET account_id=1 WHERE id=1;",
    )
    .await;
    assert_eq!(t.get(MARKET, "").await.1["servers"], json!([]));
    let snapshot = t.get(STALL, &t.owner).await.1;
    assert_eq!(
        snapshot,
        json!({"latest":null,"items":[],"publication":{"enabled":false,"revision":4}})
    );
}

#[tokio::test]
async fn stall_frames_require_a_matching_report_and_expire_independently() {
    let t = MarketTest::new().await;
    let frame = t.frame(json!([item(1, "Blade", "weapons", 2)]));
    assert_eq!(
        t.report(&frame, &format!("sroster_{}", auth::random()))
            .await,
        401
    );
    let mut wrong = frame.clone();
    wrong["name"] = json!("Different character");
    assert_eq!(t.report(&wrong, &t.publisher).await, 409);
    wrong = frame.clone();
    wrong["at"] = json!(t.at - 1);
    assert_eq!(t.report(&wrong, &t.publisher).await, 409);
    wrong["at"] = json!(t.at - 500);
    assert_eq!(t.report(&wrong, &t.publisher).await, 400);
    for invalid in [
        t.frame(json!([
            item(1, "Blade", "weapons", 1),
            item(1, "Second", "weapons", 2)
        ])),
        t.frame(json!([item(1, "Blade", "invalid", 1)])),
        t.frame(json!([item(1, "Blade", "weapons", 9_007_199_254_740_992)])),
        t.frame(json!([item(1, "Blade", "weapons", -1)])),
    ] {
        assert_eq!(t.report(&invalid, &t.publisher).await, 400);
    }
    let mut closed = frame.clone();
    closed["open"] = json!(false);
    assert_eq!(t.report(&closed, &t.publisher).await, 400);
    assert_eq!(t.report(&frame, &t.publisher).await, 204);
    assert_eq!(t.consent(&t.owner, "fixture-csrf", 0, true).await, 204);
    t.sql("UPDATE character_stalls SET received=unixepoch()-91")
        .await;
    assert_eq!(t.get(MARKET, "").await.1["servers"], json!([]));
    assert_eq!(t.get(STALL, &t.owner).await.1["latest"]["fresh"], false);
    t.sql("UPDATE character_stalls SET received=unixepoch(); UPDATE sroster_installation SET revoked_at=CURRENT_TIMESTAMP;").await;
    assert_eq!(t.report(&frame, &t.publisher).await, 401);
    assert_eq!(t.get(MARKET, "").await.1["servers"], json!([]));
    t.sql("UPDATE sroster_installation SET revoked_at=NULL; UPDATE sroster_character SET reported_at=reported_at+1").await;
    closed["items"] = json!([]);
    closed["at"] = json!(t.at + 1);
    assert_eq!(t.report(&closed, &t.publisher).await, 204);
    assert_eq!(t.get(MARKET, "").await.1["listings"], json!([]));
    assert_eq!(t.get(STALL, &t.owner).await.1["latest"]["open"], false);
    assert_eq!(t.get(STALL, &t.owner).await.1["items"], json!([]));
}

#[tokio::test]
async fn public_market_discovery_keeps_advertised_empty_servers_and_hides_private_reporters() {
    let mut t = MarketTest::new().await;
    t.app.public_market_servers =
        parse_server_names(r#"["Zeta, EU","Açık Realm","Açık Realm"]"#).unwrap();
    t.api = router(t.app.clone());

    let empty = t.get(MARKET, "").await.1;
    assert_eq!(empty, json!({
        "servers":["Açık Realm","Zeta, EU"],"server":"Açık Realm",
        "listings":[],"next":null,"previous_offset":null,"listed_count":0,"matching_count":0
    }));
    assert_eq!(t.get(MARKET, &t.friend).await.1, empty);
    let queried_empty = t.get("/api/public/market?server=Zeta%2C%20EU", "").await.1;
    assert_eq!(queried_empty["server"], "Zeta, EU");
    assert_eq!(queried_empty["listed_count"], 0);

    let stock = t.frame(json!([item(1, "Verified item", "weapons", 100)]));
    assert_eq!(t.report(&stock, &t.publisher).await, 204);
    assert_eq!(t.get(MARKET, "").await.1, empty);
    assert_eq!(t.consent(&t.owner, "fixture-csrf", 0, true).await, 204);
    let open = t.get(MARKET, "").await.1;
    assert_eq!(open["servers"], json!(["Açık Realm", "Legion", "Zeta, EU"]));
    assert_eq!(open["server"], "Legion");
    assert_eq!(open["listings"][0]["name"], "Verified item");
    let still_empty = t.get("/api/public/market?server=Zeta%2C%20EU", "").await.1;
    assert_eq!(still_empty["servers"], open["servers"]);
    for field in ["server", "listings", "listed_count", "matching_count", "next", "previous_offset"] {
        assert_eq!(still_empty[field], queried_empty[field]);
    }

    // Expiry and explicit withdrawal both remove a server discovered only through public stock.
    t.sql("UPDATE character_stalls SET received=unixepoch()-91 WHERE character=1;").await;
    assert_eq!(t.get(MARKET, "").await.1, empty);
    t.sql("UPDATE character_stalls SET received=unixepoch() WHERE character=1;").await;
    assert_eq!(t.get(MARKET, "").await.1["server"], "Legion");
    assert_eq!(t.consent(&t.owner, "fixture-csrf", 1, false).await, 204);
    assert_eq!(t.get(MARKET, "").await.1, empty);
}

#[test]
fn public_market_configuration_requires_api_compatible_server_names() {
    assert!(parse_server_names("[]").unwrap().is_empty());
    for invalid in [r#""Legion""#, r#"[" "]"#, r#"["Bad\u0000name"]"#, "[4]"] {
        assert!(parse_server_names(invalid).is_err(), "{invalid}");
    }
    assert!(parse_server_names(&json!(["x".repeat(121)]).to_string()).is_err());
}

#[tokio::test]
async fn anonymous_market_matches_native_names_using_each_stalls_reporter_locale() {
    let t = MarketTest::new().await;
    let publish_locale = async |offset: i64, locale: Option<i64>| {
        let report = json!({"version":1,"server":"Legion","name":"Blade","level":114,
            "at":t.at+offset,"game_locale":locale});
        t.send(Request::post("/v1/report")
            .header("authorization", format!("Bearer {}", t.publisher))
            .header("content-type", "application/json")
            .body(Body::from(report.to_string())).unwrap()).await.0
    };
    assert_eq!(publish_locale(1, Some(56)).await, 204);
    let name = "IŞIK I\u{0307}NCİ";
    let mut stock = t.frame(json!([
        item(0, name, "weapons", 20),
        item(1, name, "weapons", 40),
        item(2, name, "shields", 80),
    ]));
    stock["at"] = json!(t.at + 1);
    assert_eq!(t.report(&stock, &t.publisher).await, 204);
    assert_eq!(t.consent(&t.owner, "fixture-csrf", 0, true).await, 204);
    t.sql("INSERT INTO sroster_character
        (id,name,server,owner_id,installation_id,reported_at,received_at,latest,xp_samples)
        VALUES(2,'Legacy','Legion',1,1,unixepoch(),CURRENT_TIMESTAMP,'{}','[]');
        INSERT INTO character_stalls(character,installation,at,received,open)
        VALUES(2,1,unixepoch(),unixepoch(),1);
        INSERT INTO stall_items(character,slot,name,search_name,category,quantity,unit_gold)
        VALUES(2,0,'IŞIK','işik','weapons',1,30);
        INSERT INTO stall_publication VALUES(2,1,1);").await;

    let filter = "server=Legion&category=weapons&sort=dearest&q=%C4%B1%C5%9F%C4%B1k%20inci";
    let (status, localized) = t.get(&format!("{MARKET}?{filter}"), "").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(localized["listed_count"], 4);
    assert_eq!(localized["matching_count"], 2);
    assert!(localized["next"].is_null());
    let first = &localized["listings"][0];
    assert_eq!(*first, json!({"seller":"Blade","name":name,"category":"weapons","quantity":7,"unit_gold":40,
        "listing_key":first["listing_key"]}));
    assert_eq!(localized["listings"][1]["unit_gold"], 20);
    assert_ne!(first["listing_key"], localized["listings"][1]["listing_key"]);
    let later = t.get(&format!("{MARKET}?{filter}&offset=50"), "").await.1;
    assert_eq!(later["previous_offset"], 0);
    assert_eq!(later["matching_count"], 2);
    assert_eq!(later["listings"], json!([]));
    let fallback_filter = "server=Legion&category=weapons&q=i%C5%9Fik";
    let fallback = t.get(&format!("{MARKET}?{fallback_filter}"), "").await.1;
    assert_eq!(fallback["matching_count"], 1);
    assert_eq!(fallback["listings"][0]["seller"], "Legacy");

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let api = t.api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, api).await.unwrap() });
    let mut request = format!("ws://{address}{MARKET}/live?{filter}").into_client_request().unwrap();
    request.headers_mut().insert("origin", t.app.origin.parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    assert_eq!(market_frame(&mut socket, 2).await, localized);

    assert_eq!(publish_locale(2, None).await, 204);
    let changed = market_frame(&mut socket, 2).await;
    assert_eq!(changed, t.get(&format!("{MARKET}?{filter}"), "").await.1);
    assert_eq!(changed["listed_count"], 4);
    assert_eq!(changed["matching_count"], 0);
    let neutral = t.get(&format!("{MARKET}?{fallback_filter}"), "").await.1;
    assert_eq!(neutral["matching_count"], 3);

    assert_eq!(publish_locale(3, Some(56)).await, 204);
    assert_eq!(market_frame(&mut socket, 2).await, localized);
    server.abort();
}

#[tokio::test]
async fn anonymous_market_sorts_filters_and_paginates() {
    let t = MarketTest::new().await;
    let mut items: Vec<_> = (0..52)
        .map(|i| item(i, &format!("Item {i:02}"), "other", i64::from(51 - i)))
        .collect();
    items.extend([
        item(52, "Discount 5%", "armor", 90),
        item(53, "Discount 50", "armor", 90),
    ]);
    assert_eq!(t.report(&t.frame(json!(items)), &t.publisher).await, 204);
    assert_eq!(t.consent(&t.owner, "fixture-csrf", 0, true).await, 204);
    let browse = async |query: &str| t.get(&format!("{MARKET}?{query}"), "").await;
    let (status, page) = browse("category=other&sort=cheapest").await;
    assert_eq!(status, 200);
    assert_eq!(page["listings"].as_array().unwrap().len(), 50);
    assert_eq!(page["next"], 50);
    assert_eq!(page["listed_count"], 54);
    assert_eq!(page["matching_count"], 52);
    assert_eq!(page["listings"][0]["name"], "Item 51");
    assert_eq!(page["listings"][49]["name"], "Item 02");
    let last = browse("category=other&offset=50").await.1;
    assert_eq!(last["listings"].as_array().unwrap().len(), 2);
    assert_eq!(last["next"], Value::Null);
    assert_eq!(last["listed_count"], 54);
    assert_eq!(last["matching_count"], 52);
    assert_eq!(
        browse("category=other&sort=dearest").await.1["listings"][0]["name"],
        "Item 00"
    );
    assert_eq!(
        browse("sort=name").await.1["listings"][0]["name"],
        "Discount 5%"
    );
    assert_eq!(
        browse("q=%25").await.1["listings"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    for (query, listed, matching) in [
        ("server=Other&q=Item", 0, 0),
        ("category=weapons", 54, 0),
        ("q=%20nonexistent%20", 54, 0),
        ("category=other&offset=100", 54, 52),
    ] {
        let (status, result) = browse(query).await;
        assert_eq!(status, 200);
        assert_eq!(result["listings"], json!([]));
        assert_eq!(result["listed_count"], listed);
        assert_eq!(result["matching_count"], matching);
    }
    assert_eq!(browse("category=invalid").await.0, 400);
    assert_eq!(browse("sort=invalid").await.0, 400);
}
