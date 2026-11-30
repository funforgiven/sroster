use crate::{auth, router, tests::fixture};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::Request,
};
use serde_json::{Value, json};
use tower::ServiceExt;

async fn player(
    api: &Router,
    session: &str,
    method: &str,
    path: &str,
    data: Value,
) -> (u16, Value) {
    let response = api
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header("cookie", format!("sroster_session={session}"))
                .header("x-csrf-token", "fixture-csrf")
                .header("content-type", "application/json")
                .body(Body::from(data.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status().as_u16();
    let bytes = to_bytes(response.into_body(), 32000).await.unwrap();
    (
        status,
        if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).unwrap()
        },
    )
}

async fn publish(api: &Router, token: &str, path: &str, data: Value) -> u16 {
    api.clone()
        .oneshot(
            Request::post(path)
                .header("authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(Body::from(data.to_string()))
                .unwrap(),
        )
        .await
        .unwrap()
        .status()
        .as_u16()
}

#[tokio::test]
async fn only_reviewed_new_characters_reach_the_roster_and_shared_accounts() {
    let (_dir, app, friend) = fixture().await;
    let api = router(app.clone());
    let owner = auth::random();
    let credential = format!("sroster_{}", auth::random());
    let owner_hash = auth::digest(&owner);
    let publisher_hash = auth::digest(&credential);
    app.db(move |db| {
        db.execute(
            "INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)",
            [owner_hash],
        )?;
        db.execute(
            "UPDATE sroster_installation SET credential_digest=?1",
            [publisher_hash],
        )?;
        db.execute_batch(
            "INSERT INTO sroster_gameaccount VALUES(1,'Legion',123,1);
            UPDATE sroster_character SET account_id=1,reported_at=unixepoch()-20 WHERE id=1;
            INSERT INTO sroster_friendgrant(access,account_id,grantee_id) VALUES('play',1,2);",
        )?;
        Ok(())
    })
    .await
    .unwrap();
    let now = chrono::Utc::now().timestamp();
    let report = |name: &str, account: i64| {
        json!({"version":1,"name":name,"server":"Legion","level":21,"at":now,
        "game_account_id":account,"gold":25000,"inventory":[{"slot":13,"name":"Fixture item"}]})
    };
    let path = "/api/admissions";
    let (_, initial) = player(&api, &owner, "GET", path, Value::Null).await;
    assert_eq!(initial, json!({"ask_first":false,"characters":[]}));
    assert_eq!(
        player(&api, &owner, "PUT", path, json!({"ask_first":true}))
            .await
            .0,
        204
    );
    assert_eq!(
        publish(&api, &credential, "/v1/report", report("Blade", 123)).await,
        204
    );
    for _ in 0..2 {
        assert_eq!(
            publish(&api, &credential, "/v1/report", report("Storage", 456)).await,
            403
        );
    }
    let (_, pending) = player(&api, &owner, "GET", path, Value::Null).await;
    assert_eq!(pending["characters"].as_array().unwrap().len(), 1);
    let info = &pending["characters"][0];
    assert_eq!(info["state"], "pending");
    assert!(info.get("gold").is_none() && info.get("game_account").is_none());
    let old = format!("{path}/{}", info["id"].as_str().unwrap());
    let approve = json!({"expected":"pending","action":"approve"});
    assert_eq!(
        player(&api, &friend, "PUT", &old, approve.clone()).await.0,
        404
    );
    assert_eq!(
        player(&api, &friend, "GET", path, Value::Null).await.1["characters"],
        json!([])
    );
    assert_eq!(
        publish(
            &api,
            &credential,
            "/v1/containers",
            json!({"name":"Storage","server":"Legion","at":now,"containers":{"storage":{"size":8,"items":[]}}})
        )
        .await,
        409
    );
    app.db(|db| {
        assert_eq!(
            db.query_row("SELECT count(*) FROM sroster_gameaccount", [], |r| r
                .get::<_, i64>(0))?,
            1
        );
        assert_eq!(
            db.query_row("SELECT count(*) FROM sroster_character", [], |r| r
                .get::<_, i64>(0))?,
            1
        );
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(
        player(&api, &owner, "PUT", &old, approve.clone()).await.0,
        204
    );
    // The approved source changed Silkroad accounts before sending a fresh report.
    assert_eq!(
        publish(&api, &credential, "/v1/report", report("Storage", 123)).await,
        403
    );
    assert_eq!(
        player(&api, &owner, "PUT", &old, approve.clone()).await.0,
        404
    );
    let (_, pending) = player(&api, &owner, "GET", path, Value::Null).await;
    let new = format!(
        "{path}/{}",
        pending["characters"][0]["id"].as_str().unwrap()
    );
    assert_ne!(old, new);
    let (_, roster) = player(&api, &friend, "GET", "/api/party", Value::Null).await;
    assert_eq!(roster["members"].as_array().unwrap().len(), 1);
    assert_eq!(
        player(
            &api,
            &owner,
            "PUT",
            &new,
            json!({"expected":"pending","action":"ignore"})
        )
        .await
        .0,
        204
    );
    assert_eq!(player(&api, &owner, "PUT", &new, approve).await.0, 409);
    assert_eq!(
        player(&api, &owner, "PUT", path, json!({"ask_first":false}))
            .await
            .0,
        204
    );
    assert_eq!(
        publish(&api, &credential, "/v1/report", report("Storage", 123)).await,
        403
    );
    assert_eq!(
        player(
            &api,
            &owner,
            "PUT",
            &new,
            json!({"expected":"ignored","action":"reconsider"})
        )
        .await
        .0,
        204
    );
    assert_eq!(
        player(&api, &owner, "PUT", path, json!({"ask_first":true}))
            .await
            .0,
        204
    );
    assert_eq!(
        publish(&api, &credential, "/v1/report", report("Storage", 123)).await,
        403
    );
    let (_, waiting) = player(&api, &owner, "GET", path, Value::Null).await;
    let current = format!(
        "{path}/{}",
        waiting["characters"][0]["id"].as_str().unwrap()
    );
    assert_eq!(
        player(
            &api,
            &owner,
            "PUT",
            &current,
            json!({"expected":"pending","action":"approve"})
        )
        .await
        .0,
        204
    );
    assert_eq!(
        publish(&api, &credential, "/v1/report", report("Storage", 123)).await,
        204
    );
    let events = json!({"server":"Legion","name":"Storage","at":now,"events":[
        {"id":uuid::Uuid::new_v4(),"at":now-1,"kind":"death"},
        {"id":uuid::Uuid::new_v4(),"at":now,"kind":"drop","label":"New drop"}]});
    assert_eq!(publish(&api, &credential, "/v1/events", events).await, 204);
    app.db(|db| {
        let kinds = db
            .prepare(
                "SELECT kind FROM character_events e JOIN sroster_character c ON e.character=c.id
            WHERE c.name='Storage' AND kind IN ('death','drop')",
            )?
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        assert_eq!(kinds, vec!["drop"]);
        Ok(())
    })
    .await
    .unwrap();
    let (_, roster) = player(&api, &friend, "GET", "/api/party", Value::Null).await;
    assert_eq!(roster["members"].as_array().unwrap().len(), 2);
    assert_eq!(
        player(&api, &owner, "GET", path, Value::Null).await.1["characters"],
        json!([])
    );
}
