use crate::{auth, router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use serde_json::{Value, json};
use tower::ServiceExt;

#[tokio::test]
async fn map_frame_belongs_to_one_matching_report_and_current_grant() {
    let (_temp, app, session) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let hash = auth::digest(&credential);
    let at = chrono::Utc::now().timestamp();
    app.db(move |db| {
        db.execute(
            "UPDATE sroster_installation SET credential_digest=?1 WHERE id=1",
            [hash],
        )?;
        db.execute(
            "UPDATE sroster_character SET reported_at=?1 WHERE id=1",
            [at],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    let api = router(app.clone());
    let publish = |at, name, layers| {
        Request::post("/v1/map")
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(
                json!({"at":at,"server":"Legion","name":name,"layers":layers}).to_string(),
            ))
            .unwrap()
    };
    let read = || {
        Request::get("/api/characters/1/nearby")
            .header("cookie", format!("sroster_session={session}"))
            .body(Body::empty())
            .unwrap()
    };
    let marker = json!({"name":"Wolf","region":1,"x":3,"y":4,"debug":"private fixture"});
    let layers = json!({"monsters":[marker],"npcs":null,"drops":[]});
    for request in [
        publish(at - 1, "Blade", layers.clone()),
        publish(at, "Other", layers.clone()),
    ] {
        assert_eq!(api.clone().oneshot(request).await.unwrap().status(), 409);
    }
    assert_eq!(
        api.clone()
            .oneshot(publish(at, "Blade", json!({"monsters":vec![marker;129]})))
            .await
            .unwrap()
            .status(),
        400
    );
    assert_eq!(
        api.clone()
            .oneshot(publish(at, "Blade", layers))
            .await
            .unwrap()
            .status(),
        204
    );
    assert_eq!(
        api.clone()
            .oneshot(publish(at, "Blade", json!({"monsters":[]})))
            .await
            .unwrap()
            .status(),
        204
    );
    let reply = api.clone().oneshot(read()).await.unwrap();
    let frame: Value =
        serde_json::from_slice(&to_bytes(reply.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(frame["layers"]["monsters"][0]["name"], "Wolf");
    assert!(!frame.to_string().contains("private fixture"));
    assert_eq!(frame["layers"]["drops"], json!([]));
    assert!(frame["layers"]["npcs"].is_null());
    app.db(|db| {
        db.execute("UPDATE sroster_character SET reported_at=reported_at+1", [])?;
        Ok(())
    })
    .await
    .unwrap();
    let reply = api.clone().oneshot(read()).await.unwrap();
    let frame: Value =
        serde_json::from_slice(&to_bytes(reply.into_body(), 4096).await.unwrap()).unwrap();
    assert!(frame["layers"].is_null());
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(api.oneshot(read()).await.unwrap().status(), 404);
}

#[tokio::test]
async fn personal_map_layers_merge_independent_changes_and_require_an_unlocked_writer() {
    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let owner_hash = auth::digest(&owner);
    app.db(move |db| {
        db.execute(
            "INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)",
            [owner_hash],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    let api = router(app.clone());
    let get = async |session: &str| {
        let reply = api
            .clone()
            .oneshot(
                Request::get("/api/map/preferences")
                    .header("cookie", format!("sroster_session={session}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = reply.status();
        let body: Value =
            serde_json::from_slice(&to_bytes(reply.into_body(), 4096).await.unwrap()).unwrap();
        (status, body)
    };
    let set = async |layer: &str, visible: bool, csrf: &str| {
        api.clone()
            .oneshot(
                Request::put(format!("/api/map/preferences/{layer}"))
                    .header("cookie", format!("sroster_session={friend}"))
                    .header("x-csrf-token", csrf)
                    .header("content-type", "application/json")
                    .body(Body::from(json!({"visible":visible}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap()
            .status()
    };
    assert_eq!(get("").await.0, 401);
    assert_eq!(get(&friend).await.1["hidden"], json!([]));
    assert_eq!(set("monsters", false, "bad").await, 403);
    assert_eq!(set("unknown", false, "fixture-csrf").await, 400);
    let (a, b) = tokio::join!(
        set("monsters", false, "fixture-csrf"),
        set("names", false, "fixture-csrf")
    );
    assert_eq!(a, 200);
    assert_eq!(b, 200);
    assert_eq!(set("names", false, "fixture-csrf").await, 200);
    assert_eq!(get(&friend).await.1["hidden"], json!(["monsters", "names"]));
    assert_eq!(get(&owner).await.1["hidden"], json!([]));
    assert_eq!(set("monsters", true, "fixture-csrf").await, 200);
    assert_eq!(get(&friend).await.1["hidden"], json!(["names"]));
    app.db(|db| {
        db.execute(
            "INSERT INTO dashboard_pins(player,encoded) VALUES(2,'test')",
            [],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(get(&friend).await.0, 200);
    assert_eq!(set("names", true, "fixture-csrf").await, 423);
}
