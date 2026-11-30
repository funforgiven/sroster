use super::*;
use crate::{router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::Request};
use tower::ServiceExt;

fn sample(session: &str, binding: Uuid) -> Map<String, Value> {
    match json!({"game_session":session,"chat_send_binding":binding,"chat_send_channels":["private","party","privileged"]}) {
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
    let poll = json!({"target":{"server":"Legion","name":"Blade","at":at},"binding":bound,"session":game});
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
    let dispatched = data(publisher(next,poll.clone()).await).await;
    assert_eq!(dispatched["message"]["id"], first["id"]);
    assert_eq!(dispatched["message"]["ciphertext"], first["ciphertext"]);
    assert!(data(publisher(next,poll.clone()).await).await["message"].is_null());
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
    let ack = format!("/v1/chat/send/{}/ack", first["id"].as_str().unwrap());
    let result = json!({"server":"Legion","name":"Blade","binding":bound,"session":game,"success":true});
    assert_eq!(publisher(&ack,result.clone()).await.status(),204);
    assert_eq!(publisher(&ack,result).await.status(),204);
    assert_eq!(data(browser("GET",&owner,Value::Null).await).await["receipts"][0]["status"],"sent");

    assert_eq!(browser("POST",&owner,request(2)).await.status(),202);
    app.db(|db| {
        db.execute("INSERT INTO dashboard_pins(player,encoded) VALUES(1,'locked fixture')", [])?;
        Ok(())
    }).await.unwrap();
    assert!(data(publisher(next,poll.clone()).await).await["message"].is_null());
    app.db(|db| {
        assert!(db.prepare("SELECT 1 FROM chat_outbox WHERE status='cancelled' AND ciphertext IS NULL")?.exists([])?);
        db.execute("DELETE FROM dashboard_pins", [])?;
        db.execute("UPDATE chat_outbox SET created=unixepoch()-3", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(browser("POST",&owner,request(3)).await.status(),202);
    app.db(move |db| {
        record(db, 1, at, &sample(&"c".repeat(32), bound))?;
        assert!(!db.prepare("SELECT 1 FROM chat_outbox WHERE status='queued' OR ciphertext IS NOT NULL")?.exists([])?);
        Ok(())
    }).await.unwrap();
    assert!(data(publisher(next,poll).await).await["message"].is_null());
}
