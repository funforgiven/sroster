use super::{characters_for_day, limits, record, totals};
use crate::{router, telemetry::Previous, tests::fixture};
use axum::{body::{Body, to_bytes}, http::Request};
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
        record(db,1,None,120,Some(&old),&json!({"level":21,"xp":10,"max_xp":200,"sp":8,"gold":20,"kill_count":12}),None)?;
        let next=Previous{at:120,level:Some(21),xp:Some(10.0),max_xp:Some(200.0),sp:Some(8.0),gold:Some(20),
            kills:Some(12),botting:Some(false),..Default::default()};
        record(db,1,None,140,Some(&next),&json!({"level":21,"xp":20,"max_xp":200,"sp":12,"gold":25,"kill_count":1}),None)?;
        record(db,1,None,400,Some(&next),&json!({"level":22,"xp":999,"kill_count":50}),None)?;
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
        db.execute_batch("INSERT INTO progress_intervals(character,at,since,level,gold_change,sp_change,kills,levels_gain) VALUES
            (1,100,NULL,100,NULL,NULL,NULL,NULL),(1,130,100,100,12,-2,0,0.125),(1,160,130,101,8,0,1,0.125),
            (1,350,NULL,101,NULL,NULL,NULL,NULL),(1,370,350,101,5,8,0,0.5)")?;
        let field = |name:&str|db.query_row("SELECT json_extract(latest,?1) FROM sroster_character WHERE id=1",[name],|r|r.get::<_,Option<f64>>(0));
        super::hourly(db,1,None,130)?;
        assert_eq!(field("$.gold_per_hour")?,None);
        assert_eq!(field("$.xp_percent_per_hour")?, None);
        super::hourly(db,1,None,160)?;
        assert_eq!(field("$.gold_per_hour")?,Some(1200.0));assert_eq!(field("$.sp_per_hour")?,Some(-120.0));assert_eq!(field("$.kills_per_hour")?,Some(60.0));
        assert_eq!(field("$.xp_percent_per_hour")?, Some(1500.0));
        super::hourly(db,1,None,370)?;
        assert_eq!(field("$.kills_per_hour")?,None);
        assert_eq!(field("$.xp_percent_per_hour")?, None);
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn overview_metrics_use_only_the_current_observed_login_and_visible_account() {
    let (_tmp, app, friend) = fixture().await;
    let credential = format!("sroster_{}", crate::auth::random());
    let hash = crate::auth::digest(&credential);
    let first = Utc::now().timestamp() - 65;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1", [first - 1])?;
        db.execute_batch("INSERT INTO sroster_gameaccount(id,server,number,owner_id) VALUES(9,'Legion',9,1)")?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let report = async |at: i64, session: Option<&str>, values: serde_json::Value| {
        let mut payload = json!({"version":1,"name":"Blade","server":"Legion","at":at,"game_session":session,"job_type":"Trader"});
        payload.as_object_mut().unwrap().extend(values.as_object().unwrap().clone());
        let response = api.clone().oneshot(Request::post("/v1/report")
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(payload.to_string())).unwrap()).await.unwrap();
        assert_eq!(response.status(), 204);
    };
    let request = || Request::get("/api/characters/1/overview-metrics")
        .header("cookie", format!("sroster_session={friend}")).body(Body::empty()).unwrap();
    let read = async || {
        let response = api.clone().oneshot(request()).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<serde_json::Value>(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap()
    };
    assert!(read().await["values"].is_null());
    let session = "a".repeat(32);
    report(first, Some(&session), json!({"level":114,"xp":80,"max_xp":100,"sp":100,"kill_count":10,"gold":200,
        "job_level":1,"job_xp":90,"job_max_xp":100})).await;
    report(first + 30, Some(&session), json!({"level":115,"xp":10,"max_xp":200,"sp":104,"kill_count":12,"gold":215,
        "job_level":2,"job_xp":5,"job_max_xp":200})).await;
    assert!(read().await["values"]["job_xp_per_hour"].is_null());
    assert!(read().await["values"]["job_xp_percent_per_hour"].is_null());
    report(first + 60, Some(&session), json!({"level":115,"xp":30,"max_xp":200,"sp":99,"kill_count":1,"gold":205,
        "job_level":2,"job_xp":15,"job_max_xp":200})).await;
    app.db(move |db| {
        db.execute("INSERT INTO character_events(character,account,event_key,at,kind)
            VALUES(1,NULL,'drop1',?1,'drop'),(1,NULL,'rare1',?1,'rare_drop'),(1,9,'foreign',?1,'rare_drop'),
                  (1,NULL,'previous-login',?1-90,'drop')", [first + 30])?;
        Ok(())
    }).await.unwrap();
    let mut response = read().await;
    let values = response["values"].as_object_mut().unwrap();
    for (field, expected) in [("xp_percent_gained", 35.0), ("job_xp_percent_gained", 17.5), ("job_xp_percent_per_hour", 1050.0)] {
        assert!((values.remove(field).unwrap().as_f64().unwrap() - expected).abs() < 1e-8);
    }
    assert_eq!(response["values"], json!({"xp_gained":50.0,"sp_gained":4.0,"kill_count":2,
        "job_xp_gained":25,"job_xp_per_hour":1500.0,"gold_gained":5.0,"loot_count":2,"rare_drops":1,"in_game_time":60}));
    let different = "b".repeat(32);
    report(first + 61, Some(&different), json!({"level":115,"xp":50,"max_xp":200,"sp":110,"kill_count":19,
        "job_level":2,"job_xp":45,"job_max_xp":200})).await;
    let rejoined = read().await;
    assert_eq!(rejoined["start"], first + 61);
    assert_eq!(rejoined["values"]["in_game_time"], 0);
    assert!(rejoined["values"]["xp_gained"].is_null());
    assert!(rejoined["values"]["xp_percent_gained"].is_null());
    assert!(rejoined["values"]["job_xp_percent_gained"].is_null());
    assert!(rejoined["values"]["gold_gained"].is_null());
    assert_eq!(rejoined["values"]["loot_count"], 0);
    report(first + 62, None, json!({"level":115})).await;
    assert!(read().await["values"].is_null());
    app.db(|db| { db.execute("DELETE FROM sroster_friendgrant", [])?; Ok(()) }).await.unwrap();
    assert_eq!(api.oneshot(request()).await.unwrap().status(), 404);
}

#[tokio::test]
async fn live_overview_adds_one_provisional_interval_and_replaces_it_at_the_next_report() {
    let (_temp, app, friend) = fixture().await;
    let credential = format!("sroster_{}", crate::auth::random());
    let hash = crate::auth::digest(&credential);
    let first = Utc::now().timestamp() - 64;
    let at = first + 60;
    let observed = at + 10;
    let session = "a".repeat(32);
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [first - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let publish = async |path: &str, payload: serde_json::Value| {
        api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(payload.to_string())).unwrap()).await.unwrap().status()
    };
    let request = |query: &str| Request::get(format!("/api/characters/1/overview-metrics{query}"))
        .header("cookie", format!("sroster_session={friend}")).body(Body::empty()).unwrap();
    let read = async |query: &str| {
        let response = api.clone().oneshot(request(query)).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<serde_json::Value>(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap()
    };
    let report = |anchor, values: &serde_json::Value| {
        let mut payload = json!({"version":1,"server":"Legion","name":"Blade","at":anchor,
            "game_session":session,"game_account_id":17});
        payload.as_object_mut().unwrap().extend(values.as_object().unwrap().clone());
        payload
    };
    let latest = json!({"level":6,"xp":30,"max_xp":200,"sp":51,"kill_count":3,"gold":115,
        "job_type":"Trader","job_level":2,"job_xp":25,"job_max_xp":200});
    let upload = |sequence, sample_at, values| json!({"server":"Legion","name":"Blade","at":at,
        "game_session":session,"sequence":sequence,"teleport":0,"observed_at":sample_at,"values":values});
    let path = "/v1/telemetry/live";
    assert_eq!(publish("/v1/report", report(first, &json!({"level":5,"xp":80,"max_xp":100,"sp":50,
        "kill_count":10,"gold":100,"job_type":"Trader","job_level":1,"job_xp":90,"job_max_xp":100}))).await, 204);
    assert_eq!(publish("/v1/report", report(at, &json!({"level":6,"xp":10,"max_xp":200,"sp":53,
        "kill_count":11,"gold":120,"job_type":"Trader","job_level":2,"job_xp":5,"job_max_xp":200}))).await, 204);
    let saved = read("").await;
    assert_eq!(read("?live=true").await, saved);
    assert_eq!(publish(path, upload(1, at - 1, latest.clone())).await, 204);
    assert_eq!(read("?live=true").await, saved);

    let mut other_job = latest.clone();
    other_job["job_type"] = json!("Hunter");
    assert_eq!(publish(path, upload(2, observed, other_job)).await, 204);
    let switched = read("?live=true").await;
    assert_eq!(switched["observed_at"], observed);
    assert_eq!(switched["values"]["job_xp_gained"], 15);
    assert!(switched["values"]["job_xp_per_hour"].is_null());

    assert_eq!(publish(path, upload(3, observed, latest.clone())).await, 204);
    let projected = read("?live=true").await;
    assert_eq!(read("").await, saved);
    assert_eq!(projected["start"], first);
    assert_eq!(projected["at"], at);
    assert_eq!(projected["observed_at"], observed);
    for (field, expected) in [
        ("in_game_time", 70.0), ("xp_gained", 50.0), ("xp_percent_gained", 35.0), ("sp_gained", 3.0),
        ("gold_gained", 15.0), ("kill_count", 1.0), ("job_xp_gained", 35.0), ("job_xp_percent_gained", 22.5),
        ("job_xp_percent_per_hour", 22.5 * 3600.0 / 70.0),
    ] {
        assert!((projected["values"][field].as_f64().unwrap() - expected).abs() < 1e-8, "{field}");
    }
    assert_eq!(publish("/v1/report", report(observed, &latest)).await, 204);
    let committed = read("?live=true").await;
    assert!(committed.get("observed_at").is_none());
    assert_eq!(committed["at"], observed);
    for (field, expected) in projected["values"].as_object().unwrap() {
        let actual = &committed["values"][field];
        if let Some(expected) = expected.as_f64() {
            assert!((actual.as_f64().unwrap() - expected).abs() < 1e-8, "{field}");
        } else {
            assert_eq!(actual, expected, "{field}");
        }
    }

    app.db(|db| { db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?; Ok(()) }).await.unwrap();
    assert_eq!(api.oneshot(request("?live=true")).await.unwrap().status(), 404);
}

#[test]
fn same_job_raw_gain_is_available_when_the_level_fraction_is_unknown() {
    let previous = Previous { job_level: Some(2), job_type: Some("Trader".into()), job_xp: Some(5), ..Default::default() };
    let next = json!({"job_level":2,"job_type":"Trader","job_xp":9,"job_max_xp":100});
    let gain = super::job_progress(Some(&previous), &next).unwrap();
    assert_eq!(gain.xp, 4);
    assert_eq!(gain.levels, None);
    let different_job = json!({"job_level":2,"job_type":"Hunter","job_xp":9,"job_max_xp":100});
    assert!(super::job_progress(Some(&previous), &different_job).is_none());
}

#[test]
fn native_experience_ratio_accepts_numeric_fractions_and_omits_invalid_values() {
    for ratio in [json!(0), json!(0.5), json!(1.0)] {
        let report = json!({"exp_ratio":ratio});
        let data = crate::telemetry::clean(1, report.as_object().unwrap());
        assert_eq!(data["exp_ratio"].as_f64(), ratio.as_f64());
    }
    for ratio in [json!(true), json!(-0.5), json!(101), json!("0.5"), serde_json::Value::Null] {
        let report = json!({"exp_ratio":ratio});
        assert!(!crate::telemetry::clean(1, report.as_object().unwrap()).contains_key("exp_ratio"));
    }
}
