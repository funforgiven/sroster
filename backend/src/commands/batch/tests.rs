use crate::{auth, router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

#[tokio::test]
async fn training_area_batches_use_each_current_profile_camp_and_revision() {
    let (_tmp, app, viewer) = fixture().await;
    let field = "a".repeat(64);
    let inactive = "b".repeat(64);
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let report = json!({"bot_controls":true,"profile":"","camp":"Field",
        "training_area_options":["Field","Forest"],"training_area_revision":field});
    let second = json!({"bot_controls":true,"profile":"Support",
        "training_area_options":["Forest"],"training_area_revision":inactive});
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
        db.execute("UPDATE sroster_character SET latest=?1 WHERE id=1", [report.to_string()])?;
        db.execute("INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES(2,'Bard','Legion',1,1,CURRENT_TIMESTAMP,unixepoch(),?1,'[]')", [second.to_string()])?;
        db.execute("INSERT INTO sroster_friendgrant(access,character_id,grantee_id) VALUES('play',2,2)", [])?;
        Ok(())
    }).await.unwrap();
    let service = router(app.clone());
    let publish_request = async |path: &str, data: Value| {
        service.clone().oneshot(Request::post(path)
            .header("cookie", format!("sroster_session={viewer}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(data.to_string())).unwrap()).await.unwrap()
    };
    let claim = async |name: &str| {
        let res = service.clone().oneshot(Request::post("/v1/commands/next")
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(json!({"server":"Legion","name":name}).to_string())).unwrap()).await.unwrap();
        assert_eq!(res.status(), 200);
        let body = to_bytes(res.into_body(), 10000).await.unwrap();
        serde_json::from_slice::<Value>(&body).unwrap()["command"].clone()
    };
    let targets = json!([{"character":1,"request_id":Uuid::new_v4(),
        "parameters":{"expected_profile":"","expected_camp":"Field","revision":"a".repeat(64),"area":"Forest"}},
        {"character":2,"request_id":Uuid::new_v4(),
        "parameters":{"expected_profile":"Support","expected_camp":null,"revision":"b".repeat(64),"area":"Forest"}}]);
    let batch = "/api/commands/batch";
    let single = "/api/characters/1/commands";
    let action = "set_training_area";
    let data = json!({"action":action,"targets":targets});
    assert_eq!(publish_request(batch, data.clone()).await.status(), 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();

    let mut stale = data.clone();
    stale["targets"][1]["parameters"]["revision"] = json!("c".repeat(64));
    assert_eq!(publish_request(batch, stale).await.status(), 409);
    assert!(claim("Blade").await.is_null());
    let no_change = json!({"action":action,"request_id":Uuid::new_v4(),
        "parameters":{"expected_profile":"","expected_camp":"Field","revision":"a".repeat(64),"area":"Field"}});
    assert_eq!(publish_request(single, no_change).await.status(), 400);
    let accepted = publish_request(batch, data.clone()).await;
    assert_eq!(accepted.status(), 202);
    let replay = publish_request(batch, data).await;
    assert_eq!(replay.status(), 202);
    assert_eq!(to_bytes(accepted.into_body(), 10000).await.unwrap(),
        to_bytes(replay.into_body(), 10000).await.unwrap());

    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.training_area_revision',?1) WHERE id=2", ["d".repeat(64)])?;
        Ok(())
    }).await.unwrap();
    let blade = claim("Blade").await;
    assert_eq!(blade["action"], action);
    assert_eq!(blade["parameters"]["area"], "Forest");
    assert_eq!(blade["parameters"]["expected_camp"], "Field");
    assert!(claim("Bard").await.is_null());
    app.db(|db| {
        assert!(db.prepare("SELECT 1 FROM gameplay_commands WHERE target=2 AND status='cancelled'")?.exists([])?);
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn profile_batches_validate_targets_atomically_and_cancel_a_changed_profile_at_claim() {
    let (_tmp, app, viewer) = fixture().await;
    let credential = format!("sroster_{}",auth::random());
    let digest = auth::digest(&credential);
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1",[digest])?;
        db.execute_batch(r#"
            UPDATE sroster_character SET latest='{"bot_controls":true,"profile":"Camp","available_profiles":["","Camp","Town"]}' WHERE id=1;
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
              VALUES(2,'Bard','Legion',1,1,CURRENT_TIMESTAMP,unixepoch(),
                '{"bot_controls":true,"profile":"Desk","available_profiles":["","Desk","Town"]}','[]');
            INSERT INTO sroster_friendgrant(access,character_id,grantee_id) VALUES('play',2,2);
        "#)?;
        Ok(())
    }).await.unwrap();
    let service = router(app.clone());
    let send = async |data: Value| {
        let response = service.clone().oneshot(
            Request::post("/api/commands/batch")
                .header("cookie",format!("sroster_session={viewer}"))
                .header("x-csrf-token","fixture-csrf")
                .header("content-type","application/json")
                .body(Body::from(data.to_string())).unwrap()
        ).await.unwrap();
        let status = response.status();
        let body = to_bytes(response.into_body(),10000).await.unwrap();
        (status,serde_json::from_slice::<Value>(&body).unwrap())
    };
    let claim = async |name: &str| {
        let response = service.clone().oneshot(
            Request::post("/v1/commands/next")
                .header("authorization",format!("Bearer {credential}"))
                .header("content-type","application/json")
                .body(Body::from(json!({"server":"Legion","name":name}).to_string())).unwrap()
        ).await.unwrap();
        assert_eq!(response.status(),200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(),10000).await.unwrap()).unwrap()["command"].clone()
    };
    let request = |second_expected: &str| json!({"action":"set_profile","targets":[
        {"character":1,"request_id":Uuid::new_v4(),"parameters":{"expected_profile":"Camp","profile":""}},
        {"character":2,"request_id":Uuid::new_v4(),"parameters":{"expected_profile":second_expected,"profile":""}},
    ]});
    assert_eq!(send(request("Desk")).await.0,404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1",[])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(send(request("stale")).await.0,409);
    assert!(claim("Blade").await.is_null());
    let mut invalid = request("Desk");
    invalid["targets"][1]["parameters"]["profile"] = json!("../outside");
    assert_eq!(send(invalid).await.0,400);
    let valid = request("Desk");
    let (status, receipts) = send(valid.clone()).await;
    assert_eq!(status,202);
    assert_eq!(send(valid).await.1,receipts);
    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.profile','Other') WHERE id=2",[])?;
        Ok(())
    }).await.unwrap();
    let blade = claim("Blade").await;
    assert_eq!(blade["action"],"set_profile");
    assert_eq!(blade["parameters"],json!({"expected_profile":"Camp","profile":""}));
    assert!(claim("Bard").await.is_null());
    app.db(|db| {
        assert!(db.prepare("SELECT 1 FROM gameplay_commands WHERE target=2 AND status='cancelled'")?.exists([])?);
        Ok(())
    }).await.unwrap();
}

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
