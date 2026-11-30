use crate::{auth, router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

#[tokio::test]
async fn batch_is_atomic_idempotent_and_receipts_follow_current_scopes() {
    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let hash = auth::digest(&owner);
    app.db(move|db|{
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)",[hash])?;
        db.execute_batch("UPDATE sroster_character SET latest=json_set(latest,'$.bot_controls',json('true'));
          INSERT INTO sroster_character(name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
          VALUES('Second','Legion',1,1,CURRENT_TIMESTAMP,unixepoch(),'{}','[]');")?;
        Ok(())
    }).await.unwrap();
    let service = router(app.clone());
    let call = async |session: &str, path: &str, data: Option<Value>| {
        let builder = if data.is_some() {
            Request::post(path)
        } else {
            Request::get(path)
        };
        let req = builder
            .header("cookie", format!("sroster_session={session}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(data.map(|v| v.to_string()).unwrap_or_default()))
            .unwrap();
        let reply = service.clone().oneshot(req).await.unwrap();
        let status = reply.status();
        let body: Value =
            serde_json::from_slice(&to_bytes(reply.into_body(), 8192).await.unwrap()).unwrap();
        (status, body)
    };
    let count = async || {
        app.db(|db| {
            Ok(
                db.query_row("SELECT count(*) FROM gameplay_commands", [], |r| {
                    r.get::<_, i64>(0)
                })?,
            )
        })
        .await
        .unwrap()
    };
    let batch = json!({"action":"start_bot","targets":[{"character":1,"request_id":Uuid::new_v4()},
        {"character":2,"request_id":Uuid::new_v4()}]});
    let path = "/api/commands/batch";
    assert_eq!(call(&owner, path, Some(batch.clone())).await.0, 409);
    assert_eq!(count().await, 0);
    app.db(|db| {
        db.execute(
            "UPDATE sroster_character SET latest=json_set(latest,'$.bot_controls',json('true'))",
            [],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(call(&friend, path, Some(batch.clone())).await.0, 404);
    let mut duplicate = batch.clone();
    duplicate["targets"][1]["character"] = json!(1);
    assert_eq!(call(&owner, path, Some(duplicate)).await.0, 400);
    let mut wrong = batch.clone();
    wrong["targets"][1]["character"] = json!(99);
    assert_eq!(call(&owner, path, Some(wrong)).await.0, 404);
    assert_eq!(count().await, 0);
    let (status, first) = call(&owner, path, Some(batch.clone())).await;
    assert_eq!(status, 202);
    assert_eq!(first["commands"].as_array().unwrap().len(), 2);
    assert_eq!(call(&owner, path, Some(batch.clone())).await.1, first);
    let mut conflict = batch;
    conflict["action"] = json!("stop_bot");
    assert_eq!(call(&owner, path, Some(conflict)).await.0, 409);
    assert_eq!(count().await, 2);
    let receipts = first["commands"].as_array().unwrap();
    let url = format!(
        "/api/commands/receipts?ids={},{}",
        receipts[0]["id"].as_str().unwrap(),
        receipts[1]["id"].as_str().unwrap()
    );
    let read = async |session: &str| call(session, &url, None).await.1["commands"].clone();
    assert_eq!(read(&owner).await.as_array().unwrap().len(), 2);
    assert_eq!(read(&friend).await.as_array().unwrap().len(), 1);
    assert_eq!(read(&friend).await[0]["status"], "queued");
    app.db(|db| {
        db.execute_batch(
            "UPDATE gameplay_commands SET status='dispatched', expires=unixepoch()-1;
       INSERT INTO sroster_gameaccount VALUES(10,'Legion',100,1);
       UPDATE sroster_character SET account_id=10 WHERE id=1;",
        )?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(read(&owner).await[0]["status"], "unconfirmed");
    assert_eq!(read(&friend).await, json!([]));
}
