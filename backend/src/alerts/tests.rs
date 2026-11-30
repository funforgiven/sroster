use super::*;
use crate::{router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use tower::ServiceExt;

#[tokio::test]
async fn event_alerts_require_enabled_rules_and_current_access() {
    let (_temp, app, friend) = fixture().await;
    let owner = auth::random();
    let hash = auth::digest(&owner);
    app.db(move |db| {
        db.execute(
            "INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)",
            [hash],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    let api = router(app.clone());
    let req = |method: &str, path: &str, session: &str, body: Value| {
        Request::builder()
            .method(method)
            .uri(path)
            .header("cookie", format!("sroster_session={session}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    };
    async fn data(r: axum::response::Response) -> Value {
        serde_json::from_slice(&to_bytes(r.into_body(), 10000).await.unwrap()).unwrap()
    }
    let ingest = |at: i64, kind: &'static str| {
        app.db(move |db| {
            let tx = db.transaction()?;
            tx.execute(
                "INSERT INTO character_events(character,event_key,at,kind) VALUES(1,?1,?2,?3)",
                params![at.to_string(), at, kind],
            )?;
            let id = tx.last_insert_rowid();
            event(&tx, id, kind)?;
            event(&tx, id, kind)?;
            tx.commit()?;
            Ok(())
        })
    };
    ingest(100, "death").await.unwrap();
    let get = |session: &str| req("GET", "/api/alerts", session, Value::Null);
    assert_eq!(
        data(api.clone().oneshot(get(&owner)).await.unwrap()).await["unread"],
        1
    );
    assert_eq!(
        data(api.clone().oneshot(get(&friend)).await.unwrap()).await["unread"],
        0
    );
    let prefs =
        json!({"revision":0,"in_app":true,"shared":true,"kinds":["death","repeated_deaths"]});
    let save = |v| req("PUT", "/api/alerts/settings", &friend, v);
    assert_eq!(
        api.clone()
            .oneshot(save(prefs.clone()))
            .await
            .unwrap()
            .status(),
        200
    );
    assert_eq!(
        api.clone().oneshot(save(prefs)).await.unwrap().status(),
        409
    );
    ingest(400, "death").await.unwrap();
    ingest(500, "alchemy").await.unwrap();
    ingest(600, "death").await.unwrap();
    ingest(800, "death").await.unwrap();
    let recent = data(api.clone().oneshot(get(&friend)).await.unwrap()).await;
    assert_eq!(recent["unread"], 4);
    assert_eq!(
        recent["alerts"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["kind"] == "repeated_deaths")
            .count(),
        1
    );
    let mark = format!("/api/alerts/{}/read", recent["alerts"][0]["id"]);
    assert_eq!(
        api.clone()
            .oneshot(req("POST", &mark, &friend, json!({})))
            .await
            .unwrap()
            .status(),
        204
    );
    assert_eq!(
        api.clone()
            .oneshot(req("POST", &mark, &owner, json!({})))
            .await
            .unwrap()
            .status(),
        404
    );
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(
        data(api.clone().oneshot(get(&friend)).await.unwrap()).await["unread"],
        0
    );
    assert_eq!(
        api.clone()
            .oneshot(req("POST", &mark, &friend, json!({})))
            .await
            .unwrap()
            .status(),
        404
    );
    assert_eq!(
        api.clone()
            .oneshot(req("POST", "/api/alerts/test", &friend, json!({})))
            .await
            .unwrap()
            .status(),
        201
    );
    let test = data(api.clone().oneshot(get(&friend)).await.unwrap()).await;
    assert_eq!(test["alerts"][0]["kind"], "test");
    assert!(test["alerts"][0]["character"].is_null());
    assert_eq!(
        api.clone()
            .oneshot(save(
                json!({"revision":1,"in_app":false,"shared":true,"kinds":[]})
            ))
            .await
            .unwrap()
            .status(),
        200
    );
    assert_eq!(
        api.oneshot(req("POST", "/api/alerts/test", &friend, json!({})))
            .await
            .unwrap()
            .status(),
        409
    );
}

#[tokio::test]
async fn presence_alerts_rearm_on_reports_and_exclude_sroster_stops_and_revoked_installations() {
    use crate::telemetry::Previous;
    let (_tmp, app, _) = fixture().await;
    app.db(|db|{
        let previous = |at:i64|Previous{installation:Some(1),at,received:at,botting:Some(true),..Default::default()};
        presence::report(db,1,1,None,120,120,Some(&previous(100)),Some(false))?;
        presence::tick(db,210)?;
        let count=|db:&Connection,kind:&str|db.query_row("SELECT count(*) FROM gameplay_alerts WHERE kind=?1",[kind],|r|r.get::<_,i64>(0));
        assert_eq!(count(db,"observed_bot_stop")?,1); assert_eq!(count(db,"offline")?,0);
        presence::tick(db,211)?;presence::tick(db,212)?;
        assert_eq!(count(db,"offline")?,1);
        db.execute("INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,completed,expires)
            VALUES ('x','y',1,1,1,'stop_bot','done',290,300,350)",[])?;
        presence::report(db,1,1,None,310,310,Some(&previous(290)),Some(false))?;
        assert_eq!(count(db,"observed_bot_stop")?,1);
        presence::tick(db,401)?;assert_eq!(count(db,"offline")?,2);
        presence::report(db,1,1,None,445,445,Some(&previous(310)),Some(false))?;
        assert_eq!(count(db,"observed_bot_stop")?,1);
        db.execute("UPDATE sroster_installation SET revoked_at=CURRENT_TIMESTAMP",[])?;
        presence::tick(db,536)?;assert_eq!(count(db,"offline")?,2);
        Ok(())
    }).await.unwrap();
}
