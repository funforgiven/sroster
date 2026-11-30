use crate::{router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use serde_json::{Value, json};
use tower::ServiceExt;

#[tokio::test]
async fn statistics_separate_unobserved_buckets_accounts_and_mark_boundaries() {
    let (_tmp, app, friend) = fixture().await;
    let id = uuid::Uuid::new_v4();
    app.db(move |db| {
        db.execute_batch("INSERT INTO sroster_gameaccount VALUES(10,'Legion',10,1),(11,'Legion',11,1);
            UPDATE sroster_character SET account_id=10 WHERE id=1;")?;
        let mark=id.to_string();
        let at=chrono::Utc::now().timestamp()-600;
        db.execute("INSERT INTO history_marks VALUES(?1,2,'Hunt',?2)",rusqlite::params![mark,at])?;
        db.execute("INSERT INTO history_mark_targets(mark,character,account,last_report) VALUES(?1,1,10,?2)",rusqlite::params![mark,at+2])?;
        db.execute("INSERT INTO progress_intervals(character,account,at,since,level,levels_gain,sp_change,kills) VALUES
            (1,10,?1+2,?1-59,50,3.0,1000,101),(1,10,?1+22,?1-10,50,1.0,12,13),
            (1,10,?1+90,?1+30,51,0.05,10,3),(1,11,?1+91,?1+30,100,2.0,1000,100)",[at])?;
        db.execute("INSERT INTO gold_samples VALUES(1,10,?1+40,400)",[at])?;
        db.execute("INSERT INTO character_events(character,account,event_key,at,kind) VALUES
            (1,10,'same',?1,'rare_drop'),(1,10,'old',?1+10,'death'),(1,11,'foreign',?1+20,'death')",[at])?;
        db.execute("INSERT INTO history_mark_existing SELECT ?1,id FROM character_events WHERE event_key='old'",[mark])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let get = async |suffix: &str| {
        let reply = api
            .clone()
            .oneshot(
                Request::get(format!("/api/characters/1/statistics?{suffix}"))
                    .header("cookie", format!("sroster_session={friend}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = reply.status();
        let json: Value =
            serde_json::from_slice(&to_bytes(reply.into_body(), 100000).await.unwrap()).unwrap();
        (status, json)
    };
    let url = format!("mark={id}");
    let (status, data) = get(&url).await;
    assert_eq!(status, 200);
    assert_eq!(data["bucket_seconds"], 60);
    let buckets = data["buckets"].as_array().unwrap();
    assert_eq!(buckets[0]["samples"], 1);
    assert_eq!(buckets[0]["gold"], 400);
    assert_eq!(buckets[0]["sp_per_hour"], Value::Null);
    assert_eq!(buckets[0]["kills"], Value::Null);
    assert_eq!(buckets[0]["drops"], 1);
    assert_eq!(buckets[0]["rare_drops"], 1);
    assert_eq!(buckets[0]["deaths"], 0);
    assert_eq!(buckets[1]["level"], 51);
    assert_eq!(buckets[1]["xp_percent_per_hour"], json!(300.0));
    assert_eq!(buckets[1]["sp_per_hour"], json!(600.0));
    assert_eq!(buckets[1]["kills"], 3);
    assert_eq!(buckets[2]["deaths"], Value::Null);
    for (range, size) in [("6h", 72), ("24h", 96), ("7d", 84), ("30d", 120)] {
        assert_eq!(
            get(&format!("range={range}")).await.1["buckets"]
                .as_array()
                .unwrap()
                .len(),
            size
        );
    }
    assert_eq!(get("range=5d").await.0, 400);
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(get(&url).await.0, 404);
}
