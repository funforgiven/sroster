use crate::{auth, router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

#[tokio::test]
async fn all_accounts_grant_tracks_new_accounts_and_rechecks_permissions_at_dispatch() {
    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let credential = format!("sroster_{}", auth::random());
    let owner_hash = auth::digest(&owner);
    let credential_hash = auth::digest(&credential);
    let friend_code = Uuid::new_v4().simple().to_string();
    let saved_code = friend_code.clone();
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [owner_hash])?;
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [credential_hash])?;
        db.execute("UPDATE sroster_player SET friend_code=?1 WHERE id=2", [saved_code])?;
        db.execute_batch(r#"
            INSERT INTO sroster_player VALUES(3,'issuer','other','Unrelated','3333');
            INSERT INTO sroster_gameaccount VALUES(1,'Legion',81,1),(2,'Legion',82,3);
            UPDATE sroster_character SET account_id=1 WHERE id=1;
            INSERT INTO player_nicknames VALUES(2,'Fixture nickname');
            INSERT INTO sroster_installation VALUES(2,'Other publisher','independent',CURRENT_TIMESTAMP,NULL,3);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,account_id,received_at,reported_at,latest,xp_samples)
                VALUES(20,'Unassigned','Legion',1,1,NULL,CURRENT_TIMESTAMP,unixepoch(),'{}','[]'),
                      (21,'Other owner','Legion',3,2,2,CURRENT_TIMESTAMP,unixepoch(),'{}','[]');
            INSERT INTO sroster_friendgrant(access,character_id,grantee_id) VALUES('read',21,1);
        "#)?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let web = async |session: &str, path: &str, data: Option<Value>| {
        let request = if data.is_some() {
            Request::post(path)
        } else {
            Request::get(path)
        };
        let response = api
            .clone()
            .oneshot(
                request
                    .header("cookie", format!("sroster_session={session}"))
                    .header("x-csrf-token", "fixture-csrf")
                    .header("content-type", "application/json")
                    .body(data.map_or_else(Body::empty, |value| Body::from(value.to_string())))
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        let body = to_bytes(response.into_body(), 65536).await.unwrap();
        (
            status,
            serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null),
        )
    };
    let publisher = async |path: &str, data: Value| {
        let response = api
            .clone()
            .oneshot(
                Request::post(path)
                    .header("authorization", format!("Bearer {credential}"))
                    .header("content-type", "application/json")
                    .body(Body::from(data.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        let body = to_bytes(response.into_body(), 65536).await.unwrap();
        (
            status,
            serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null),
        )
    };
    let broad = |access, confirm| {
        json!({"scope":"all_accounts","access":access,"targets":[],
        "confirm_all_accounts":confirm,"friend_code":friend_code,"duration_seconds":3600})
    };
    let command = || json!({"action":"start_bot","request_id":Uuid::new_v4()});
    let origin = json!({"server":"Legion","name":"Future account"});
    assert_eq!(
        web(
            &owner,
            "/api/grants/recipient",
            Some(json!({"friend_code":friend_code}))
        )
        .await
        .1["recipient"],
        "Fixture nickname"
    );
    assert_eq!(
        web(&owner, "/api/grants", Some(broad("read", false)))
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    let mut wrong = broad("read", true);
    wrong["targets"] = json!([3]);
    assert_eq!(
        web(&owner, "/api/grants", Some(wrong)).await.0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        web(&owner, "/api/grants", Some(broad("read", true)))
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    let report = json!({"server":"Legion","name":"Future account","game_account_id":813,
        "version":1,"at":chrono::Utc::now().timestamp(),"level":42,"bot_controls":true});
    assert_eq!(
        publisher("/v1/report", report).await.0,
        StatusCode::NO_CONTENT
    );
    let grants = web(&friend, "/api/grants/received", None).await.1;
    let active = &grants["grants"][1];
    assert_eq!(active["scope"], "all_accounts");
    assert_eq!(active["characters"].as_array().unwrap().len(), 2);
    let new = active["characters"][1]["id"].as_i64().unwrap();
    let path = format!("/api/characters/{new}");
    let commands = format!("{path}/commands");
    assert_eq!(web(&friend, &path, None).await.1["access"], "read");
    assert_eq!(
        web(&friend, "/api/characters/20", None).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        web(&friend, "/api/characters/21", None).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        web(&friend, &commands, Some(command())).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        web(&owner, "/api/grants", Some(broad("play", true)))
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(web(&friend, &path, None).await.1["access"], "play");
    assert_eq!(
        web(&friend, &format!("{path}/links"), None).await.0,
        StatusCode::NOT_FOUND
    );
    let revoke = format!("/api/grants/{}/revoke", active["id"].as_i64().unwrap());
    assert_eq!(
        web(&friend, &revoke, Some(json!({}))).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        web(&friend, &commands, Some(command())).await.0,
        StatusCode::ACCEPTED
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
    assert!(publisher("/v1/commands/next", origin.clone()).await.1["command"].is_null());
    assert_eq!(web(&friend, &path, None).await.0, StatusCode::NOT_FOUND);
    assert_eq!(
        web(&friend, "/api/characters/1", None).await.1["access"],
        "read"
    );
    assert_eq!(
        web(&owner, "/api/grants", Some(broad("play", true)))
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        web(&friend, &commands, Some(command())).await.0,
        StatusCode::ACCEPTED
    );
    assert_eq!(
        publisher("/v1/commands/next", origin).await.1["command"]["action"],
        "start_bot"
    );
    assert_eq!(
        web(&owner, &revoke, Some(json!({}))).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(web(&friend, &path, None).await.0, StatusCode::NOT_FOUND);
}
