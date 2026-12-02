use super::{IntervalChange, ProvisionalInterval, characters_for_day, limits, record, totals};
use crate::{router, telemetry::Previous, tests::fixture};
use axum::{body::{Body, to_bytes}, http::Request};
use chrono::{DateTime, NaiveDate, Utc};
use futures_util::StreamExt;
use serde_json::{Value, json};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{Error as SocketError, Message, client::IntoClientRequest},
};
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
        record(db,1,None,120,Some(&old),&json!({"level":21,"xp":10,"max_xp":200,"sp":8,"gold":20,"kill_count":12}),None,None)?;
        let next=Previous{at:120,level:Some(21),xp:Some(10.0),max_xp:Some(200.0),sp:Some(8.0),gold:Some(20),
            kills:Some(12),botting:Some(false),..Default::default()};
        record(db,1,None,140,Some(&next),&json!({"level":21,"xp":20,"max_xp":200,"sp":12,"gold":25,"kill_count":1}),None,None)?;
        record(db,1,None,400,Some(&next),&json!({"level":22,"xp":999,"kill_count":50}),None,None)?;
        db.execute_batch("INSERT INTO character_events(character,event_key,at,kind) VALUES(1,'a',125,'rare_drop'),(1,'b',135,'death')")?;
        let rows=characters_for_day(db,2,110,141,&[])?;
        assert_eq!(rows.len(),1);
        let row=&rows[0];
        assert_eq!(row["kills"],2);assert_eq!(row["xp_change"],40.0);assert_eq!(row["bot_seconds"],10);
        assert_eq!(row["sp_change"],7.0);assert_eq!(row["carried_gold_change"],5);
        assert_eq!(row["deaths"],1);assert_eq!(row["rare_drops"],1);
        assert!((row["levels_change"].as_f64().unwrap()-0.30).abs()<1e-8);
        assert_eq!(row["from_level"],20);assert_eq!(row["to_level"],21);
        assert_eq!(totals(&rows)["kills"],2);
        assert_eq!(characters_for_day(db,2,400,401,&[])?[0]["kills"],Value::Null);
        assert!(characters_for_day(db,2,141,400,&[])?.is_empty());
        db.execute_batch("INSERT INTO sroster_gameaccount(id,server,number,owner_id) VALUES(7,'Legion',4,1); UPDATE sroster_character SET account_id=7 WHERE id=1")?;
        assert!(characters_for_day(db,2,110,141,&[])?.is_empty());
        assert_eq!(characters_for_day(db,1,110,141,&[])?.len(),1);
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
async fn provisional_interval_can_open_a_day_and_clips_botting_at_midnight() {
    let (_tmp, app, _) = fixture().await;
    app.db(|db| {
        let prior = Previous::measured(90, &json!({"level":10,"xp":80,"max_xp":100,"sp":20,"kill_count":5}));
        let next = json!({"level":11,"xp":5,"max_xp":200,"sp":21,"kill_count":6});
        let interval = ProvisionalInterval {
            character: 1, at: 103, since: 90, from_level: Some(10), level: 11,
            change: IntervalChange::measure(Some(&prior), &next, None), bot_seconds: Some(13),
            botting_spans: None,
        };
        let rows = characters_for_day(db, 2, 100, 200, &[interval])?;
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["samples"], 1);
        assert_eq!(rows[0]["observed_at"], 103);
        assert_eq!(rows[0]["from_level"], 10);
        assert_eq!(rows[0]["to_level"], 11);
        assert_eq!(rows[0]["xp_change"], 25.0);
        assert_eq!(rows[0]["sp_change"], 1.0);
        assert_eq!(rows[0]["bot_seconds"], 3);
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn daily_botting_time_settles_native_stops_and_restarts_once() {
    let (_tmp, app, friend) = fixture().await;
    let now = Utc::now();
    let at = now.timestamp() - 8;
    let zone: chrono_tz::Tz = if (30..86_370).contains(&now.timestamp().rem_euclid(86_400)) {
        "UTC"
    } else {
        "America/Los_Angeles"
    }.parse().unwrap();
    let day = now.with_timezone(&zone).date_naive();
    let token = format!("sroster_{}", crate::auth::random());
    let digest = crate::auth::digest(&token);
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |route: &str, payload: Value| {
        let reply = api.clone().oneshot(Request::post(route)
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(Body::from(payload.to_string())).unwrap()).await.unwrap();
        assert_eq!(reply.status(), 204);
    };
    let read = async |live| {
        let reply = api.clone().oneshot(Request::get(format!("/api/history/summary?date={day}&timezone={zone}&live={live}"))
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(reply.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(reply.into_body(), 8192).await.unwrap()).unwrap()
    };
    let session = "b".repeat(32);
    let report = |offset, xp| json!({
        "version": 1, "server": "Legion", "name": "Blade", "at": at + offset,
        "level": 114, "xp": xp, "game_session": session, "botting": true,
    });
    send("/v1/report", report(0, 80)).await;
    for (sequence, offset, running, seconds) in [
        (1, 2, false, 2), (2, 3, false, 2), (3, 4, true, 2), (4, 5, true, 3),
    ] {
        send("/v1/telemetry/live", json!({
            "server": "Legion", "name": "Blade", "at": at, "game_session": session,
            "sequence": sequence, "teleport": 0, "observed_at": at + offset,
            "values": {"level": 114, "xp": 90, "botting": running},
        })).await;
        assert_eq!(read(true).await["totals"]["bot_seconds"], seconds);
        assert!(read(false).await["totals"]["bot_seconds"].is_null());
    }
    send("/v1/report", report(5, 90)).await;
    let settled = read(false).await;
    assert_eq!(settled["totals"]["bot_seconds"], 3);
    assert_eq!(settled["totals"]["xp_change"], 10.0);
    assert_eq!(read(true).await, settled);

    app.db(move |db| {
        let before = characters_for_day(db, 2, at - 30, at + 3, &[])?;
        let after = characters_for_day(db, 2, at + 3, at + 30, &[])?;
        assert_eq!(before[0]["bot_seconds"], 2);
        assert_eq!(after[0]["bot_seconds"], 1);
        assert!(before[0]["xp_change"].is_null());
        assert_eq!(after[0]["xp_change"], 10.0);
        let only_bot_time = characters_for_day(db, 2, at + 1, at + 3, &[])?;
        assert_eq!(only_bot_time[0]["samples"], 0);
        assert_eq!(only_bot_time[0]["bot_seconds"], 1);
        assert!(only_bot_time[0]["xp_change"].is_null());
        Ok(())
    }).await.unwrap();
}

async fn summary_frame(socket: &mut WebSocketStream<MaybeTlsStream<TcpStream>>, seconds: u64) -> Value {
    let message = tokio::time::timeout(Duration::from_secs(seconds), socket.next())
        .await.unwrap().unwrap().unwrap();
    serde_json::from_str(message.to_text().unwrap()).unwrap()
}

#[tokio::test]
async fn closed_daily_summary_receives_settled_botting_without_moving_gains_to_yesterday() {
    let (_tmp, app, friend) = fixture().await;
    let now = Utc::now();
    let today = now.date_naive();
    let yesterday = today.pred_opt().unwrap();
    let (_, midnight) = limits(yesterday, chrono_tz::UTC, now).unwrap();
    let api = router(app.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let read = async |date: NaiveDate, live| {
        let response = api.clone().oneshot(
            Request::get(format!("/api/history/summary?date={date}&timezone=UTC&live={live}"))
                .header("cookie", format!("sroster_session={friend}"))
                .body(Body::empty()).unwrap()
        ).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap()
    };
    let mut request = format!("ws://{address}/api/history/summary/live?date={yesterday}&timezone=UTC&live=false")
        .into_client_request().unwrap();
    request.headers_mut().insert("origin", app.origin.parse().unwrap());
    request.headers_mut().insert("cookie", format!("sroster_session={friend}").parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    let initial = summary_frame(&mut socket, 5).await;
    assert_eq!(initial, read(yesterday, false).await);
    assert_eq!(initial["characters"], json!([]));
    app.db(move |db| {
        let prior = Previous {
            at: midnight - 15, level: Some(10), xp: Some(30.0), kills: Some(7),
            botting: Some(true), ..Default::default()
        };
        record(db, 1, None, midnight + 5, Some(&prior),
            &json!({"level":10,"xp":45.0,"kill_count":8}), None, None)?;
        Ok(())
    }).await.unwrap();
    app.notify();
    let settled = summary_frame(&mut socket, 5).await;
    assert_eq!(settled, read(yesterday, false).await);
    assert_eq!(settled, read(yesterday, true).await);
    assert_eq!(settled["characters"][0]["samples"], 0);
    assert!(settled["characters"][0].get("observed_at").is_none());
    assert_eq!(settled["totals"]["bot_seconds"], 15);
    assert!(settled["totals"]["xp_change"].is_null());
    assert!(settled["totals"]["kills"].is_null());
    let todays = read(today, false).await;
    assert_eq!(todays["totals"]["bot_seconds"], 5);
    assert_eq!(todays["totals"]["xp_change"], 15.0);
    assert_eq!(todays["totals"]["kills"], 1);

    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1 AND grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    let revoked = summary_frame(&mut socket, 5).await;
    assert_eq!(revoked["characters"], json!([]));
    assert_eq!(revoked, read(yesterday, false).await);
    server.abort();
}

#[tokio::test]
async fn open_daily_summary_delivers_native_gains_falls_back_and_preserves_visibility() {
    let (_temp, app, friend) = fixture().await;
    let now = Utc::now();
    let at = now.timestamp() - 12;
    let observed = at + 5;
    let utc_seconds = now.timestamp().rem_euclid(86_400);
    let zone: chrono_tz::Tz = if (30..86_370).contains(&utc_seconds) { "UTC" } else { "America/Los_Angeles" }
        .parse().unwrap();
    let day = now.with_timezone(&zone).date_naive();
    let credential = format!("sroster_{}", crate::auth::random());
    let digest = crate::auth::digest(&credential);
    let session = "a".repeat(32);
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let publish = async |path: &str, payload: Value| {
        let resp = api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(payload.to_string())).unwrap()).await.unwrap();
        assert_eq!(resp.status(), 204);
    };
    let report = |name: &str, at, values: &Value| {
        let mut payload = json!({"version":1,"name":name,"server":"Legion","at":at,
            "game_session":session,"game_account_id":17});
        payload.as_object_mut().unwrap().extend(values.as_object().unwrap().clone());
        payload
    };
    let baseline = json!({"level":5,"xp":80,"max_xp":100,"sp":50,"kill_count":10,"gold":100,"botting":true});
    let latest = json!({"level":6,"xp":10,"max_xp":200,"sp":53,"kill_count":12,"gold":125,"botting":true});
    publish("/v1/report", report("Blade", at, &baseline)).await;
    publish("/v1/report", report("Hidden", at, &baseline)).await;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let query = format!("date={day}&timezone={}", zone.name());
    let connect = async |origin: &str, session: Option<&str>| {
        let mut req = format!("ws://{address}/api/history/summary/live?{query}&live=true").into_client_request().unwrap();
        req.headers_mut().insert("origin", origin.parse().unwrap());
        if let Some(session) = session {
            req.headers_mut().insert("cookie", format!("sroster_session={session}").parse().unwrap());
        }
        connect_async(req).await
    };
    assert!(matches!(connect("https://outside.invalid", Some(&friend)).await,
        Err(SocketError::Http(response)) if response.status() == 403));
    assert!(matches!(connect(&app.origin, None).await,
        Err(SocketError::Http(response)) if response.status() == 401));
    let (mut socket, _) = connect(&app.origin, Some(&friend)).await.unwrap();
    let read = async |live| {
        let response = api.clone().oneshot(Request::get(format!("/api/history/summary?{query}&live={live}"))
            .header("cookie", format!("sroster_session={friend}")).body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap()
    };
    let committed = summary_frame(&mut socket, 2).await;
    assert_eq!(committed, read(false).await);
    assert_eq!(committed["characters"].as_array().unwrap().len(), 1);
    let sample = |name, sequence| json!({"server":"Legion","name":name,"at":at,"game_session":session,
        "sequence":sequence,"teleport":0,"observed_at":observed,"values":latest});
    publish("/v1/telemetry/live", sample("Hidden", 1)).await;
    assert!(tokio::time::timeout(Duration::from_millis(150), socket.next()).await.is_err());
    publish("/v1/telemetry/live", sample("Blade", 1)).await;
    let provisional = summary_frame(&mut socket, 2).await;
    assert_eq!(provisional, read(true).await);
    assert_eq!(read(false).await, committed);
    assert_eq!(provisional["characters"][0]["observed_at"], observed);
    assert_eq!(provisional["totals"]["xp_change"], 30.0);
    assert_eq!(provisional["totals"]["sp_change"], 3.0);
    assert_eq!(provisional["totals"]["bot_seconds"], 5);
    assert_eq!(provisional["totals"]["kills"], 2);
    assert_eq!(provisional["totals"]["carried_gold_change"], 25);
    assert_eq!(provisional["gold"], committed["gold"]);
    assert_eq!(summary_frame(&mut socket, 10).await, committed);

    publish("/v1/telemetry/live", sample("Blade", 2)).await;
    assert_eq!(summary_frame(&mut socket, 2).await, provisional);
    publish("/v1/report", report("Blade", observed, &latest)).await;
    let settled = summary_frame(&mut socket, 2).await;
    assert_eq!(settled, read(false).await);
    assert_eq!(settled["totals"], provisional["totals"]);
    assert!(settled["characters"][0].get("observed_at").is_none());

    let drop = json!({"server":"Legion","name":"Blade","at":observed,"events":[{
        "id":uuid::Uuid::new_v4(),"at":observed,"kind":"rare_drop","label":"Native rare","amount":731
    }]});
    publish("/v1/events", drop.clone()).await;
    let with_drop = summary_frame(&mut socket, 2).await;
    assert_eq!(with_drop["totals"]["rare_drops"], 1);
    assert_eq!(with_drop, read(false).await);
    publish("/v1/events", drop).await;
    assert!(tokio::time::timeout(Duration::from_millis(150), socket.next()).await.is_err());

    app.db(|db| { db.execute("DELETE FROM sroster_friendgrant", [])?; Ok(()) }).await.unwrap();
    app.notify();
    assert_eq!(summary_frame(&mut socket, 2).await["characters"], json!([]));
    let digest = crate::auth::digest(&friend);
    app.db(move |db| { db.execute("DELETE FROM web_sessions WHERE digest=?1", [digest])?; Ok(()) }).await.unwrap();
    app.notify();
    let last = tokio::time::timeout(Duration::from_secs(2), socket.next()).await.unwrap().unwrap().unwrap();
    assert!(matches!(last, Message::Close(Some(frame))
        if frame.code == tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode::Policy));
    server.abort();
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

        db.execute_batch("INSERT INTO progress_intervals(character,at,since,level,gold_change) VALUES
            (1,590,NULL,101,NULL),(1,650,590,101,999),(1,680,650,101,999),(1,740,680,101,10)")?;
        super::hourly(db,1,None,1010)?;
        assert_eq!(field("$.gold_per_hour")?, Some(600.0));
        super::hourly(db,1,None,1011)?;
        assert_eq!(field("$.gold_per_hour")?, None);
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn roster_hourly_rates_start_a_new_window_on_a_quick_relog() {
    let (_tmp, app, friend) = fixture().await;
    let credential = format!("sroster_{}", crate::auth::random());
    let digest = crate::auth::digest(&credential);
    let first = Utc::now().timestamp() - 65;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [first - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let report = async |offset: i64, session: &str, gain: i64| {
        let payload = json!({
            "version": 1, "server": "Legion", "name": "Blade", "level": 114,
            "at": first + offset, "game_session": session, "game_account_id": 42,
            "xp": 100 + gain, "max_xp": 1000, "sp": 200 + gain,
            "gold": 10_000 + gain * 10, "kill_count": 100 + gain,
        });
        let response = api.clone().oneshot(Request::post("/v1/report")
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(payload.to_string())).unwrap()).await.unwrap();
        assert_eq!(response.status(), 204);
    };
    let roster = async || {
        let response = api.clone().oneshot(Request::get("/api/party")
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        let body: Value = serde_json::from_slice(&to_bytes(response.into_body(), 16_384).await.unwrap()).unwrap();
        body["members"][0].clone()
    };
    let rates = |row: &Value, expected: Option<[f64; 4]>| {
        for (index, field) in ["xp_percent_per_hour", "gold_per_hour", "sp_per_hour", "kills_per_hour"].into_iter().enumerate() {
            if let Some(values) = expected {
                assert!((row[field].as_f64().unwrap() - values[index]).abs() < 1e-8, "{field}: {row}");
            } else {
                assert!(row[field].is_null(), "{field}: {row}");
            }
        }
    };
    let first_login = "a".repeat(32);
    let second_login = "b".repeat(32);
    for (offset, gain) in [(0, 0), (30, 5), (60, 10)] {
        report(offset, &first_login, gain).await;
    }
    rates(&roster().await, Some([60.0, 6000.0, 600.0, 600.0]));

    report(61, &second_login, 50).await;
    rates(&roster().await, None);
    report(91, &second_login, 52).await;
    report(120, &second_login, 54).await;
    rates(&roster().await, None);
    report(121, &second_login, 55).await;
    rates(&roster().await, Some([30.0, 3000.0, 300.0, 300.0]));

    app.db(move |db| {
        let (since, gold): (Option<i64>, Option<i64>) = db.query_row(
            "SELECT since,gold_change FROM progress_intervals WHERE character=1 AND at=?1",
            [first + 61], |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        assert_eq!((since, gold), (None, None));
        db.execute("UPDATE social_frames SET game_disconnected_at=?1 WHERE character=1", [first + 121])?;
        Ok(())
    }).await.unwrap();
    report(122, &second_login, 80).await;
    let closed = roster().await;
    assert_eq!(closed["online"], false);
    rates(&closed, None);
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
