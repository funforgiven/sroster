use crate::{db::App, history::record_report, telemetry::Previous};
use serde_json::json;

#[tokio::test]
async fn disconnect_retries_use_the_exact_last_report_without_refreshing_presence() {
    use crate::{auth, router, tests::fixture};
    use axum::{body::Body, http::Request};
    use tower::ServiceExt;

    let (_tmp, app, _) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let now = chrono::Utc::now().timestamp();
    let last = now - 300;
    app.db(move |db| {
        db.execute(
            "UPDATE sroster_installation SET credential_digest=?1 WHERE id=1",
            [hash],
        )?;
        db.execute(
            "UPDATE sroster_character SET reported_at=?1,received_at=datetime(?1,'unixepoch')",
            [last],
        )?;
        Ok(())
    })
    .await
    .unwrap();

    let service = router(app.clone());
    let id = uuid::Uuid::new_v4();
    let send = async |at: i64, kind: &str, label: Option<&str>| {
        let body = json!({"server":"Legion","name":"Blade","at":at,
            "events":[{"id":id,"at":now,"kind":kind,"label":label}]});
        let req = Request::post("/v1/events")
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        service.clone().oneshot(req).await.unwrap().status()
    };
    assert_eq!(send(last - 1, "game_disconnect", None).await, 409);
    assert_eq!(send(last, "back_in_game", None).await, 400);
    assert_eq!(send(last, "hunter", Some("Fixture trader")).await, 400);
    assert_eq!(
        send(last, "game_disconnect", Some("Unexpected label")).await,
        400
    );
    assert_eq!(send(last, "game_disconnect", None).await, 204);
    assert_eq!(send(last, "game_disconnect", None).await, 204);
    app.db(move |db| {
        assert_eq!(
            db.query_row(
                "SELECT unixepoch(received_at) FROM sroster_character",
                [],
                |r| r.get::<_, i64>(0)
            )?,
            last
        );
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM gameplay_alerts WHERE kind='game_disconnect'",
                [],
                |r| r.get::<_, i64>(0)
            )?,
            1
        );
        db.execute(
            "UPDATE sroster_installation SET revoked_at=CURRENT_TIMESTAMP WHERE id=1",
            [],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(send(last, "game_disconnect", None).await, 401);
}

#[tokio::test]
async fn adjacent_level_durations_require_uninterrupted_observations_in_the_same_progression() {
    let temp = tempfile::tempdir().unwrap();
    let app = App::new(
        temp.path().join("levels.db"),
        "http://localhost:8000".into(),
    )
    .await
    .unwrap();
    app.db(|db|{
        db.execute_batch("INSERT INTO sroster_player VALUES(1,'test','owner','Owner','owner');
            INSERT INTO sroster_installation VALUES(1,'PC','hash',CURRENT_TIMESTAMP,NULL,1);
            INSERT INTO sroster_character VALUES(1,'Server','Name',0,CURRENT_TIMESTAMP,'{}','[]',1,1,NULL);")?;
        let mut old=None;
        let mut record=|at,level,job_level,job:&str|{
            let value=json!({"level":level,"job_level":job_level,"job_type":job});
            record_report(db,1,None,at,at,old.as_ref(),&value)?;
            old=Some(Previous{at,received:at,level:Some(level),job_level:Some(job_level),job_type:Some(job.to_owned()),..Default::default()});
            Ok::<_,crate::db::ApiError>(())
        };
        record(100,20,2,"Hunter")?;
        record(120,21,3,"Hunter")?;
        record(140,22,3,"Hunter")?;
        record(160,22,4,"Hunter")?;
        record(180,21,4,"Hunter")?;
        record(200,22,5,"Trader")?;
        record(300,23,6,"Trader")?;
        record(320,24,7,"Trader")?;
        record(340,25,8,"Trader")?;
        let results=db.prepare("SELECT e.at,e.kind,t.elapsed FROM character_events e JOIN character_level_times t ON t.event=e.id ORDER BY e.at,e.kind")?
            .query_map([],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?,r.get::<_,i64>(2)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        assert_eq!(results,vec![(140,"level_up".into(),20),(160,"job_level_up".into(),40),
            (340,"job_level_up".into(),20),(340,"level_up".into(),20)]);
        Ok(())
    }).await.unwrap();
}
