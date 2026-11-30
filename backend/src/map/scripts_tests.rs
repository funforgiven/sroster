use crate::{auth, router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use serde_json::{Value, json};
use tower::ServiceExt;

#[tokio::test]
async fn script_libraries_follow_the_player_and_server_and_recheck_each_grant() {
    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let hash = auth::digest(&owner);
    app.db(move |db|{
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'csrf',unixepoch()+600)",[hash])?;
        db.execute_batch("INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES(2,'Second','Legion',1,1,CURRENT_TIMESTAMP,0,'{}','[]'),(3,'Blade','Elsewhere',1,1,CURRENT_TIMESTAMP,0,'{}','[]');")?;
        Ok(())
    }).await.unwrap();
    let service = router(app.clone());
    let call = async |method: &str, path: &str, token: &str, csrf: &str, body: Value| {
        let req = Request::builder()
            .method(method)
            .uri(format!("/api/characters/{path}"))
            .header("cookie", format!("sroster_session={token}"))
            .header("x-csrf-token", csrf)
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let resp = service.clone().oneshot(req).await.unwrap();
        let status = resp.status();
        let bytes = to_bytes(resp.into_body(), 131072).await.unwrap();
        (
            status,
            serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null),
        )
    };
    let draft = json!({"name":"Rally","script":"walk,0,0,0\r\nwait,5000\r\nwalk,30,40,0\r\n"});
    let (a, b) = tokio::join!(
        call("POST", "1/routes", &owner, "csrf", draft.clone()),
        call("POST", "2/routes", &owner, "csrf", draft.clone())
    );
    assert_eq!(a, b);
    assert_eq!(a.0, 200);
    let id = a.1["id"].as_i64().unwrap();
    let path = |c| format!("{c}/routes/{id}");
    assert_eq!(
        call("GET", &path(2), &owner, "", Value::Null).await.1["script"],
        draft["script"]
    );
    for (c, session) in [(3, &owner), (1, &friend), (2, &friend)] {
        assert_eq!(call("GET", &path(c), session, "", Value::Null).await.0, 404);
    }
    let other = call("GET", "1/routes", &friend, "", Value::Null).await;
    assert_eq!(other.1, json!({"server":"Legion","scripts":[]}));
    assert_eq!(
        call("GET", "3/routes", &owner, "", Value::Null).await.1["scripts"],
        json!([])
    );
    let list = call("GET", "2/routes", &owner, "", Value::Null).await.1;
    assert_eq!(list["scripts"][0]["name"], "Rally");
    assert!(list["scripts"][0].get("script").is_none());
    assert_eq!(
        call(
            "POST",
            "1/routes",
            &owner,
            "csrf",
            json!({"name":"Rally","script":"walk,1,2,3"})
        )
        .await
        .0,
        409
    );
    assert_eq!(
        call(
            "POST",
            "1/routes",
            &owner,
            "csrf",
            json!({"name":"Bad","script":"wait,1"})
        )
        .await
        .0,
        400
    );
    assert_eq!(
        call("DELETE", &path(1), &owner, "wrong", Value::Null)
            .await
            .0,
        403
    );
    assert_eq!(
        call("DELETE", &path(1), &friend, "fixture-csrf", Value::Null)
            .await
            .0,
        404
    );
    let (status, entry) = call("POST", "1/routes", &friend, "fixture-csrf", draft.clone()).await;
    assert_eq!(status, 200);
    let personal = format!("1/routes/{}", entry["id"]);
    app.db(|db| {
        db.execute(
            "INSERT INTO dashboard_pins(player,encoded) VALUES(2,'fixture')",
            [],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(
        call("GET", &personal, &friend, "", Value::Null).await.0,
        200
    );
    assert_eq!(
        call("DELETE", &personal, &friend, "fixture-csrf", Value::Null)
            .await
            .0,
        423
    );
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(
        call("GET", &personal, &friend, "", Value::Null).await.0,
        404
    );
    assert_eq!(
        call("GET", "1/routes", &friend, "", Value::Null).await.0,
        404
    );
    assert_eq!(
        call("DELETE", &path(2), &owner, "csrf", Value::Null)
            .await
            .0,
        204
    );
    let replacement = call("POST", "1/routes", &owner, "csrf", draft).await.1;
    assert_ne!(replacement["id"], id);
    assert_eq!(
        call("DELETE", &path(2), &owner, "csrf", Value::Null)
            .await
            .0,
        404
    );
    assert_eq!(call("GET", "1/routes", "", "", Value::Null).await.0, 401);
}
