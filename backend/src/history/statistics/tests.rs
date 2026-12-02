use crate::{router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{Message, client::IntoClientRequest}};
use tower::ServiceExt;

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

async fn statistics_frame(socket: &mut Socket, view: &Value) -> Value {
    tokio::time::timeout(Duration::from_secs(3), async {
        while let Some(message) = socket.next().await {
            if let Message::Text(text) = message.unwrap() {
                let frame: Value = serde_json::from_str(text.as_str()).unwrap();
                if frame["type"] == "view" {
                    assert_eq!(&frame["view"], view);
                    return frame["data"].clone();
                }
            }
        }
        panic!("Statistics subscription closed");
    }).await.unwrap()
}

#[tokio::test]
async fn historical_chart_markers_follow_committed_reports_and_scoped_late_events() {
    use crate::auth;
    use axum::http::Method;

    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let digest = auth::digest(&token);
    let baseline = chrono::Utc::now().timestamp() - 20;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [baseline - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let publish = async |path: &str, value: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}")).header("content-type", "application/json")
        .body(Body::from(value.to_string())).unwrap()).await.unwrap().status();
    let api_call = async |method: Method, path: &str, body: Value| {
        let response = api.clone().oneshot(Request::builder().method(method).uri(path)
            .header("cookie", format!("sroster_session={friend}")).header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json").body(Body::from(body.to_string())).unwrap()).await.unwrap();
        let status = response.status().as_u16();
        let bytes = to_bytes(response.into_body(), 100_000).await.unwrap();
        (status, if bytes.is_empty() { Value::Null } else { serde_json::from_slice::<Value>(&bytes).unwrap() })
    };
    let report = |at, gold: Option<i64>| json!({"version":1,"at":at,"name":"Blade","server":"Legion",
        "game_account_id":17,"game_session":"a".repeat(32),"level":114,"gold":gold});
    assert_eq!(publish("/v1/report", report(baseline, None)).await, 204);
    let mark_id = uuid::Uuid::new_v4();
    let (status, mark) = api_call(Method::POST, "/api/history/marks",
        json!({"id":mark_id,"name":"Hunt","characters":[1]})).await;
    assert_eq!(status, 201);
    let start = mark["at"].as_i64().unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let connect = async |selection: &Value| {
        let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
        request.headers_mut().insert("origin", app.origin.parse().unwrap());
        request.headers_mut().insert("cookie", format!("sroster_session={friend}").parse().unwrap());
        let (mut socket, _) = connect_async(request).await.unwrap();
        socket.send(Message::Text(json!({"type":"subscribe","views":[selection]}).to_string().into())).await.unwrap();
        socket
    };
    let rolling = json!({"topic":"statistics_history","character":1,"selection":{"kind":"range","range":"24h"}});
    let since = json!({"topic":"statistics_history","character":1,"selection":{"kind":"mark","mark":mark_id}});
    let mut range_socket = connect(&rolling).await;
    let mut mark_socket = connect(&since).await;
    assert_eq!(statistics_frame(&mut range_socket, &rolling).await["sample_at"], baseline);
    assert_eq!(statistics_frame(&mut mark_socket, &since).await,
        json!({"sample_at":null,"latest_event":null,"mark_at":start}));

    assert_eq!(publish("/v1/report", report(start, Some(25))).await, 204);
    assert_eq!(statistics_frame(&mut range_socket, &rolling).await["sample_at"], start);
    assert_eq!(statistics_frame(&mut mark_socket, &since).await["sample_at"], start);
    let marked_path = format!("/api/characters/1/statistics?mark={mark_id}");
    let (status, series) = api_call(Method::GET, &marked_path, Value::Null).await;
    assert_eq!(status, 200);
    assert_eq!(series["buckets"][0]["samples"], 1);
    assert_eq!(series["buckets"][0]["gold"], 25);

    let death = |at| json!({"server":"Legion","name":"Blade","at":start,"events":[
        {"id":uuid::Uuid::new_v4(),"at":at,"kind":"death"}
    ]});
    assert_eq!(publish("/v1/events", death(start - 1)).await, 204);
    let prior = statistics_frame(&mut range_socket, &rolling).await;
    assert!(prior["latest_event"].is_i64());
    assert!(tokio::time::timeout(Duration::from_millis(125), statistics_frame(&mut mark_socket, &since)).await.is_err());

    let new = death(start);
    assert_eq!(publish("/v1/events", new.clone()).await, 204);
    let after = statistics_frame(&mut range_socket, &rolling).await;
    assert_ne!(after["latest_event"], prior["latest_event"]);
    assert_eq!(statistics_frame(&mut mark_socket, &since).await["latest_event"], after["latest_event"]);
    assert_eq!(api_call(Method::GET, &marked_path, Value::Null).await.1["buckets"][0]["deaths"], 1);
    assert_eq!(publish("/v1/events", new).await, 204);
    assert!(tokio::time::timeout(Duration::from_millis(125), statistics_frame(&mut mark_socket, &since)).await.is_err());

    assert_eq!(api_call(Method::DELETE, &format!("/api/history/marks/{mark_id}"), Value::Null).await.0, 204);
    assert!(statistics_frame(&mut mark_socket, &since).await.is_null());
    assert_eq!(api_call(Method::GET, &marked_path, Value::Null).await.0, 404);
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2 AND character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    assert!(statistics_frame(&mut range_socket, &rolling).await.is_null());
    server.abort();
}

#[tokio::test]
async fn native_ping_retains_zero_and_spikes_and_clears_an_unavailable_live_sample() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", crate::auth::random());
    let digest = crate::auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 20;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send_for = async |delta, account, session: &str, sample: Value| {
        api.clone().oneshot(Request::post("/v1/report")
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(Body::from(json!({"version":1,"level":114,"server":"Legion","name":"Blade","at":at+delta,
                "game_account_id":account,"game_session":session,"ping":sample}).to_string()))
            .unwrap()).await.unwrap().status()
    };
    let session = "a".repeat(32);
    let send = async |delta, sample| send_for(delta, 17, &session, sample).await;
    let read = async |path: &str, session: &str| {
        let reply = api.clone().oneshot(Request::get(path)
            .header("cookie", format!("sroster_session={session}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        let status = reply.status();
        let body = serde_json::from_slice::<Value>(&to_bytes(reply.into_body(), 100_000).await.unwrap()).unwrap();
        (status, body)
    };
    let sample = |ms| json!({"ms":ms,"source":"game_host_icmp"});
    let average = |ms, samples, observed_at| json!({"ms":ms,"samples":samples,
        "observed_at":observed_at,"source":"game_host_icmp"});
    let character = "/api/characters/1";
    let stats = "/api/characters/1/statistics?range=24h";
    assert_eq!(send(0, sample(0)).await, 204);
    assert_eq!(read(character, &friend).await.1["character"]["ping"], sample(0));
    assert_eq!(read(character, &friend).await.1["character"]["ping_average"], average(0.0, 1, at));
    assert_eq!(send(1, sample(250)).await, 204);
    assert_eq!(send(1, sample(850)).await, 204); // Same report timestamp remains idempotent.
    assert_eq!(read(character, &friend).await.1["character"]["ping"], sample(250));
    for (delta, value) in [(2, Value::Null), (3, sample(1001)),
        (4, json!({"ms":25,"source":"publisher_rtt"})), (5, json!({"ms":25,"source":"game_host_icmp","host":"private"}))]
    {
        assert_eq!(send(delta, value).await, 204);
        let detail = read(character, &friend).await.1;
        assert!(detail["character"].get("ping").is_none());
        assert_eq!(detail["character"]["ping_average"], average(125.0, 2, at + 1));
    }
    let result = read(stats, &friend).await.1;
    let buckets = result["buckets"].as_array().unwrap();
    assert_eq!(buckets[0]["ping_ms"], Value::Null);
    assert_eq!(buckets[0]["ping_samples"], 0);
    let measured = buckets.last().unwrap();
    assert_eq!(measured["ping_ms"], 125.0);
    assert_eq!(measured["ping_max_ms"], 250);
    assert_eq!(measured["ping_samples"], 2);
    app.db(move |db| {
        let account = db.query_row("SELECT account_id FROM sroster_character WHERE id=1", [], |row| row.get(0))?;
        let boundary = crate::history::ping::live_average(db, 1, account, at, at + 300)?;
        assert_eq!(json!(boundary)["ms"], 250.0);
        assert!(crate::history::ping::live_average(db, 1, account, at, at + 301)?.is_none());
        Ok(())
    }).await.unwrap();
    let next_session = "b".repeat(32);
    assert_eq!(send_for(6, 17, &next_session, Value::Null).await, 204);
    assert!(read(character, &friend).await.1["character"].get("ping_average").is_none());
    assert_eq!(send_for(7, 17, &next_session, sample(90)).await, 204);
    assert_eq!(read(character, &friend).await.1["character"]["ping_average"], average(90.0, 1, at + 7));
    assert_eq!(send_for(8, 18, &next_session, sample(10)).await, 204);
    assert_eq!(read(character, &friend).await.1["character"]["ping_average"], average(10.0, 1, at + 8));
    app.db(|db| {
        db.execute("UPDATE sroster_installation SET revoked_at=CURRENT_TIMESTAMP WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert!(read(character, &friend).await.1["character"].get("ping_average").is_none());
    app.db(|db| {
        db.execute("UPDATE sroster_installation SET revoked_at=NULL WHERE id=1", [])?;
        db.execute("UPDATE sroster_character SET received_at=datetime('now','-100 seconds') WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    let stale = read(character, &friend).await.1;
    assert!(stale["character"].get("ping").is_none());
    assert!(stale["character"].get("ping_average").is_none());
    assert_eq!(read(stats, "").await.0, 401);
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read(stats, &friend).await.0, 404);
}

#[test]
fn live_window_uses_local_midnight_and_hourly_buckets_across_clock_changes() {
    let now = "2026-11-01T02:45:00-05:00".parse::<chrono::DateTime<chrono::FixedOffset>>().unwrap()
        .with_timezone(&chrono::Utc);
    let window = super::window("today", Some("America/New_York"), now).unwrap();
    assert_eq!(window.start, 1793505600);
    assert_eq!(window.end - window.start, 3 * 3600 + 45 * 60);
    assert_eq!(window.step, 3600);
    assert!(window.current_account_only);
    assert!(super::window("today", Some("Fixture/Invalid"), now).is_err());
}

#[tokio::test]
async fn live_hourly_statistics_replaces_the_provisional_interval_with_the_full_report() {
    use crate::auth;

    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let digest = auth::digest(&token);
    let now = chrono::Utc::now().timestamp();
    let first = now - 62;
    let baseline = first + 25;
    let observed = first + 60;
    // Keep all three measurements comfortably within one local hour.
    let timezone = if (120..3480).contains(&now.rem_euclid(3600)) { "UTC" } else { "Asia/Kolkata" };
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [first - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, payload: Value| {
        let response = api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(Body::from(payload.to_string())).unwrap()).await.unwrap();
        assert_eq!(response.status(), 204);
    };
    let read = async |query: &str| {
        let reply = api.clone().oneshot(Request::get(format!("/api/characters/1/statistics?{query}"))
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        let status = reply.status();
        let data = serde_json::from_slice::<Value>(&to_bytes(reply.into_body(), 100_000).await.unwrap()).unwrap();
        (status, data)
    };
    let session = "a".repeat(32);
    let observation = |level, xp, cap, sp, kills| json!({"level":level,"xp":xp,"max_xp":cap,"sp":sp,"kill_count":kills});
    let report = |at, values: &Value| {
        let mut payload = json!({"version":1,"at":at,"name":"Blade","server":"Legion",
            "game_account_id":17,"game_session":session});
        payload.as_object_mut().unwrap().extend(values.as_object().unwrap().clone());
        payload
    };
    send("/v1/report", report(first, &observation(5, 50, 100, 10, 2))).await;
    send("/v1/report", report(baseline, &observation(5, 60, 100, 14, 3))).await;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
    request.headers_mut().insert("origin", app.origin.parse().unwrap());
    request.headers_mut().insert("cookie", format!("sroster_session={friend}").parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    let frame = socket.next().await.unwrap().unwrap();
    let roster: Value = serde_json::from_str(frame.to_text().unwrap()).unwrap();
    assert!(roster["view_topics"].as_array().unwrap().contains(&json!("statistics_today")));
    let view = json!({"topic":"statistics_today","character":1,"timezone":timezone});
    socket.send(Message::Text(json!({"type":"subscribe","views":[view]}).to_string().into())).await.unwrap();
    let query = format!("range=today&timezone={timezone}");
    let committed = statistics_frame(&mut socket, &view).await;
    let bucket = |data: &Value| data["buckets"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(bucket(&committed)["samples"], 2);
    assert!(bucket(&committed)["xp_percent_per_hour"].is_null());

    let updated = observation(6, 20, 200, 16, 4);
    send("/v1/telemetry/live", json!({"name":"Blade","server":"Legion","at":baseline,"game_session":session,
        "sequence":1,"teleport":0,"observed_at":observed,"values":updated})).await;
    let provisional = statistics_frame(&mut socket, &view).await;
    assert_eq!(provisional["buckets"], read(&query).await.1["buckets"]);
    let live = bucket(&provisional);
    assert_eq!(live["samples"], 2);
    assert_eq!(live["observed_at"], observed);
    assert_eq!(live["level"], 6);
    assert_eq!(live["kills"], 2);
    assert!((live["xp_percent_per_hour"].as_f64().unwrap() - 3600.0).abs() < 1e-8);
    assert_eq!(live["sp_per_hour"], 360.0);
    let historical = read("range=6h").await.1;
    assert!(bucket(&historical).get("observed_at").is_none());
    assert_eq!(bucket(&historical)["level"], 5);

    send("/v1/report", report(observed, &updated)).await;
    let settled = statistics_frame(&mut socket, &view).await;
    assert_eq!(settled["buckets"], read(&query).await.1["buckets"]);
    let final_bucket = bucket(&settled);
    assert_eq!(final_bucket["samples"], 3);
    assert!(final_bucket.get("observed_at").is_none());
    assert_eq!(final_bucket["xp_percent_per_hour"], live["xp_percent_per_hour"]);
    assert_eq!(final_bucket["sp_per_hour"], live["sp_per_hour"]);

    let mut another_account = report(observed + 1, &observation(10, 50, 200, 40, 9));
    another_account["game_account_id"] = json!(18);
    another_account["game_session"] = json!("b".repeat(32));
    send("/v1/report", another_account).await;
    let switched = bucket(&statistics_frame(&mut socket, &view).await);
    assert_eq!(switched["samples"], 1);
    assert_eq!(switched["level"], 10);
    assert!(switched["xp_percent_per_hour"].is_null());
    app.db(|db| { db.execute("DELETE FROM sroster_friendgrant", [])?; Ok(()) }).await.unwrap();
    app.notify();
    assert!(statistics_frame(&mut socket, &view).await.is_null());
    assert_eq!(read(&query).await.0, 404);
    server.abort();
}

#[tokio::test]
async fn statistics_separate_unobserved_buckets_accounts_and_mark_boundaries() {
    let (_tmp, app, friend) = fixture().await;
    let id = uuid::Uuid::new_v4();
    app.db(move |db| {
        db.execute_batch("INSERT INTO sroster_gameaccount VALUES(10,'Legion',10,1),(11,'Legion',11,1);
            UPDATE sroster_character SET account_id=10 WHERE id=1;")?;
        let mark=id.to_string();
        // The first two gold reads fall in one chart bucket and separate wallet storage buckets.
        let at = (chrono::Utc::now().timestamp() - 600).div_euclid(300) * 300 - 30;
        db.execute("INSERT INTO history_marks VALUES(?1,2,'Hunt',?2)",rusqlite::params![mark,at])?;
        db.execute("INSERT INTO history_mark_targets(mark,character,account,last_report) VALUES(?1,1,10,?2)",rusqlite::params![mark,at+2])?;
        db.execute("INSERT INTO progress_intervals(character,account,at,since,level,levels_gain,sp_change,kills) VALUES
            (1,10,?1+2,?1-59,50,3.0,1000,101),(1,10,?1+22,?1-10,50,1.0,12,13),
            (1,10,?1+25,NULL,49,NULL,NULL,NULL),(1,11,?1+26,NULL,99,NULL,NULL,NULL),
            (1,10,?1+90,?1+30,51,0.05,10,3),(1,11,?1+91,?1+30,100,2.0,1000,100)",[at])?;
        db.execute("INSERT INTO gold_samples VALUES
            (1,10,?1+3,600),(1,10,?1+40,400),(1,11,?1+48,900),(1,10,?1+340,0)",[at])?;
        db.execute("INSERT INTO game_ping_samples VALUES
            (1,10,?1+2,30,'game_host_icmp'),(1,10,?1+22,68,'game_host_icmp'),
            (1,11,?1+23,440,'game_host_icmp')",[at])?;
        db.execute("INSERT INTO character_events(character,account,event_key,at,kind) VALUES
            (1,10,'same',?1,'rare_drop'),(1,10,'old',?1+10,'death'),(1,11,'foreign',?1+20,'death')",[at])?;
        db.execute("INSERT INTO history_mark_existing SELECT ?1,id FROM character_events WHERE event_key='old'",[mark])?;
        let live = super::read_series(db, &crate::live_measurements::Measurements::default(), 1, 1, None, super::Window {
            start: at, end: at + 360, step: 3600, current_account_only: true,
        })?;
        assert_eq!(live["buckets"][0]["samples"], 4);
        assert_eq!(live["buckets"][0]["level"], 51);
        assert_eq!(live["buckets"][0]["gold"], 0);
        assert_eq!(live["buckets"][0]["deaths"], 1);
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
    assert_eq!(buckets[0]["ping_ms"], 68.0);
    assert_eq!(buckets[0]["ping_max_ms"], 68);
    assert_eq!(buckets[0]["ping_samples"], 1);
    assert_eq!(buckets[0]["samples"], 2);
    assert_eq!(buckets[0]["level"], 49);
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
    assert_eq!(buckets[2]["gold"], Value::Null);
    assert_eq!(buckets[2]["deaths"], Value::Null);
    assert_eq!(buckets[5]["gold"], 0);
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
    assert_eq!(get("range=today&timezone=UTC").await.1["bucket_seconds"], 3600);
    assert_eq!(get("range=today&timezone=Fixture%2FInvalid").await.0, 400);
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(get(&url).await.0, 404);
}
