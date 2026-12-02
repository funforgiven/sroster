use super::*;
use crate::{router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::Request};
use tower::ServiceExt;

async fn data(response: axum::response::Response) -> Value {
    serde_json::from_slice(&to_bytes(response.into_body(), 128 * 1024).await.unwrap()).unwrap()
}

#[tokio::test]
async fn chat_accepts_only_scoped_ciphertext_and_retries_are_idempotent() {
    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let owner_hash = auth::digest(&owner);
    let reporter = format!("sroster_{}", auth::random());
    let reporter_hash = auth::digest(&reporter);
    let other = format!("sroster_{}", auth::random());
    let other_hash = auth::digest(&other);
    let now = Utc::now().timestamp();
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [owner_hash])?;
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [reporter_hash])?;
        db.execute("INSERT INTO sroster_installation VALUES(2,'Other PC',?1,CURRENT_TIMESTAMP,NULL,2)", [other_hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [now])?;
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    let service = router(app.clone());
    let browser = async |method: &str, path: &str, session: &str, value: Value| {
        service.clone().oneshot(Request::builder().method(method).uri(path)
            .header("cookie", format!("sroster_session={session}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(value.to_string())).unwrap()).await.unwrap()
    };
    let publish = async |path: &str, token: &str, value: Value| {
        service.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(Body::from(value.to_string())).unwrap()).await.unwrap()
    };
    let inbox = "/api/characters/1/chat";
    let pairing_route = "/api/characters/1/chat/pairing";
    let binding_route = "/v1/chat/binding";
    let upload = "/v1/chat/messages";
    let key = "a".repeat(64);
    let replacement = "b".repeat(64);
    let update = json!({"revision":0,"key_id":key});

    assert_eq!(browser("GET", inbox, "", Value::Null).await.status(), 401);
    assert_eq!(browser("GET", inbox, &friend, Value::Null).await.status(), 404);
    assert_eq!(browser("PUT", pairing_route, &friend, update.clone()).await.status(), 404);
    assert_eq!(data(browser("GET", inbox, &owner, Value::Null).await).await["pairing"]["revision"], 0);
    let response = browser("PUT", pairing_route, &owner, update.clone()).await;
    assert_eq!(response.status(), 200);
    let pairing = data(response).await["pairing"].clone();
    assert_eq!(pairing["revision"], 1);
    assert_eq!(browser("PUT", pairing_route, &owner, update).await.status(), 409);

    let target = json!({"server":"Legion","name":"Blade","at":now});
    let probe = json!({"target":target,"key_id":key});
    assert_eq!(data(publish(binding_route, &reporter, probe.clone()).await).await["binding"], pairing["binding"]);
    assert_eq!(publish(binding_route, &other, probe).await.status(), 409);
    let wrong = json!({"target":target,"key_id":replacement});
    assert_eq!(data(publish(binding_route, &reporter, wrong).await).await["binding"], Value::Null);

    let packet = json!({"id":Uuid::new_v4(),"at":now,"nonce":BASE64.encode([3;12]),
        "ciphertext":BASE64.encode([5;64])});
    let batch = json!({"target":target,"binding":pairing["binding"],"messages":[packet]});
    let mut plaintext = batch.clone();
    plaintext["messages"][0]["text"] = json!("plaintext fixture");
    let rejected = publish(upload, &reporter, plaintext).await;
    assert_eq!(rejected.status(), 400);
    assert!(!data(rejected).await.to_string().contains("plaintext fixture"));
    assert_eq!(publish(upload, &other, batch.clone()).await.status(), 409);
    assert_eq!(publish(upload, &reporter, batch.clone()).await.status(), 204);
    assert_eq!(publish(upload, &reporter, batch.clone()).await.status(), 204);
    let mut conflict = batch.clone();
    conflict["messages"][0]["id"] = json!(Uuid::new_v4());
    assert_eq!(publish(upload, &reporter, conflict).await.status(), 409);
    let mut changed = batch.clone();
    changed["messages"][0]["ciphertext"] = json!(BASE64.encode([7;64]));
    assert_eq!(publish(upload, &reporter, changed).await.status(), 409);
    let current = data(browser("GET", inbox, &owner, Value::Null).await).await;
    let mut expected = packet;
    expected["sequence"] = json!(1);
    assert_eq!(current["messages"], json!([expected]));
    assert_eq!(current["oldest_sequence"], 1);
    app.db(|db| {
        assert_eq!(versions(db, 1)?, vec![(1, 1, Some(1), Some(1))]);
        assert!(versions(db, 2)?.is_empty());
        Ok(())
    }).await.unwrap();
    assert_eq!(current["next_before"], Value::Null);
    assert_eq!(browser("GET", inbox, &friend, Value::Null).await.status(), 404);

    let response = browser("PUT", pairing_route, &owner,
        json!({"revision":1,"key_id":replacement})).await;
    assert_eq!(response.status(), 200);
    let rotated = data(response).await["pairing"].clone();
    assert_ne!(rotated["binding"], pairing["binding"]);
    assert_eq!(publish(upload, &reporter, batch).await.status(), 409);
    let rotated_inbox = data(browser("GET", inbox, &owner, Value::Null).await).await;
    assert_eq!(rotated_inbox["messages"], json!([]));
    assert_eq!(rotated_inbox["pairing"]["revision"], 2);
}

#[tokio::test]
async fn pairing_is_removed_on_scope_change_and_installation_revocation() {
    let (_tmp, app, _) = fixture().await;
    app.db(|db| {
        let binding = Uuid::new_v4().to_string();
        db.execute("INSERT INTO chat_pairings VALUES(1,1,NULL,1,?1,?2)", params!["a".repeat(64), binding])?;
        db.execute("INSERT INTO chat_messages(character,id,at,received,nonce,ciphertext)
            VALUES(1,'fixture',unixepoch(),unixepoch(),zeroblob(12),zeroblob(17))", [])?;
        db.execute_batch("INSERT INTO sroster_gameaccount VALUES(15,'Legion',123,1);
            UPDATE sroster_character SET account_id=15 WHERE id=1;
            UPDATE sroster_character SET account_id=NULL WHERE id=1;")?;
        let state = owned(db, 1, 1)?.pairing;
        assert_eq!(state.revision, 2);
        assert!(state.key_id.is_none());
        assert!(!db.prepare("SELECT 1 FROM chat_messages")?.exists([])?);
        db.execute("UPDATE chat_pairings SET key_id=?1,binding=?2 WHERE character=1",
            params!["b".repeat(64), Uuid::new_v4().to_string()])?;
        db.execute("UPDATE sroster_installation SET revoked_at=CURRENT_TIMESTAMP WHERE id=1", [])?;
        let revoked = owned(db, 1, 1)?;
        assert_eq!(revoked.pairing.revision, 3);
        assert!(!revoked.has_key);
        assert!(!revoked.active_installation);
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn console_inbox_pages_across_current_owned_pairings_only() {
    let (_temp, app, friend) = fixture().await;
    let owner = auth::random();
    let owner_hash = auth::digest(&owner);
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [owner_hash])?;
        db.execute_batch("INSERT INTO sroster_installation(id,name,credential_digest,created_at,owner_id)
            VALUES(2,'Other PC','other',CURRENT_TIMESTAMP,2),(3,'Second PC','second',CURRENT_TIMESTAMP,1);
            INSERT INTO sroster_character (id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES (2,'Friend character','Legion',2,2,CURRENT_TIMESTAMP,unixepoch(),'{}','[]'),
                   (3,'Bard','Legion',1,3,CURRENT_TIMESTAMP,unixepoch(),'{}','[]');
            UPDATE sroster_friendgrant SET access='play' WHERE character_id=1;")?;
        for (character, installation) in [(1, 1), (2, 2), (3, 3)] {
            db.execute("INSERT INTO chat_pairings VALUES(?1,?2,NULL,1,?3,?4)",
                params![character, installation, "a".repeat(64), Uuid::new_v4().to_string()])?;
        }
        let shared_id = Uuid::new_v4().to_string();
        db.execute("INSERT INTO chat_messages(character,id,at,received,nonce,ciphertext)
            VALUES(1,?1,unixepoch(),unixepoch(),zeroblob(12),zeroblob(17)),
                  (3,?1,unixepoch(),unixepoch(),zeroblob(12),zeroblob(17)),
                  (2,?1,unixepoch(),unixepoch(),zeroblob(12),zeroblob(17))", [shared_id])?;
        for value in 1..=99u8 {
            db.execute("INSERT INTO chat_messages(character,id,at,received,nonce,ciphertext)
                VALUES(3,?1,unixepoch(),unixepoch(),?2,zeroblob(17))", params![Uuid::new_v4().to_string(), [value; 12].to_vec()])?;
        }
        db.execute("INSERT INTO chat_messages(character,id,at,received,nonce,ciphertext)
            VALUES(1,'outside retention',unixepoch(),unixepoch()-?1,?2,zeroblob(17))", params![RETENTION, vec![1u8; 12]])?;
        Ok(())
    }).await.unwrap();

    let service = router(app.clone());
    let list = async |session: &str, query: &str| {
        service.clone().oneshot(Request::get(format!("/api/console/chat{query}"))
            .header("cookie", format!("sroster_session={session}"))
            .body(Body::empty()).unwrap()).await.unwrap()
    };
    assert_eq!(list("", "").await.status(), 401);
    assert_eq!(list(&owner, "?before=0").await.status(), 400);
    let friend_page = data(list(&friend, "").await).await;
    assert_eq!(friend_page["sources"].as_array().unwrap().len(), 1);
    assert_eq!(friend_page["messages"].as_array().unwrap().len(), 1);
    assert_eq!(friend_page["messages"][0]["character"], 2);

    let first = data(list(&owner, "").await).await;
    assert_eq!(first["sources"].as_array().unwrap().len(), 2);
    assert_eq!(first["messages"].as_array().unwrap().len(), PAGE_SIZE);
    assert_eq!(first["messages"][99]["character"], 3);
    assert_eq!(first["messages"][99]["binding"], first["sources"][1]["binding"]);
    assert_eq!(first["next_before"], first["messages"][99]["sequence"]);
    let next = data(list(&owner, &format!("?before={}", first["next_before"])).await).await;
    assert_eq!(next["messages"].as_array().unwrap().len(), 1);
    assert_eq!(next["messages"][0]["character"], 1);
    assert_eq!(next["messages"][0]["id"], first["messages"][99]["id"]);
    assert_ne!(next["messages"][0]["binding"], first["messages"][99]["binding"]);
    assert_eq!(next["next_before"], Value::Null);

    app.db(|db| {
        db.execute("UPDATE sroster_installation SET revoked_at=CURRENT_TIMESTAMP WHERE id=3", [])?;
        Ok(())
    }).await.unwrap();
    let revoked = data(list(&owner, "").await).await;
    assert_eq!(revoked["sources"].as_array().unwrap().len(), 1);
    assert_eq!(revoked["messages"].as_array().unwrap().len(), 1);
    assert_eq!(revoked["messages"][0]["character"], 1);
    app.db(|db| {
        db.execute("INSERT INTO dashboard_pins(player,encoded) VALUES(1,'fixture')", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(list(&owner, "").await.status(), 423);
}

#[tokio::test]
async fn encrypted_inboxes_and_live_updates_follow_the_current_browser_lock() {
    use futures_util::StreamExt;
    use std::time::Duration;
    use tokio::net::{TcpListener, TcpStream};
    use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::client::IntoClientRequest};

    async fn next_chat(socket: &mut WebSocketStream<MaybeTlsStream<TcpStream>>) -> Value {
        loop {
            let message = socket.next().await.unwrap().unwrap();
            if let Ok(text) = message.to_text() {
                let frame: Value = serde_json::from_str(text).unwrap();
                if frame["type"] == "chat_changed" { return frame; }
            }
        }
    }

    let (_temp, app, friend) = fixture().await;
    let owner = auth::random();
    let independent = auth::random();
    let sessions = [auth::digest(&owner), auth::digest(&independent)];
    let binding = Uuid::new_v4().to_string();
    app.db(move |db| {
        for session in sessions {
            db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [session])?;
        }
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        db.execute("INSERT INTO chat_pairings VALUES(1,1,NULL,1,?1,?2)", params!["a".repeat(64), binding])?;
        db.execute("INSERT INTO chat_messages(character,id,at,received,nonce,ciphertext)
            VALUES(1,?1,unixepoch(),unixepoch(),zeroblob(12),zeroblob(17))", [Uuid::new_v4().to_string()])?;
        Ok(())
    }).await.unwrap();

    let api = router(app.clone());
    let request = async |session: &str, method: &str, path: &str, payload: Value| {
        api.clone().oneshot(Request::builder().method(method).uri(path)
            .header("cookie", format!("sroster_session={session}"))
            .header("x-csrf-token", "fixture-csrf").header("content-type", "application/json")
            .body(Body::from(payload.to_string())).unwrap()).await.unwrap()
    };
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let open = async |session: &str| {
        let mut upgrade = format!("ws://{address}/api/live").into_client_request().unwrap();
        upgrade.headers_mut().insert("origin", app.origin.parse().unwrap());
        upgrade.headers_mut().insert("cookie", format!("sroster_session={session}").parse().unwrap());
        let (mut socket, _) = connect_async(upgrade).await.unwrap();
        let message = tokio::time::timeout(Duration::from_secs(2), socket.next()).await.unwrap().unwrap().unwrap();
        assert_eq!(serde_json::from_str::<Value>(message.to_text().unwrap()).unwrap()["type"], "roster");
        socket
    };
    let mut first = open(&owner).await;
    let mut second = open(&independent).await;
    let paths = ["/api/characters/1/chat", "/api/console/chat"];
    for path in paths {
        let initial = data(request(&owner, "GET", path, Value::Null).await).await;
        assert_eq!(initial["messages"].as_array().unwrap().len(), 1);
    }
    let pin = format!("{:08}", rand::random::<u32>() % 100_000_000);
    assert_eq!(request(&owner, "POST", "/api/session/lock/setup", json!({"pin":pin})).await.status(), 204);
    assert_eq!(tokio::time::timeout(Duration::from_secs(2), next_chat(&mut first)).await.unwrap(),
        json!({"type":"chat_changed","locked":true}));
    for path in paths {
        let locked = request(&owner, "GET", path, Value::Null).await;
        assert_eq!(locked.status(), StatusCode::LOCKED);
        let body = data(locked).await;
        assert!(body.get("messages").is_none());
        assert!(body.get("pairing").is_none());
        assert!(body.get("sources").is_none());
        assert_eq!(request(&independent, "GET", path, Value::Null).await.status(), StatusCode::OK);
    }
    assert_eq!(request(&friend, "GET", paths[0], Value::Null).await.status(), StatusCode::NOT_FOUND);

    app.db(|db| {
        db.execute("INSERT INTO chat_messages(character,id,at,received,nonce,ciphertext)
            VALUES(1,?1,unixepoch(),unixepoch(),?2,zeroblob(17))",
            params![Uuid::new_v4().to_string(), vec![1u8; 12]])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    assert_eq!(tokio::time::timeout(Duration::from_secs(2), next_chat(&mut second)).await.unwrap(),
        json!({"type":"chat_changed"}));
    assert!(tokio::time::timeout(Duration::from_millis(150), next_chat(&mut first)).await.is_err());

    assert_eq!(request(&owner, "POST", "/api/session/unlock", json!({"pin":pin})).await.status(), 204);
    assert_eq!(tokio::time::timeout(Duration::from_secs(2), next_chat(&mut first)).await.unwrap(),
        json!({"type":"chat_changed","locked":false}));
    for path in paths {
        let reopened = data(request(&owner, "GET", path, Value::Null).await).await;
        assert_eq!(reopened["messages"].as_array().unwrap().len(), 2);
    }
    server.abort();
}
