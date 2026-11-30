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
