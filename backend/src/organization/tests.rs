use super::*;
use crate::{router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use serde_json::{Value, json};
use tower::ServiceExt;

#[tokio::test]
async fn personal_grouping_preserves_order_without_expanding_access() {
    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let hash = auth::digest(&owner);
    app.db(move|db|{
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)",[hash])?;
        db.execute_batch("INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES(2,'Bard','Legion',1,1,CURRENT_TIMESTAMP,unixepoch(),'{}','[]')")?;
        Ok(())}).await.unwrap();
    let api = router(app.clone());
    let path = "/api/roster/organization";
    let put = |token: &str, data: &Value| {
        Request::put(path)
            .header("content-type", "application/json")
            .header("cookie", format!("sroster_session={token}"))
            .header("x-csrf-token", "fixture-csrf")
            .body(Body::from(data.to_string()))
            .unwrap()
    };
    let get = |token: &str| {
        Request::get(path)
            .header("cookie", format!("sroster_session={token}"))
            .body(Body::empty())
            .unwrap()
    };
    async fn body(r: axum::response::Response) -> Value {
        serde_json::from_slice(&to_bytes(r.into_body(), 4096).await.unwrap()).unwrap()
    }
    let group = Uuid::new_v4();
    let mut org = json!({"revision":0,"order":[2,1],"groups":[{"id":group,"name":" Camp ","members":[1,2],"collapsed":false}]});
    assert_eq!(
        api.clone()
            .oneshot(put(&friend, &org))
            .await
            .unwrap()
            .status(),
        404
    );
    let saved = body(api.clone().oneshot(put(&owner, &org)).await.unwrap()).await;
    assert_eq!(saved["groups"][0]["name"], "Camp");
    assert_eq!(saved["order"], json!([2, 1]));
    assert_eq!(
        api.clone()
            .oneshot(put(&owner, &org))
            .await
            .unwrap()
            .status(),
        409
    );
    assert_eq!(
        body(api.clone().oneshot(get(&owner)).await.unwrap()).await,
        saved
    );
    assert_eq!(
        body(api.clone().oneshot(get(&friend)).await.unwrap()).await["groups"],
        json!([])
    );
    org["order"] = json!([1]);
    org["groups"][0]["members"] = json!([1]);
    org["groups"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":Uuid::new_v4(),"name":"Other","members":[1],"collapsed":false}));
    assert_eq!(
        api.clone()
            .oneshot(put(&friend, &org))
            .await
            .unwrap()
            .status(),
        400
    );
    org["groups"][1]["members"] = json!([]);
    assert_eq!(
        api.clone()
            .oneshot(put(&friend, &org))
            .await
            .unwrap()
            .status(),
        200
    );
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        Ok(())
    })
    .await
    .unwrap();
    let revoked = body(api.clone().oneshot(get(&friend)).await.unwrap()).await;
    assert_eq!(revoked["order"], json!([]));
    assert_eq!(revoked["groups"][0]["members"], json!([]));
    let deleted = json!({"revision":1,"order":[],"groups":[]});
    assert_eq!(
        api.clone()
            .oneshot(put(&owner, &deleted))
            .await
            .unwrap()
            .status(),
        200
    );
    let party = body(
        api.oneshot(
            Request::get("/api/party")
                .header("cookie", format!("sroster_session={owner}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap(),
    )
    .await;
    assert_eq!(party["members"].as_array().unwrap().len(), 2);
}
