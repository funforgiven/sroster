use super::{characters_for_day, limits, record, totals};
use crate::{router, telemetry::Previous, tests::fixture};
use axum::{body::Body, http::Request};
use chrono::{DateTime, NaiveDate, Utc};
use serde_json::json;
use tower::ServiceExt;

#[test]
fn local_days_have_real_dst_boundaries() {
    let tz = "America/New_York".parse().unwrap();
    let now: DateTime<Utc> = "2026-12-01T00:00:00Z".parse().unwrap();
    for (month, day, hours) in [(3, 8, 23), (11, 1, 25)] {
        let (a, b) = limits(NaiveDate::from_ymd_opt(2026, month, day).unwrap(), tz, now).unwrap();
        assert_eq!(b - a, hours * 3600);
    }
}

#[tokio::test]
async fn daily_totals_handle_rollover_counter_reset_incomplete_history_and_revocation() {
    let (_tmp, app, friend) = fixture().await;
    app.db(|db|{
        let old=Previous{at:100,level:Some(20),xp:Some(80.0),max_xp:Some(100.0),sp:Some(5.0),gold:Some(20),
            kills:Some(10),botting:Some(true),..Default::default()};
        record(db,1,None,120,Some(&old),&json!({"level":21,"xp":10,"max_xp":200,"sp":8,"gold":20,"kill_count":12}))?;
        let next=Previous{at:120,level:Some(21),xp:Some(10.0),max_xp:Some(200.0),sp:Some(8.0),gold:Some(20),
            kills:Some(12),botting:Some(false),..Default::default()};
        record(db,1,None,140,Some(&next),&json!({"level":21,"xp":20,"max_xp":200,"sp":12,"gold":25,"kill_count":1}))?;
        record(db,1,None,400,Some(&next),&json!({"level":22,"xp":999,"kill_count":50}))?;
        db.execute_batch("INSERT INTO character_events(character,event_key,at,kind) VALUES(1,'a',125,'rare_drop'),(1,'b',135,'death')")?;
        let rows=characters_for_day(db,2,110,141)?;
        assert_eq!(rows.len(),1);
        let row=&rows[0];
        assert_eq!(row["kills"],2);assert_eq!(row["xp_change"],40.0);assert_eq!(row["bot_seconds"],10);
        assert_eq!(row["sp_change"],7.0);assert_eq!(row["carried_gold_change"],5);
        assert_eq!(row["deaths"],1);assert_eq!(row["rare_drops"],1);
        assert!((row["levels_change"].as_f64().unwrap()-0.30).abs()<1e-8);
        assert_eq!(row["from_level"],20);assert_eq!(row["to_level"],21);
        assert_eq!(totals(&rows)["kills"],2);
        assert_eq!(characters_for_day(db,2,400,401)?[0]["kills"],serde_json::Value::Null);
        assert!(characters_for_day(db,2,141,400)?.is_empty());
        db.execute_batch("INSERT INTO sroster_gameaccount(id,server,number,owner_id) VALUES(7,'Legion',4,1); UPDATE sroster_character SET account_id=7 WHERE id=1")?;
        assert!(characters_for_day(db,2,110,141)?.is_empty());
        assert_eq!(characters_for_day(db,1,110,141)?.len(),1);
        db.execute("DELETE FROM sroster_friendgrant",[])?;
        Ok(())
    }).await.unwrap();
    let reply = router(app.clone())
        .oneshot(
            Request::get("/api/history/summary?date=2100-01-01&timezone=UTC")
                .header("cookie", format!("sroster_session={friend}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(reply.status(), 400);
    assert_eq!(
        router(app)
            .oneshot(
                Request::get("/api/history/summary?date=2026-01-01&timezone=UTC")
                    .body(Body::empty())
                    .unwrap()
            )
            .await
            .unwrap()
            .status(),
        401
    );
}

#[tokio::test]
async fn hourly_rates_require_observed_time_and_reset_after_gaps() {
    let (_tmp, app, _) = fixture().await;
    app.db(|db|{
        db.execute_batch("INSERT INTO progress_intervals(character,at,since,level,gold_change,sp_change,kills) VALUES
            (1,100,NULL,100,NULL,NULL,NULL),(1,130,100,100,12,-2,0),(1,160,130,100,8,0,1),
            (1,350,NULL,100,NULL,NULL,NULL),(1,370,350,100,5,8,0)")?;
        let field = |name:&str|db.query_row("SELECT json_extract(latest,?1) FROM sroster_character WHERE id=1",[name],|r|r.get::<_,Option<f64>>(0));
        super::hourly(db,1,None,130)?;
        assert_eq!(field("$.gold_per_hour")?,None);
        super::hourly(db,1,None,160)?;
        assert_eq!(field("$.gold_per_hour")?,Some(1200.0));assert_eq!(field("$.sp_per_hour")?,Some(-120.0));assert_eq!(field("$.kills_per_hour")?,Some(60.0));
        super::hourly(db,1,None,370)?;
        assert_eq!(field("$.kills_per_hour")?,None);
        Ok(())
    }).await.unwrap();
}
