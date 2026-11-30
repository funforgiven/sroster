use crate::{auth, router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use serde_json::{Value, json};
use tower::ServiceExt;

#[tokio::test]
async fn a_gameplay_grant_expires_independently_of_overlapping_read_access() {
    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let publisher = format!("sroster_{}", auth::random());
    let owner_hash = auth::digest(&owner);
    let pub_hash = auth::digest(&publisher);
    let code = uuid::Uuid::new_v4().simple().to_string();
    let friend_code = code.clone();
    app.db(move|db|{
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)",[owner_hash])?;
        db.execute("UPDATE sroster_player SET friend_code=?1 WHERE id=2",[friend_code])?;
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1",[pub_hash])?;
        db.execute_batch("INSERT INTO sroster_gameaccount VALUES(7,'Legion',10,1);
            UPDATE sroster_character SET account_id=7,latest=json_set(latest,'$.bot_controls',json('true'));
            INSERT INTO sroster_character(name,server,owner_id,installation_id,account_id,received_at,reported_at,latest,xp_samples)
                VALUES('Future','Legion',1,1,7,CURRENT_TIMESTAMP,unixepoch(),'{}','[]');")?;
        Ok(())
    }).await.unwrap();
    let service = router(app.clone());
    let change = async |path: &str, token: &str, data: Value| {
        service
            .clone()
            .oneshot(
                Request::post(path)
                    .header("cookie", format!("sroster_session={token}"))
                    .header("x-csrf-token", "fixture-csrf")
                    .header("content-type", "application/json")
                    .body(Body::from(data.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap()
            .status()
    };
    let get = async |path: &str, session: &str| {
        let res = service
            .clone()
            .oneshot(
                Request::get(path)
                    .header("cookie", format!("sroster_session={session}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        serde_json::from_slice::<Value>(&to_bytes(res.into_body(), 32000).await.unwrap()).unwrap()
    };
    let grant = json!({"friend_code":code,"targets":[7],"scope":"account","access":"play"});
    let mut timed = grant.clone();
    timed["duration_seconds"] = json!(3600);
    assert_eq!(change("/api/grants", &owner, timed).await, 204);
    assert_eq!(get("/api/characters/1", &friend).await["access"], "play");
    assert_eq!(get("/api/characters/2", &friend).await["access"], "play");
    let command = json!({"action":"stop_bot","request_id":uuid::Uuid::new_v4()});
    assert_eq!(
        change("/api/characters/1/commands", &friend, command).await,
        202
    );
    app.db(|db| {
        db.execute(
            "UPDATE friend_grant_expirations SET expires_at=unixepoch()",
            [],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    // Older clients can edit access without extending its lifetime.
    assert_eq!(change("/api/grants", &owner, grant.clone()).await, 204);
    let list = get("/api/grants", &owner).await;
    assert!(
        list["grants"]
            .as_array()
            .unwrap()
            .iter()
            .any(|g| g["expired"] == true)
    );
    let members = get("/api/party", &friend).await;
    assert_eq!(members["members"].as_array().unwrap().len(), 1);
    assert_eq!(members["members"][0]["access"], "read");
    let poll = Request::post("/v1/commands/next")
        .header("authorization", format!("Bearer {publisher}"))
        .header("content-type", "application/json")
        .body(Body::from(r#"{"server":"Legion","name":"Blade"}"#))
        .unwrap();
    let result = service.clone().oneshot(poll).await.unwrap();
    assert_eq!(result.status(), 200);
    assert_eq!(
        serde_json::from_slice::<Value>(&to_bytes(result.into_body(), 4096).await.unwrap())
            .unwrap()["command"],
        Value::Null
    );
    let mut renewed = grant;
    renewed["duration_seconds"] = Value::Null;
    assert_eq!(change("/api/grants", &owner, renewed).await, 204);
    assert_eq!(get("/api/characters/2", &friend).await["access"], "play");
}

#[tokio::test]
async fn character_selection_grants_are_atomic_and_cannot_be_reshared() {
    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let owner_hash = auth::digest(&owner);
    let friend_code = uuid::Uuid::new_v4().simple().to_string();
    let unrelated_code = uuid::Uuid::new_v4().simple().to_string();
    let codes = (friend_code.clone(), unrelated_code.clone());
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)",[owner_hash])?;
        db.execute("UPDATE sroster_player SET friend_code=?1 WHERE id=2",[codes.0])?;
        db.execute("INSERT INTO sroster_player VALUES(3,'issuer','other','Other',?1)",[codes.1])?;
        db.execute_batch("DELETE FROM sroster_friendgrant;
          INSERT INTO sroster_installation(id,name,credential_digest,created_at,owner_id)
          VALUES(2,'Other PC','synthetic-other',CURRENT_TIMESTAMP,3);
          INSERT INTO sroster_character(name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
          VALUES('Second','Legion',1,1,CURRENT_TIMESTAMP,unixepoch(),'{}','[]'),
                ('Another owner','Legion',3,2,CURRENT_TIMESTAMP,unixepoch(),'{}','[]');")?;
        Ok(())
    }).await.unwrap();
    let service = router(app.clone());
    let share = async |as_user: &str, recipient: &str, ids: Value| {
        let body = json!({"scope":"character","access":"read","targets":ids,"friend_code":recipient,"duration_seconds":3600});
        service
            .clone()
            .oneshot(
                Request::post("/api/grants")
                    .header("cookie", format!("sroster_session={as_user}"))
                    .header("x-csrf-token", "fixture-csrf")
                    .header("content-type", "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap()
            .status()
    };
    let grants = async || {
        app.db(|db| {
            Ok(
                db.query_row("SELECT count(*) FROM active_friend_grants", [], |r| {
                    r.get::<_, u32>(0)
                })?,
            )
        })
        .await
        .unwrap()
    };
    assert_eq!(share(&owner, &friend_code, json!([1, 3])).await, 404);
    assert_eq!(grants().await, 0);
    assert_eq!(share(&owner, &friend_code, json!([1, 2])).await, 204);
    assert_eq!(grants().await, 2);
    assert_eq!(share(&friend, &unrelated_code, json!([1, 2])).await, 404);
    assert_eq!(grants().await, 2);
}
