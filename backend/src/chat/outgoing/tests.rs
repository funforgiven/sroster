use super::*;
use crate::{router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::Request};
use tower::ServiceExt;

fn sample(session: &str, binding: Uuid) -> Map<String, Value> {
    match json!({"game_session":session,"chat_send_binding":binding,"chat_send_authorization":true,
        "chat_send_channels":["private","party","privileged"]}) {
        Value::Object(values) => values,
        _ => unreachable!(),
    }
}

async fn data(response: axum::response::Response) -> Value {
    serde_json::from_slice(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap()
}

#[tokio::test]
async fn sealed_send_is_owner_only_and_dispatched_once_under_current_scope() {
    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let owner_hash = auth::digest(&owner);
    let token = format!("sroster_{}", auth::random());
    let token_hash = auth::digest(&token);
    let at = Utc::now().timestamp();
    let game = "a".repeat(32);
    let bound = Uuid::new_v4();
    let initial = sample(&game, bound);
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [owner_hash])?;
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [token_hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at])?;
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        db.execute("INSERT INTO chat_pairings VALUES(1,1,NULL,1,?1,?2)",
            params!["b".repeat(64),bound.to_string()])?;
        record(db, 1, at, &initial)?;
        Ok(())
    }).await.unwrap();
    let service = router(app.clone());
    let browser = async |method: &str, session: &str, body: Value| {
        service.clone().oneshot(Request::builder().method(method).uri("/api/characters/1/chat/outgoing")
            .header("cookie",format!("sroster_session={session}")).header("x-csrf-token","fixture-csrf")
            .header("content-type","application/json").body(Body::from(body.to_string())).unwrap()).await.unwrap()
    };
    let publisher = async |path: &str, body: Value| {
        service.clone().oneshot(Request::post(path)
            .header("authorization",format!("Bearer {token}")).header("content-type","application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap()
    };
    let request = |byte: u8| json!({"id":Uuid::new_v4(),"binding":bound,"session":game,
         "nonce":BASE64.encode([byte;12]),"ciphertext":BASE64.encode([byte;64])});
    let poll = json!({"target":{"server":"Legion","name":"Blade","at":at},"binding":bound,
        "session":game,"authorize_dispatch":true});
    let next = "/v1/chat/send/next";
    assert_eq!(browser("GET", &friend, Value::Null).await.status(), 404);
    let state = data(browser("GET", &owner, Value::Null).await).await;
    assert_eq!(state["channels"], json!(["private","party"]));
    assert_eq!(state["session"], game);
    let first = request(1);
    assert_eq!(browser("POST",&friend,first.clone()).await.status(),404);
    let mut inappropriate = first.clone();
    inappropriate["text"] = json!("plaintext fixture");
    let rejected = browser("POST",&owner,inappropriate).await;
    assert_eq!(rejected.status(),400);
    assert!(!data(rejected).await.to_string().contains("plaintext fixture"));
    assert_eq!(browser("POST",&owner,first.clone()).await.status(),202);
    assert_eq!(browser("POST",&owner,first.clone()).await.status(),202);
    assert_eq!(browser("POST",&owner,request(2)).await.status(),429);
    let mut wrong_scope = poll.clone();
    wrong_scope["target"]["name"] = json!("Bard");
    assert_eq!(publisher(next,wrong_scope).await.status(),409);
    let mut wrong_session = poll.clone();
    wrong_session["session"] = json!("f".repeat(32));
    assert!(data(publisher(next,wrong_session).await).await["message"].is_null());
    let mut legacy_poll = poll.clone();
    legacy_poll.as_object_mut().unwrap().remove("authorize_dispatch");
    assert!(data(publisher(next,legacy_poll).await).await["message"].is_null());
    let dispatched = data(publisher(next,poll.clone()).await).await;
    assert_eq!(dispatched["message"]["id"], first["id"]);
    assert_eq!(dispatched["message"]["ciphertext"], first["ciphertext"]);
    assert_eq!(dispatched["message"]["authorize_dispatch"], true);
    assert!(data(publisher(next,poll.clone()).await).await["message"].is_null());
    let ack = format!("/v1/chat/send/{}/ack", first["id"].as_str().unwrap());
    let authorize = format!("/v1/chat/send/{}/authorize", first["id"].as_str().unwrap());
    let dispatch = json!({"server":"Legion","name":"Blade","binding":bound,"session":game});
    let mut premature_ack = dispatch.clone();
    premature_ack["success"] = json!(true);
    assert_eq!(publisher(&ack, premature_ack).await.status(), 409);
    let mut wrong_binding = dispatch.clone();
    wrong_binding["binding"] = json!(Uuid::new_v4());
    assert_eq!(publisher(&authorize, wrong_binding).await.status(), 409);
    assert_eq!(publisher(&authorize, dispatch.clone()).await.status(), 204);
    assert_eq!(publisher(&authorize, dispatch.clone()).await.status(), 409);
    app.db(|db| {
        assert!(!db.prepare("SELECT 1 FROM chat_outbox WHERE ciphertext IS NOT NULL")?.exists([])?);
        db.execute("UPDATE chat_outbox SET expires=unixepoch()-1,created=unixepoch()-3", [])?;
        Ok(())
    }).await.unwrap();
    let unconfirmed = data(browser("GET",&owner,Value::Null).await).await;
    assert_eq!(unconfirmed["receipts"][0]["status"],"unconfirmed");
    assert!(!unconfirmed.to_string().contains(first["ciphertext"].as_str().unwrap()));
    assert_eq!(browser("POST",&owner,first.clone()).await.status(),202);
    assert!(data(publisher(next,poll.clone()).await).await["message"].is_null());
    let result = json!({"server":"Legion","name":"Blade","binding":bound,"session":game,"success":true});
    assert_eq!(publisher(&ack,result.clone()).await.status(),204);
    assert_eq!(publisher(&ack,result).await.status(),204);
    assert_eq!(data(browser("GET",&owner,Value::Null).await).await["receipts"][0]["status"],"sent");

    let locked = request(2);
    assert_eq!(browser("POST", &owner, locked.clone()).await.status(), 202);
    assert_eq!(data(publisher(next, poll.clone()).await).await["message"]["id"], locked["id"]);
    app.db(|db| {
        db.execute("INSERT INTO dashboard_pins(player,encoded) VALUES(1,'locked fixture')", [])?;
        Ok(())
    }).await.unwrap();
    let locked_permit = format!("/v1/chat/send/{}/authorize", locked["id"].as_str().unwrap());
    assert_eq!(publisher(&locked_permit, dispatch.clone()).await.status(), 403);
    assert_eq!(data(browser("GET", &owner, Value::Null).await).await["receipts"][0]["status"], "cancelled");
    app.db(|db| {
        assert!(db.prepare("SELECT 1 FROM chat_outbox WHERE status='cancelled' AND ciphertext IS NULL")?.exists([])?);
        db.execute("DELETE FROM dashboard_pins", [])?;
        db.execute("UPDATE chat_outbox SET created=unixepoch()-3", [])?;
        Ok(())
    }).await.unwrap();
    let other_browser = auth::random();
    let other_hash = auth::digest(&other_browser);
    let session = other_hash.clone();
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [session])?;
        Ok(())
    }).await.unwrap();
    let revoked = request(3);
    assert_eq!(browser("POST", &other_browser, revoked.clone()).await.status(), 202);
    assert_eq!(data(publisher(next, poll.clone()).await).await["message"]["id"], revoked["id"]);
    app.db(move |db| {
        db.execute("DELETE FROM web_sessions WHERE digest=?1", [other_hash])?;
        assert_eq!(db.query_row("SELECT status FROM chat_outbox ORDER BY created DESC LIMIT 1", [],
            |row| row.get::<_, String>(0))?, "cancelled");
        db.execute("UPDATE chat_outbox SET created=unixepoch()-3", [])?;
        Ok(())
    }).await.unwrap();
    let revoked_permit = format!("/v1/chat/send/{}/authorize", revoked["id"].as_str().unwrap());
    assert_eq!(publisher(&revoked_permit, dispatch.clone()).await.status(), 409);
    let old_channels = request(4);
    assert_eq!(browser("POST", &owner, old_channels.clone()).await.status(), 202);
    assert_eq!(data(publisher(next, poll.clone()).await).await["message"]["id"], old_channels["id"]);
    let mut updated = sample(&game, bound);
    updated.insert("chat_send_channels".into(), json!(["note"]));
    app.db(move |db| {
        record(db, 1, at, &updated)?;
        db.execute("UPDATE chat_outbox SET created=unixepoch()-3", [])?;
        Ok(())
    }).await.unwrap();
    let channel_permit = format!("/v1/chat/send/{}/authorize", old_channels["id"].as_str().unwrap());
    assert_eq!(publisher(&channel_permit, dispatch).await.status(), 409);
    assert_eq!(data(browser("GET", &owner, Value::Null).await).await["channels"], json!(["note"]));
    assert_eq!(browser("POST",&owner,request(5)).await.status(),202);
    app.db(move |db| {
        record(db, 1, at, &sample(&"c".repeat(32), bound))?;
        assert!(!db.prepare("SELECT 1 FROM chat_outbox WHERE status='queued' OR ciphertext IS NOT NULL")?.exists([])?);
        Ok(())
    }).await.unwrap();
    assert!(data(publisher(next,poll).await).await["message"].is_null());
}

#[tokio::test]
async fn game_disconnect_withdraws_chat_sending_and_settles_only_queued_messages() {
    use futures_util::{SinkExt, StreamExt};
    use std::time::Duration;
    use tokio::net::{TcpListener, TcpStream};
    use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async,
        tungstenite::{Message, client::IntoClientRequest}};

    async fn view(socket: &mut WebSocketStream<MaybeTlsStream<TcpStream>>) -> Value {
        tokio::time::timeout(Duration::from_secs(3), async {
            while let Some(Ok(Message::Text(text))) = socket.next().await {
                let frame: Value = serde_json::from_str(text.as_str()).unwrap();
                if frame["type"] == "view" && frame["view"]["topic"] == "chat_outgoing" {
                    return frame["data"].clone();
                }
            }
            panic!("chat view closed");
        }).await.unwrap()
    }

    let (_tmp, app, _) = fixture().await;
    let owner = auth::random();
    let owner_hash = auth::digest(&owner);
    let token = format!("sroster_{}", auth::random());
    let token_hash = auth::digest(&token);
    let at = Utc::now().timestamp();
    let old_login = "a".repeat(32);
    let new_login = "b".repeat(32);
    let binding = Uuid::new_v4();
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [owner_hash])?;
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [token_hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        db.execute("INSERT INTO chat_pairings VALUES(1,1,NULL,1,?1,?2)", params!["f".repeat(64), binding.to_string()])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let browser = async |method: &str, body: Value| {
        api.clone().oneshot(Request::builder().method(method).uri("/api/characters/1/chat/outgoing")
            .header("cookie", format!("sroster_session={owner}")).header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json").body(Body::from(body.to_string())).unwrap()).await.unwrap()
    };
    let send = async |path: &str, payload: Value| {
        api.clone().oneshot(Request::post(path).header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json").body(Body::from(payload.to_string())).unwrap()).await.unwrap()
    };
    let target = |time| json!({"server":"Legion","name":"Blade","at":time});
    let report = |time, login: &str| json!({"server":"Legion","name":"Blade","at":time,"level":114,"version":1,
        "game_session":login,"chat_send_channels":["party"],"chat_send_binding":binding,"chat_send_authorization":true});
    let disconnect = |time, login: &str| json!({"server":"Legion","name":"Blade","at":time,"events":[{
        "id":Uuid::new_v4(),"kind":"game_disconnect","at":at+1,"disconnect_session":login
    }]});
    let envelope = |byte| json!({"id":Uuid::new_v4(),"binding":binding,"session":old_login,
        "nonce":BASE64.encode([byte;12]),"ciphertext":BASE64.encode([byte;48])});
    let next = "/v1/chat/send/next";
    let poll = json!({"target":target(at),"binding":binding,"session":old_login,"authorize_dispatch":true});

    assert_eq!(send("/v1/report", report(at, &old_login)).await.status(), 204);
    let first = envelope(1_u8);
    assert_eq!(browser("POST", first.clone()).await.status(), 202);
    assert_eq!(data(send(next, poll.clone()).await).await["message"]["id"], first["id"]);
    let first_permit = format!("/v1/chat/send/{}/authorize", first["id"].as_str().unwrap());
    let dispatch = json!({"server":"Legion","name":"Blade","binding":binding,"session":old_login});
    assert_eq!(send(&first_permit, dispatch.clone()).await.status(), 204);
    // Allow a second send while the first acknowledgement is still recoverable.
    app.db(|db| {
        db.execute("UPDATE chat_outbox SET expires=unixepoch()-1,created=unixepoch()-3", [])?;
        Ok(())
    }).await.unwrap();
    let queued = envelope(2_u8);
    assert_eq!(browser("POST", queued.clone()).await.status(), 202);
    assert_eq!(data(send(next, poll.clone()).await).await["message"]["id"], queued["id"]);

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
    request.headers_mut().insert("origin", app.origin.parse().unwrap());
    request.headers_mut().insert("cookie", format!("sroster_session={owner}").parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    socket.send(Message::Text(r#"{"type":"subscribe","views":[{"topic":"chat_outgoing","character":1}]}"#.into())).await.unwrap();
    assert_eq!(view(&mut socket).await["receipts"][0]["status"], "dispatched");

    assert_eq!(send("/v1/events", disconnect(at, &new_login)).await.status(), 204);
    assert_eq!(data(browser("GET", Value::Null).await).await["session"], old_login);
    assert_eq!(send("/v1/events", disconnect(at, &old_login)).await.status(), 204);
    let offline = view(&mut socket).await;
    assert_eq!(offline["binding"], binding.to_string());
    assert_eq!(offline["session"], Value::Null);
    assert_eq!(offline["channels"], json!([]));
    assert_eq!(offline["receipts"][0]["id"], queued["id"]);
    assert_eq!(offline["receipts"][0]["status"], "cancelled");
    let cancelled_permit = format!("/v1/chat/send/{}/authorize", queued["id"].as_str().unwrap());
    assert_eq!(send(&cancelled_permit, dispatch).await.status(), 409);
    assert_eq!(offline, data(browser("GET", Value::Null).await).await);
    assert_eq!(browser("POST", envelope(3_u8)).await.status(), 409);
    assert_eq!(browser("POST", queued).await.status(), 202);
    assert!(data(send(next, poll).await).await["message"].is_null());
    app.db(|db| {
        assert!(!db.prepare("SELECT 1 FROM chat_outbox WHERE status='queued' OR ciphertext IS NOT NULL")?.exists([])?);
        Ok(())
    }).await.unwrap();

    let ack = format!("/v1/chat/send/{}/ack", first["id"].as_str().unwrap());
    assert_eq!(send(&ack, json!({"server":"Legion","name":"Blade","binding":binding,
        "session":old_login,"success":true})).await.status(), 204);
    assert_eq!(view(&mut socket).await["receipts"][1]["status"], "sent");
    assert_eq!(send("/v1/report", report(at+1, &old_login)).await.status(), 204);
    assert!(data(browser("GET", Value::Null).await).await["session"].is_null());
    assert_eq!(send("/v1/report", report(at+2, &new_login)).await.status(), 204);
    assert_eq!(view(&mut socket).await["session"], new_login);
    assert_eq!(send("/v1/events", disconnect(at+2, &old_login)).await.status(), 204);
    assert_eq!(data(browser("GET", Value::Null).await).await["channels"], json!(["party"]));
    server.abort();
}
