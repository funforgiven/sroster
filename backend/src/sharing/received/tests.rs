use crate::{router, tests::fixture};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::Request,
};
use serde_json::{Value, json};
use tower::ServiceExt;

async fn grants(router: &Router, token: &str) -> Vec<Value> {
    let response = router
        .clone()
        .oneshot(
            Request::get("/api/grants/received")
                .header("cookie", format!("sroster_session={token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap();
    body["grants"].as_array().unwrap().clone()
}

#[tokio::test]
async fn recipients_see_each_active_scope_with_its_current_characters() {
    let (_temp, app, friend) = fixture().await;
    let api = router(app.clone());
    app.db(|db|{
        db.execute_batch("INSERT INTO player_nicknames VALUES(1,'Shared name');
            INSERT INTO sroster_gameaccount VALUES(1,'Legion',10001,1),(2,'Other',10002,1);
            UPDATE sroster_character SET account_id=1 WHERE id=1;
            INSERT INTO sroster_friendgrant(access,grantee_id,account_id) VALUES('play',2,1),('read',2,2);")?;
        Ok(())
    }).await.unwrap();
    let first = grants(&api, &friend).await;
    assert_eq!(first.len(), 3);
    assert_eq!(
        first[0],
        json!({"id":1,"owner":"Shared name","access":"read","scope":"character","server":"Legion",
        "expires_at":null,"permissions":[],"characters":[{"id":1,"name":"Blade"}]})
    );
    assert_eq!(first[1]["scope"], "account");
    assert_eq!(first[1]["access"], "play");
    assert_eq!(first[1]["characters"], first[0]["characters"]);
    assert_eq!(first[2]["server"], "Other");
    assert_eq!(first[2]["characters"], json!([]));
    app.db(|db|{
        db.execute_batch("INSERT INTO sroster_character(owner_id,installation_id,account_id,name,server,received_at,reported_at,latest,xp_samples)
            VALUES(1,1,1,'New arrival','Legion',CURRENT_TIMESTAMP,unixepoch(),'{}','[]'),
            (1,1,NULL,'Outside','Legion',CURRENT_TIMESTAMP,unixepoch(),'{}','[]');")?;
        Ok(())
    }).await.unwrap();
    let after = grants(&api, &friend).await;
    assert_eq!(
        after[1]["characters"],
        json!([{"id":1,"name":"Blade"},{"id":2,"name":"New arrival"}])
    );
    app.db(|db| {
        db.execute(
            "INSERT INTO friend_grant_expirations VALUES(2,unixepoch())",
            [],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    let expired = grants(&api, &friend).await;
    assert_eq!(expired, vec![first[0].clone(), first[2].clone()]);
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE id=1", [])?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(grants(&api, &friend).await, vec![first[2].clone()]);
}
