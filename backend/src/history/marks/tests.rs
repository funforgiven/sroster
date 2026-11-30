use crate::{auth, router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::{Method, Request},
};
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

#[tokio::test]
async fn private_marks_pin_accounts_events_and_direct_access() {
    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let hash = auth::digest(&owner);
    app.db(move |db| {
        db.execute(
            "INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)",
            [hash],
        )?;
        db.execute_batch(
            "INSERT INTO character_events(character,event_key,at,kind,label)
            VALUES(1,'early',unixepoch()+75,'drop','Already received');",
        )?;
        Ok(())
    })
    .await
    .unwrap();
    let api = router(app.clone());
    let call = async |session: &str, method: Method, path: &str, body: Option<Value>| {
        let req = Request::builder()
            .method(method)
            .uri(path)
            .header("cookie", format!("sroster_session={session}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(body.map(|v| v.to_string()).unwrap_or_default()))
            .unwrap();
        let reply = api.clone().oneshot(req).await.unwrap();
        let status = reply.status();
        let body = to_bytes(reply.into_body(), 16384).await.unwrap();
        let data: Value = if body.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&body).unwrap()
        };
        (status, data)
    };
    let route = "/api/history/marks";
    let id = Uuid::new_v4();
    let mark = json!({"id":id,"name":"Hunt","characters":[1]});
    let mut invalid = mark.clone();
    invalid["characters"] = json!([1, 999]);
    assert_eq!(
        call(&friend, Method::POST, route, Some(invalid)).await.0,
        404
    );
    assert_eq!(
        call(&friend, Method::GET, route, None).await.1["marks"],
        json!([])
    );
    let (status, made) = call(&friend, Method::POST, route, Some(mark.clone())).await;
    assert_eq!(status, 201);
    assert_eq!(
        call(&friend, Method::POST, route, Some(mark.clone())).await,
        (200u16.try_into().unwrap(), made.clone())
    );
    let at = made["at"].as_i64().unwrap();
    app.db(move |db| {
        db.execute(
            "INSERT INTO character_events(character,event_key,at,kind,label)
          VALUES(1,'same',?1,'rare_drop','After marking'),
                (1,'delayed',?1-1,'drop','Before marking'),
                (1,'other',?1,'death',null)",
            [at],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    let url = format!("/api/history?mark={id}&kind=drops");
    let path = format!("{route}/{id}");
    let (_, events) = call(&friend, Method::GET, &url, None).await;
    assert_eq!(events["events"].as_array().unwrap().len(), 1);
    assert_eq!(events["events"][0]["label"], "After marking");
    assert_eq!(call(&owner, Method::GET, &url, None).await.0, 404);
    assert_eq!(call(&owner, Method::DELETE, &path, None).await.0, 404);
    assert_eq!(
        call(&friend, Method::GET, route, None).await.1["marks"][0]["characters"][0]["id"],
        1
    );
    app.db(|db| {
        db.execute_batch(
            "INSERT INTO sroster_gameaccount VALUES(7,'Legion',22,1);
        UPDATE sroster_character SET account_id=7 WHERE id=1;",
        )?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(call(&friend, Method::GET, &url, None).await.0, 404);
    assert_eq!(
        call(&friend, Method::GET, route, None).await.1["marks"],
        json!([])
    );
    assert_eq!(call(&friend, Method::DELETE, &path, None).await.0, 204);
    let (_, all) = call(
        &owner,
        Method::GET,
        "/api/history?range=all&kind=drops",
        None,
    )
    .await;
    assert_eq!(all["events"].as_array().unwrap().len(), 3);
}
