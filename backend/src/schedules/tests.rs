use super::{next_time, tick};
use crate::{auth, router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use chrono::DateTime;
use rusqlite::params;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

fn secs(iso: &str) -> i64 {
    DateTime::parse_from_rfc3339(iso).unwrap().timestamp()
}

fn target_binding(snapshot: &Value, character: i64) -> Value {
    let target = snapshot["characters"].as_array().unwrap().iter()
        .find(|choice| choice["id"] == character).unwrap();
    let binding = target["binding"].as_str().unwrap();
    assert_eq!(binding.len(), 43);
    assert_eq!(target.as_object().unwrap().len(), 4);
    json!(binding)
}

#[test]
fn recurrence_handles_weekends_and_clock_changes() {
    let zone = "America/New_York".parse().unwrap();
    let sunday = 1 << 6;
    assert_eq!(
        next_time(secs("2026-03-07T13:00:00Z"), 150, sunday, zone).unwrap(),
        secs("2026-03-15T06:30:00Z")
    ); // 02:30 is missing on March 8.
    let first = secs("2026-11-01T05:30:00Z");
    assert_eq!(next_time(first - 1, 90, sunday, zone).unwrap(), first);
    assert_eq!(
        next_time(first, 90, sunday, zone).unwrap(),
        secs("2026-11-08T06:30:00Z")
    );
    assert_eq!(
        next_time(
            secs("2026-11-27T10:00:00Z"),
            9 * 60,
            31,
            "Europe/Istanbul".parse().unwrap()
        )
        .unwrap(),
        secs("2026-11-30T06:00:00Z")
    );
}

#[tokio::test]
async fn schedule_requests_require_the_matching_browser_session_when_scoped() {
    let (_temp, app, friend) = fixture().await;
    let owner = auth::random();
    let second_browser = auth::random();
    let digests = [auth::digest(&owner), auth::digest(&second_browser)];
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES
            (?1,1,'fixture-csrf',unixepoch()+600), (?2,1,'fixture-csrf',unixepoch()+600)", digests)?;
        Ok(())
    }).await.unwrap();
    let api = router(app);
    let scope = async |session: &str| {
        let request = Request::get("/api/session")
            .header("cookie", format!("sroster_session={session}"))
            .body(Body::empty()).unwrap();
        let response = api.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = to_bytes(response.into_body(), 8192).await.unwrap();
        serde_json::from_slice::<Value>(&bytes).unwrap()["cache_scope"].as_str().unwrap().to_owned()
    };
    let active_scope = scope(&owner).await;
    let send = async |method: &str, path: &str, scope: &str, body: Value| {
        let request = Request::builder().method(method).uri(path)
            .header("cookie", format!("sroster_session={owner}"))
            .header("x-sroster-cache-scope", scope)
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap();
        api.clone().oneshot(request).await.unwrap()
    };
    let path = format!("/api/schedules/{}", Uuid::new_v4());
    let receipts = format!("{path}/receipts");
    let delete = format!("{path}?revision=1");
    let list = "/api/schedules";
    let preview = "/api/schedules/preview";
    let draft = json!({
        "scope": "all_owned", "character": null, "action": "stop_bot",
        "time": "12:00", "days": [1], "timezone": "Europe/Istanbul", "enabled": false,
    });
    let mut create = draft.clone();
    create["revision"] = json!(0);
    assert_eq!(send("PUT", &path, &active_scope, create).await.status(), StatusCode::OK);
    let mut edit = draft.clone();
    edit["revision"] = json!(1);
    edit["time"] = json!("15:00");
    for stale_scope in [scope(&friend).await, scope(&second_browser).await] {
        for (method, endpoint, body) in [
            ("GET", list, Value::Null),
            ("GET", receipts.as_str(), Value::Null),
            ("POST", preview, draft.clone()),
            ("PUT", path.as_str(), edit.clone()),
            ("PATCH", path.as_str(), json!({"revision": 1, "enabled": true})),
            ("DELETE", delete.as_str(), Value::Null),
        ] {
            let response = send(method, endpoint, &stale_scope, body).await;
            assert_eq!(response.status(), StatusCode::CONFLICT, "{method} {endpoint}");
            let bytes = to_bytes(response.into_body(), 8192).await.unwrap();
            assert_eq!(serde_json::from_slice::<Value>(&bytes).unwrap(),
                json!({"error":"The browser session changed. Try again."}));
        }
    }
    for endpoint in [list, receipts.as_str()] {
        assert_eq!(send("GET", endpoint, &active_scope, Value::Null).await.status(), StatusCode::OK);
    }
    assert_eq!(send("POST", preview, &active_scope, draft).await.status(), StatusCode::OK);
    let response = send("GET", list, &active_scope, Value::Null).await;
    let bytes = to_bytes(response.into_body(), 8192).await.unwrap();
    let current: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(current["schedules"][0]["revision"], 1);
    assert_eq!(current["schedules"][0]["time"], "12:00");
    assert_eq!(current["schedules"][0]["enabled"], false);
}

#[tokio::test]
async fn draft_preview_matches_schedule_time_and_dispatch_scope_without_saving() {
    use futures_util::{SinkExt, StreamExt};
    use std::time::Duration;
    use tokio::net::{TcpListener, TcpStream};
    use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async,
        tungstenite::{Message, client::IntoClientRequest}};

    type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

    async fn subscribe_preview(socket: &mut Socket, draft: &Value) {
        socket.send(Message::Text(json!({"type":"subscribe","views":[{"topic":"schedule_preview","draft":draft}]})
            .to_string().into())).await.unwrap();
    }

    async fn live_preview(socket: &mut Socket) -> Value {
        tokio::time::timeout(Duration::from_secs(3), async {
            while let Some(Ok(message)) = socket.next().await {
                let Message::Text(text) = message else { continue; };
                let frame: Value = serde_json::from_str(text.as_str()).unwrap();
                if frame["type"] == "view" {
                    assert_eq!(frame["view"]["topic"], "schedule_preview");
                    return frame["data"].clone();
                }
            }
            panic!("schedule preview socket closed before the requested view");
        }).await.unwrap()
    }

    let (_temp, app, friend) = fixture().await;
    let owner = auth::random();
    let owner_digest = auth::digest(&owner);
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [owner_digest])?;
        db.execute_batch(r#"
            UPDATE sroster_character SET latest='{"bot_controls":true,"return_controls":true}' WHERE id=1;
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES (2,'Offline','Legion',1,1,datetime('now','-180 seconds'),unixepoch(),'{"bot_controls":true,"return_controls":true}','[]'),
                   (3,'Town disabled','Legion',1,1,CURRENT_TIMESTAMP,unixepoch(),'{"bot_controls":true,"return_controls":false}','[]');
        "#)?;
        Ok(())
    }).await.unwrap();

    let api = router(app.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap(); });
    let watch = async |session: &str, draft: &Value| {
        let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
        request.headers_mut().insert("origin", app.origin.parse().unwrap());
        request.headers_mut().insert("cookie", format!("sroster_session={session}").parse().unwrap());
        let (mut socket, _) = connect_async(request).await.unwrap();
        subscribe_preview(&mut socket, draft).await;
        socket
    };
    let send = async |method: &str, path: &str, session: &str, csrf: bool, body: Value| {
        let request = Request::builder().method(method).uri(path)
            .header("cookie", format!("sroster_session={session}"))
            .header("content-type", "application/json");
        let request = if csrf { request.header("x-csrf-token", "fixture-csrf") } else { request };
        let response = api.clone().oneshot(request.body(Body::from(body.to_string())).unwrap()).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 8192).await.unwrap();
        (status, serde_json::from_slice::<Value>(&bytes).unwrap())
    };
    let preview = "/api/schedules/preview";
    let local = (chrono::Utc::now() + chrono::Duration::hours(6)).with_timezone(&chrono_tz::America::New_York);
    let draft = json!({"scope":"all_owned","character":null,"action":"return_to_town",
        "time":local.format("%H:%M").to_string(),"days":[1,2,3,4,5,6,7],"timezone":"America/New_York","enabled":true});
    let request_preview = async |session: &str, body: Value| send("POST", preview, session, true, body).await;
    let (status, all) = request_preview(&owner, draft.clone()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(all["scope"], "all_owned");
    assert!(all["character"].is_null());
    assert_eq!(all["timezone"], "America/New_York");
    assert_eq!(all["selected_count"], 3);
    assert_eq!(all["eligible_now"], 1);
    let next = all["next_at"].as_i64().unwrap();
    assert!(next > chrono::Utc::now().timestamp());
    let local_clock = DateTime::from_timestamp(next + all["utc_offset_seconds"].as_i64().unwrap(), 0).unwrap();
    assert_eq!(local_clock.format("%H:%M").to_string(), draft["time"].as_str().unwrap());
    let mut fleet_watch = watch(&owner, &draft).await;
    assert_eq!(live_preview(&mut fleet_watch).await, all);
    app.db(|db| {
        db.execute("UPDATE sroster_character SET received_at=datetime('now','-91 seconds') WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    let stale = live_preview(&mut fleet_watch).await;
    assert_eq!(stale, request_preview(&owner, draft.clone()).await.1);
    assert_eq!(stale["eligible_now"], 0);
    app.db(|db| {
        db.execute("UPDATE sroster_character SET received_at=CURRENT_TIMESTAMP WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    assert_eq!(live_preview(&mut fleet_watch).await, all);

    assert_eq!(send("POST", preview, &owner, false, draft.clone()).await.0, StatusCode::FORBIDDEN);
    let mut invalid_zone = draft.clone();
    invalid_zone["timezone"] = json!("Unknown/Zone");
    assert_eq!(request_preview(&owner, invalid_zone.clone()).await.0, StatusCode::BAD_REQUEST);
    subscribe_preview(&mut fleet_watch, &invalid_zone).await;
    assert!(live_preview(&mut fleet_watch).await.is_null());
    subscribe_preview(&mut fleet_watch, &draft).await;
    assert_eq!(live_preview(&mut fleet_watch).await, all);

    let mut modified = draft.clone();
    modified["days"] = json!([1,1]);
    assert_eq!(request_preview(&owner, modified).await.0, StatusCode::BAD_REQUEST);
    let mut modified = draft.clone();
    modified["action"] = json!("start_bot");
    assert_eq!(request_preview(&owner, modified).await.1["eligible_now"], 2);

    let mut individual = draft.clone();
    individual["scope"] = json!("character");
    individual["character"] = json!(1);
    individual["enabled"] = json!(false);
    assert_eq!(request_preview(&friend, individual.clone()).await.0, StatusCode::NOT_FOUND);
    let mut individual_watch = watch(&friend, &individual).await;
    assert!(live_preview(&mut individual_watch).await.is_null());
    app.db(|db| {
        db.execute(r#"UPDATE sroster_friendgrant SET permissions='["run_bot"]' WHERE character_id=1"#, [])?;
        Ok(())
    }).await.unwrap();
    let (status, shared) = request_preview(&friend, individual.clone()).await;
    assert_eq!(status, StatusCode::OK);
    let (_, choices) = send("GET", "/api/schedules", &friend, false, Value::Null).await;
    let friend_binding = target_binding(&choices, 1);
    assert_eq!(shared["character"], json!({"id":1,"server":"Legion","name":"Blade","binding":friend_binding}));
    let (_, choices) = send("GET", "/api/schedules", &owner, false, Value::Null).await;
    let owner_binding = target_binding(&choices, 1);
    assert_ne!(owner_binding, friend_binding);
    individual["target_binding"] = owner_binding;
    assert_eq!(request_preview(&friend, individual.clone()).await.0, StatusCode::CONFLICT);
    subscribe_preview(&mut individual_watch, &individual).await;
    assert!(live_preview(&mut individual_watch).await.is_null());
    individual["target_binding"] = friend_binding;
    assert_eq!(request_preview(&friend, individual.clone()).await.0, StatusCode::OK);
    subscribe_preview(&mut individual_watch, &individual).await;
    assert_eq!(live_preview(&mut individual_watch).await, shared);
    app.db(|db| {
        db.execute("INSERT INTO dashboard_pins(player,encoded) VALUES(2,'fixture')", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    assert!(live_preview(&mut individual_watch).await.is_null());
    assert_eq!(request_preview(&friend, individual.clone()).await.0, StatusCode::LOCKED);
    app.db(|db| {
        db.execute("DELETE FROM dashboard_pins WHERE player=2", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    assert_eq!(live_preview(&mut individual_watch).await, shared);

    assert_eq!(shared["selected_count"], 1);
    assert_eq!(shared["eligible_now"], 1);
    assert!(shared["next_at"].is_null());
    assert!(shared["utc_offset_seconds"].is_null());
    let (_, friend_fleet) = request_preview(&friend, draft.clone()).await;
    assert_eq!(friend_fleet["selected_count"], 0);
    assert_eq!(friend_fleet["eligible_now"], 0);
    app.db(|db| {
        assert!(!db.prepare("SELECT 1 FROM schedules")?.exists([])?);
        assert!(!db.prepare("SELECT 1 FROM gameplay_commands")?.exists([])?);
        db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    assert!(live_preview(&mut individual_watch).await.is_null());
    assert_eq!(request_preview(&friend, individual).await.0, StatusCode::NOT_FOUND);

    let id = Uuid::new_v4();
    let mut edit = draft.clone();
    edit["revision"] = json!(0);
    assert_eq!(send("PUT", &format!("/api/schedules/{id}"), &owner, true, edit).await.0, StatusCode::OK);
    let (_, saved) = send("GET", "/api/schedules", &owner, false, Value::Null).await;
    assert_eq!(saved["schedules"][0]["next_at"], all["next_at"]);
    assert_eq!(saved["schedules"][0]["next_utc_offset_seconds"], all["utc_offset_seconds"]);
    assert!(saved["schedules"][0]["last_utc_offset_seconds"].is_null());
    let count = app.db(move |db| {
        let now = chrono::Utc::now().timestamp();
        db.execute("UPDATE schedules SET next_at=?1 WHERE id=?2", params![now,id.to_string()])?;
        tick(db, now)?;
        Ok(db.query_row("SELECT last_count FROM schedules WHERE id=?1", [id.to_string()], |row| row.get::<_,u32>(0))?)
    }).await.unwrap();
    assert_eq!(json!(count), all["eligible_now"]);
    server.abort();
}

#[tokio::test]
async fn schedule_list_uses_the_offset_at_each_occurrence() {
    let (_temp, app, session) = fixture().await;
    let last = secs("2026-11-01T05:30:00Z");
    let next = next_time(last, 90, 1 << 6, chrono_tz::America::New_York).unwrap();
    app.db(move |db| {
        db.execute("INSERT INTO schedules(id,actor,action,minute,weekdays,timezone,enabled,revision,next_at,last_at)
            VALUES('fall',2,'start_bot',90,64,'America/New_York',1,1,?1,?2),
                  ('paused',2,'stop_bot',90,64,'Asia/Kathmandu',0,2,?1,?2),
                  ('utc',2,'start_bot',90,64,'UTC',1,1,?1,NULL),
                  ('legacy',2,'stop_bot',90,64,'Legacy/Unavailable',0,1,?1,?2)",
            params![next, last])?;
        Ok(())
    }).await.unwrap();
    let response = router(app).oneshot(Request::get("/api/schedules")
        .header("cookie", format!("sroster_session={session}")).body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body: Value = serde_json::from_slice(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap();
    let rows = body["schedules"].as_array().unwrap();
    let find = |id| rows.iter().find(|row| row["id"] == id).unwrap();
    let fall = find("fall");
    assert_eq!(fall["timezone_supported"], true);
    assert_eq!(fall["last_at"], last);
    assert_eq!(fall["last_utc_offset_seconds"], -14_400);
    assert_eq!(fall["next_at"], secs("2026-11-08T06:30:00Z"));
    assert_eq!(fall["next_utc_offset_seconds"], -18_000);
    let paused = find("paused");
    assert!(paused["next_at"].is_null());
    assert!(paused["next_utc_offset_seconds"].is_null());
    assert_eq!(paused["last_utc_offset_seconds"], 20_700);
    assert_eq!(find("utc")["next_utc_offset_seconds"], 0);
    let legacy = find("legacy");
    assert_eq!(legacy["timezone_supported"], false);
    assert_eq!(legacy["last_at"], last);
    assert!(legacy["last_utc_offset_seconds"].is_null());
}

#[tokio::test]
async fn a_due_schedule_with_an_unavailable_zone_pauses_without_holding_up_other_players() {
    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let owner_digest = auth::digest(&owner);
    let legacy = Uuid::new_v4();
    let healthy = Uuid::new_v4();
    let now = chrono::Utc::now().timestamp();
    let last = now - 30;
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [owner_digest])?;
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.bot_controls',json('true')) WHERE id=1", [])?;
        db.execute("INSERT INTO schedules(id,actor,character,action,minute,weekdays,timezone,enabled,revision,next_at,last_at,last_count)
            VALUES(?1,2,1,'start_bot',90,127,'Legacy/Unavailable',1,7,?3-1,?4,1),
                  (?2,1,NULL,'stop_bot',90,127,'UTC',1,1,?3,NULL,NULL)",
            params![legacy.to_string(), healthy.to_string(), now, last])?;
        db.execute("INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
            VALUES('prior',?1,2,1,1,'start_bot','queued',?2,unixepoch()+60)",
            params![format!("schedule/{legacy}/{last}/1"), last])?;
        db.execute("INSERT INTO schedule_commands(schedule,command) VALUES(?1,'prior')", [legacy.to_string()])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let call = async |method: &str, path: &str, session: &str, body: Value| {
        let response = api.clone().oneshot(Request::builder().method(method).uri(path)
            .header("cookie", format!("sroster_session={session}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap();
        let status = response.status();
        let data = to_bytes(response.into_body(), 8192).await.unwrap();
        (status, serde_json::from_slice::<Value>(&data).unwrap())
    };
    let list = async |session: &str| call("GET", "/api/schedules", session, Value::Null).await;
    let path = format!("/api/schedules/{legacy}");
    let receipts = format!("{path}/receipts");
    let initial = list(&friend).await.1;
    assert_eq!(initial["schedules"][0]["enabled"], true);
    assert_eq!(initial["schedules"][0]["timezone_supported"], false);
    assert!(initial["schedules"][0]["next_at"].is_null());

    app.db(move |db| {
        let changes = tick(db, now)?;
        assert_eq!(changes.actors.into_iter().collect::<Vec<_>>(), vec![1, 2]);
        assert_eq!(changes.targets.into_iter().collect::<Vec<_>>(), vec![1]);
        let second = tick(db, now)?;
        assert!(second.actors.is_empty());
        assert!(second.targets.is_empty());
        assert_eq!(db.query_row("SELECT count(*) FROM gameplay_commands WHERE actor=2", [], |row| row.get::<_, u32>(0))?, 1);
        Ok(())
    }).await.unwrap();
    let paused_list = list(&friend).await.1;
    let paused = &paused_list["schedules"][0];
    assert_eq!(paused["enabled"], false);
    assert_eq!(paused["timezone"], "Legacy/Unavailable");
    assert_eq!(paused["time"], "01:30");
    assert_eq!(paused["revision"], 8);
    assert_eq!(paused["last_at"], last);
    assert_eq!(paused["last_count"], 1);
    assert!(paused["next_at"].is_null());
    let old_run = call("GET", &receipts, &friend, Value::Null).await.1;
    assert_eq!(old_run["commands"][0]["id"], "prior");
    assert_eq!(old_run["commands"][0]["status"], "cancelled");
    assert_eq!(call("GET", &receipts, &owner, Value::Null).await.0, StatusCode::NOT_FOUND);
    let normal_list = list(&owner).await.1;
    assert_eq!(normal_list["schedules"].as_array().unwrap().len(), 1);
    let normal = &normal_list["schedules"][0];
    assert_eq!(normal["id"], json!(healthy));
    assert_eq!(normal["enabled"], true);
    assert_eq!(normal["last_at"], now);
    assert_eq!(normal["last_count"], 1);
    assert!(normal["next_at"].as_i64().unwrap() > now);

    assert_eq!(call("PATCH", &path, &friend, json!({"revision":7,"enabled":true})).await.0, StatusCode::CONFLICT);
    assert_eq!(call("PATCH", &path, &friend, json!({"revision":8,"enabled":true})).await.0, StatusCode::BAD_REQUEST);
    let repair = json!({"revision":8,"scope":"character","character":1,"target_binding":target_binding(&paused_list, 1),
        "action":"start_bot","time":"01:30","days":[1,2,3,4,5,6,7],"timezone":"UTC","enabled":false});
    assert_eq!(call("PUT", &path, &friend, repair).await.0, StatusCode::OK);
    assert_eq!(call("PATCH", &path, &friend, json!({"revision":9,"enabled":true})).await.0, StatusCode::OK);
    let repaired_list = list(&friend).await.1;
    let repaired = &repaired_list["schedules"][0];
    assert_eq!(repaired["enabled"], true);
    assert_eq!(repaired["timezone_supported"], true);
    assert!(repaired["next_at"].as_i64().unwrap() > now);
    assert_eq!(call("GET", &receipts, &friend, Value::Null).await.1, old_run);
}

#[tokio::test]
async fn a_single_character_schedule_requires_review_after_an_account_change() {
    let (_temp, app, friend) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let at = chrono::Utc::now().timestamp() - 5;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let report = async |offset: i64, account: i64, session: &str| {
        let response = api.clone().oneshot(Request::post("/v1/report")
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(json!({"version":1,"server":"Legion","name":"Blade",
                "at":at+offset,"level":114,"game_account_id":account,"game_session":session,"bot_controls":true})
                .to_string())).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
    };
    let id = Uuid::new_v4().to_string();
    let path = format!("/api/schedules/{id}");
    let call = async |method: &str, route: &str, payload: Value| {
        let response = api.clone().oneshot(Request::builder().method(method).uri(route)
            .header("cookie", format!("sroster_session={friend}"))
            .header("x-csrf-token", "fixture-csrf").header("content-type", "application/json")
            .body(Body::from(payload.to_string())).unwrap()).await.unwrap();
        let status = response.status();
        let body: Value = serde_json::from_slice(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap();
        (status, body)
    };
    let edit = |revision, binding: &Value| json!({"revision":revision,"scope":"character","character":1,"target_binding":binding,
        "action":"stop_bot","time":"00:00","days":[1,2,3,4,5,6,7],"timezone":"UTC","enabled":true});
    let state = async || {
        let (status, state) = call("GET", "/api/schedules", Value::Null).await;
        assert_eq!(status, StatusCode::OK);
        state
    };
    let account = async || {
        let schedule = id.clone();
        app.db(move |db| {
            Ok(db.query_row("SELECT a.number FROM schedule_accounts b JOIN sroster_gameaccount a ON a.id=b.account
                WHERE b.schedule=?1", [schedule], |row| row.get::<_, i64>(0))?)
        }).await.unwrap()
    };
    let run = async |offset: i64| {
        let schedule = id.clone();
        app.db(move |db| {
            let now = chrono::Utc::now().timestamp() + offset;
            db.execute("UPDATE schedules SET next_at=?1 WHERE id=?2", params![now,schedule])?;
            Ok(tick(db, now)?.targets)
        }).await.unwrap()
    };

    report(0, 17, &"a".repeat(32)).await;
    let original_binding = target_binding(&state().await, 1);
    assert_eq!(call("PUT", &path, edit(0, &Value::Null)).await.0, StatusCode::CONFLICT);
    assert_eq!(call("PUT", &path, edit(0, &original_binding)).await.0, StatusCode::OK);
    assert_eq!(account().await, 17);
    assert_eq!(run(0).await.into_iter().collect::<Vec<_>>(), [1]);

    report(1, 17, &"b".repeat(32)).await;
    let same_account = state().await;
    assert_eq!(same_account["schedules"][0]["revision"], 1);
    assert_eq!(same_account["schedules"][0]["enabled"], true);
    assert_eq!(same_account["schedules"][0]["available"], true);
    assert_eq!(target_binding(&same_account, 1), original_binding);

    report(2, 18, &"c".repeat(32)).await;
    let paused = state().await;
    assert_eq!(paused["schedules"][0]["revision"], 2);
    assert_eq!(paused["schedules"][0]["enabled"], false);
    assert_eq!(paused["schedules"][0]["available"], false);
    assert!(paused["schedules"][0]["character"].is_null());
    let current_binding = target_binding(&paused, 1);
    assert_ne!(current_binding, original_binding);
    assert_eq!(paused["characters"], json!([{"id":1,"name":"Blade","server":"Legion","binding":current_binding}]));
    assert_eq!(account().await, 17);
    assert!(run(1).await.is_empty());
    assert_eq!(call("PUT", &path, edit(1, &original_binding)).await.0, StatusCode::CONFLICT);
    assert_eq!(call("PUT", &path, edit(2, &original_binding)).await.0, StatusCode::CONFLICT);
    let new_path = format!("/api/schedules/{}", Uuid::new_v4());
    assert_eq!(call("PUT", &new_path, edit(0, &original_binding)).await.0, StatusCode::CONFLICT);
    let mut stale_preview = edit(0, &original_binding);
    stale_preview.as_object_mut().unwrap().remove("revision");
    assert_eq!(call("POST", "/api/schedules/preview", stale_preview).await.0, StatusCode::CONFLICT);
    assert_eq!(state().await["schedules"].as_array().unwrap().len(), 1);
    assert_eq!(call("PATCH", &path, json!({"revision":2,"enabled":true})).await.0, StatusCode::NOT_FOUND);
    app.db(|db| {
        assert!(db.prepare("SELECT 1 FROM gameplay_commands WHERE status='cancelled' AND target=1")?.exists([])?);
        Ok(())
    }).await.unwrap();

    assert_eq!(call("PUT", &path, edit(2, &current_binding)).await.0, StatusCode::OK);
    assert_eq!(state().await["schedules"][0]["available"], true);
    assert_eq!(account().await, 18);
    assert_eq!(run(2).await.into_iter().collect::<Vec<_>>(), [1]);
}

#[tokio::test]
async fn schedule_changes_withdraw_unpermitted_dispatches() {
    let (_temp, app, _) = fixture().await;
    let owner = auth::random();
    let credential = format!("sroster_{}", auth::random());
    let owner_digest = auth::digest(&owner);
    let installation_digest = auth::digest(&credential);
    let login = "0123456789abcdef0123456789abcdef";
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [owner_digest])?;
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [installation_digest])?;
        db.execute_batch(r#"
            UPDATE sroster_character SET latest=json_set(latest,'$.bot_controls',json('true')) WHERE id=1;
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES (2,'Runner','Legion',1,1,CURRENT_TIMESTAMP,unixepoch(),'{"bot_controls":true}','[]'),
                   (3,'Scout','Legion',1,1,CURRENT_TIMESTAMP,unixepoch(),'{"bot_controls":true}','[]'),
                   (4,'Archer','Legion',1,1,CURRENT_TIMESTAMP,unixepoch(),'{"bot_controls":true}','[]');
        "#)?;
        for character in 1..=4 {
            crate::social::bind_report(db, character, 1, None, None, Some(login))?;
        }
        Ok(())
    }).await.unwrap();

    let api = router(app.clone());
    let browser = async |method: &str, path: &str, body: Value| {
        api.clone().oneshot(Request::builder().method(method).uri(path)
            .header("cookie", format!("sroster_session={owner}"))
            .header("x-csrf-token", "fixture-csrf").header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap()
    };
    let publisher = async |path: &str, body: Value| {
        api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap()
    };
    let claim = async |name: &str| {
        let response = publisher("/v1/commands/next", json!({"server":"Legion","name":name,
            "game_session":login,"authorize_dispatch":true})).await;
        assert_eq!(response.status(), StatusCode::OK);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap()
    };
    let authorize = async |id: &str, name: &str| {
        publisher(&format!("/v1/commands/{id}/authorize"),
            json!({"server":"Legion","name":name,"game_session":login})).await.status()
    };
    let receipts = async |path: &str| {
        let response = browser("GET", path, Value::Null).await;
        assert_eq!(response.status(), StatusCode::OK);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap()
    };
    let expire = async |id: &str| {
        let id = id.to_string();
        app.db(move |db| {
            db.execute("UPDATE gameplay_commands SET expires=unixepoch() WHERE id=?1", [id])?;
            Ok(())
        }).await.unwrap();
    };
    let draft = json!({"revision":0,"scope":"all_owned","character":null,"action":"stop_bot",
        "days":[1,2,3,4,5,6,7],"time":"01:30","timezone":"UTC","enabled":true});

    for method in ["PATCH", "PUT", "DELETE"] {
        let schedule = Uuid::new_v4();
        let path = format!("/api/schedules/{schedule}");
        let run_path = format!("{path}/receipts");
        assert_eq!(browser("PUT", &path, draft.clone()).await.status(), StatusCode::OK);
        app.db(move |db| {
            let now = chrono::Utc::now().timestamp();
            db.execute("UPDATE schedules SET next_at=?1 WHERE id=?2", params![now, schedule.to_string()])?;
            tick(db, now)?;
            Ok(())
        }).await.unwrap();
        let run = receipts(&run_path).await;
        let commands = run["commands"].as_array().unwrap();
        assert_eq!(commands.len(), 4);
        let command = |name: &str| {
            commands.iter().find(|row| row["name"] == name).unwrap()["id"].as_str().unwrap()
        };
        let (blade, runner, scout, archer) = (command("Blade"), command("Runner"), command("Scout"), command("Archer"));
        assert_eq!(claim("Blade").await["command"]["id"], blade);
        assert_eq!(claim("Runner").await["command"]["id"], runner);
        assert_eq!(authorize(runner, "Runner").await, StatusCode::NO_CONTENT);
        assert_eq!(claim("Archer").await["command"]["id"], archer);
        expire(archer).await;

        let response = match method {
            "PATCH" => browser("PATCH", &path, json!({"revision":1,"enabled":false})).await,
            "PUT" => {
                let mut edit = draft.clone();
                edit["revision"] = json!(1);
                edit["time"] = json!("02:30");
                browser("PUT", &path, edit).await
            }
            _ => browser("DELETE", &format!("{path}?revision=1"), Value::Null).await,
        };
        assert_eq!(response.status(), if method == "DELETE" { StatusCode::NO_CONTENT } else { StatusCode::OK });
        let batch_path = format!("/api/commands/receipts?ids={blade},{runner},{scout},{archer}");
        let statuses = receipts(&batch_path).await;
        assert_eq!(statuses["commands"][0]["status"], "cancelled");
        assert_eq!(statuses["commands"][1]["status"], "dispatched");
        assert_eq!(statuses["commands"][2]["status"], "cancelled");
        assert_eq!(statuses["commands"][3]["status"], "expired");
        if method != "DELETE" {
            let run = receipts(&run_path).await;
            assert_eq!(run["commands"][0]["status"], "expired"); // Archer sorts first.
            assert_eq!(run["commands"][1]["status"], "cancelled");
        }
        assert!(claim("Scout").await["command"].is_null());
        assert_eq!(authorize(blade, "Blade").await, StatusCode::NOT_FOUND);

        expire(runner).await;
        let individual = format!("/api/characters/2/commands?id={runner}");
        assert_eq!(receipts(&individual).await["commands"][0]["status"], "unconfirmed");
        let ack = publisher(&format!("/v1/commands/{runner}/ack"),
            json!({"server":"Legion","name":"Runner","success":true})).await;
        assert_eq!(ack.status(), StatusCode::NO_CONTENT);
        assert_eq!(receipts(&individual).await["commands"][0]["status"], "done");
    }
}

#[tokio::test]
async fn open_schedule_views_follow_runs_and_current_author_access() {
    use futures_util::{SinkExt, StreamExt};
    use std::time::Duration;
    use tokio::net::{TcpListener, TcpStream};
    use tokio_tungstenite::{
        MaybeTlsStream, WebSocketStream, connect_async,
        tungstenite::{Message, client::IntoClientRequest},
    };

    type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
    async fn projection(socket: &mut Socket, topic: &str) -> Value {
        tokio::time::timeout(Duration::from_secs(2), async {
            while let Some(message) = socket.next().await {
                let message = message.unwrap();
                if let Message::Text(text) = message {
                    let frame: Value = serde_json::from_str(text.as_str()).unwrap();
                    if frame["type"] == "view" {
                        assert_eq!(frame["view"]["topic"], topic);
                        return frame["data"].clone();
                    }
                }
            }
            panic!("schedule view closed before sending its projection")
        }).await.unwrap()
    }

    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let credential = format!("sroster_{}", auth::random());
    let owner_digest = auth::digest(&owner);
    let installation_digest = auth::digest(&credential);
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [owner_digest])?;
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [installation_digest])?;
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.bot_controls',json('true')) WHERE id=1", [])?;
        db.execute(r#"UPDATE sroster_friendgrant SET permissions='["run_bot","training_area"]' WHERE character_id=1"#, [])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let schedule = Uuid::new_v4();
    let path = format!("/api/schedules/{schedule}");
    let receipt_path = format!("{path}/receipts");
    let browser = async |method: &str, uri: &str, session: &str, data: Value| {
        api.clone().oneshot(Request::builder().method(method).uri(uri)
            .header("cookie", format!("sroster_session={session}"))
            .header("x-csrf-token", "fixture-csrf").header("content-type", "application/json")
            .body(Body::from(data.to_string())).unwrap()).await.unwrap()
    };
    let publisher = async |uri: &str, data: Value| {
        api.clone().oneshot(Request::post(uri)
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(data.to_string())).unwrap()).await.unwrap()
    };
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let watch = async |session: &str| {
        let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
        request.headers_mut().insert("origin", app.origin.parse().unwrap());
        request.headers_mut().insert("cookie", format!("sroster_session={session}").parse().unwrap());
        let (mut socket, _) = connect_async(request).await.unwrap();
        let roster = socket.next().await.unwrap().unwrap();
        let data: Value = serde_json::from_str(roster.to_text().unwrap()).unwrap();
        assert!(data["view_topics"].as_array().unwrap().contains(&json!("schedule_list")));
        assert!(data["view_topics"].as_array().unwrap().contains(&json!("schedule_run")));
        socket.send(Message::Text(json!({"type":"subscribe","views":[
            {"topic":"schedule_list"},{"topic":"schedule_run","schedule":schedule}
        ]}).to_string().into())).await.unwrap();
        socket
    };
    let mut author = watch(&friend).await;
    let mut other = watch(&owner).await;
    let author_list = projection(&mut author, "schedule_list").await;
    assert_eq!(author_list["schedules"], json!([]));
    assert!(projection(&mut author, "schedule_run").await.is_null());
    assert_eq!(projection(&mut other, "schedule_list").await["schedules"], json!([]));
    assert!(projection(&mut other, "schedule_run").await.is_null());

    let http = browser("GET", "/api/schedules", &friend, Value::Null).await;
    let list: Value = serde_json::from_slice(&to_bytes(http.into_body(), 8192).await.unwrap()).unwrap();
    let binding = target_binding(&author_list, 1);
    assert_eq!(target_binding(&list, 1), binding);
    let create = json!({"revision":0,"scope":"character","character":1,"target_binding":binding,"action":"start_bot",
        "days":[1,2,3,4,5,6,7],"time":"08:00","timezone":"UTC","enabled":true});
    assert_eq!(browser("PUT", &path, &friend, create).await.status(), StatusCode::OK);
    let saved = projection(&mut author, "schedule_list").await;
    assert_eq!(saved["schedules"][0]["id"], json!(schedule));
    assert_eq!(projection(&mut author, "schedule_run").await, json!({"at":null,"commands":[]}));
    assert_eq!(browser("GET", &receipt_path, &owner, Value::Null).await.status(), StatusCode::NOT_FOUND);
    assert!(tokio::time::timeout(Duration::from_millis(150), other.next()).await.is_err());

    let run = async |at: i64| {
        let changed = app.db(move |db| {
            db.execute("UPDATE schedules SET next_at=?2 WHERE id=?1", params![schedule.to_string(), at])?;
            tick(db, at)
        }).await.unwrap();
        changed.notify(&app);
    };
    let at = chrono::Utc::now().timestamp();
    run(at).await;
    let current = projection(&mut author, "schedule_list").await;
    assert_eq!(current["schedules"][0]["last_at"], at);
    assert_eq!(current["schedules"][0]["last_count"], 1);
    let queued = projection(&mut author, "schedule_run").await;
    assert_eq!(queued["at"], at);
    assert_eq!(queued["commands"][0]["status"], "queued");
    let read = browser("GET", &receipt_path, &friend, Value::Null).await;
    assert_eq!(read.status(), StatusCode::OK);
    assert_eq!(queued, serde_json::from_slice::<Value>(&to_bytes(read.into_body(), 8192).await.unwrap()).unwrap());

    let claim = publisher("/v1/commands/next", json!({"server":"Legion","name":"Blade"})).await;
    assert_eq!(claim.status(), StatusCode::OK);
    let claimed: Value = serde_json::from_slice(&to_bytes(claim.into_body(), 8192).await.unwrap()).unwrap();
    let command = queued["commands"][0]["id"].as_str().unwrap();
    assert_eq!(claimed["command"]["id"], command);
    assert_eq!(projection(&mut author, "schedule_run").await["commands"][0]["status"], "dispatched");
    assert_eq!(publisher(&format!("/v1/commands/{command}/ack"), json!({"server":"Legion","name":"Blade","success":true}))
        .await.status(), StatusCode::NO_CONTENT);
    assert_eq!(projection(&mut author, "schedule_run").await["commands"][0]["status"], "done");

    app.db(|db| {
        db.execute(r#"UPDATE sroster_friendgrant SET permissions='["training_area"]' WHERE character_id=1"#, [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    let withdrawn = projection(&mut author, "schedule_list").await;
    assert_eq!(withdrawn["characters"], json!([]));
    assert!(withdrawn["schedules"][0]["character"].is_null());
    assert_eq!(withdrawn["schedules"][0]["available"], false);
    assert_eq!(projection(&mut author, "schedule_run").await, json!({"at":at,"commands":[]}));
    run(at + 1).await;
    let skipped = projection(&mut author, "schedule_list").await;
    assert_eq!(skipped["schedules"][0]["last_count"], 0);
    assert_eq!(projection(&mut author, "schedule_run").await, json!({"at":at+1,"commands":[]}));

    assert_eq!(browser("DELETE", &format!("{path}?revision=1"), &friend, Value::Null).await.status(), StatusCode::NO_CONTENT);
    assert_eq!(projection(&mut author, "schedule_list").await["schedules"], json!([]));
    assert!(projection(&mut author, "schedule_run").await.is_null());
    server.abort();
}

#[tokio::test]
async fn selected_schedule_requires_run_bot_through_claim_and_receipt_reads() {
    let (_temp, app, friend) = fixture().await;
    let api = router(app.clone());
    let schedule = Uuid::new_v4();
    let owner = auth::random();
    let publisher = format!("sroster_{}", auth::random());
    let session_hash = auth::digest(&owner);
    let publisher_hash = auth::digest(&publisher);
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [session_hash])?;
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [publisher_hash])?;
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.bot_controls',json('true'))", [])?;
        db.execute(r#"UPDATE sroster_friendgrant SET permissions='["training_area"]'"#, [])?;
        Ok(())
    }).await.unwrap();
    let path = format!("/api/schedules/{schedule}");
    let request = async |method: &str, path: &str, session: &str, body: Value| {
        let response = api.clone().oneshot(Request::builder().method(method).uri(path)
            .header("cookie", format!("sroster_session={session}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 8192).await.unwrap();
        (status, serde_json::from_slice::<Value>(&bytes).unwrap_or_default())
    };
    let mut draft = json!({"revision":0,"scope":"character","character":1,"action":"stop_bot",
        "days":[1,2,3,4,5,6,7],"time":"08:00","timezone":"UTC","enabled":true});
    let list = "/api/schedules";
    let receipts = format!("{path}/receipts");
    assert_eq!(request("GET", list, &friend, Value::Null).await.1["characters"], json!([]));
    assert_eq!(request("PUT", &path, &friend, draft.clone()).await.0, 404);
    app.db(|db| {
        db.execute(r#"UPDATE sroster_friendgrant SET permissions='["run_bot","training_area"]'"#, [])?;
        Ok(())
    }).await.unwrap();
    let choices = request("GET", list, &friend, Value::Null).await.1;
    draft["target_binding"] = target_binding(&choices, 1);
    assert_eq!(request("PUT", &path, &friend, draft).await.0, 200);
    let now = chrono::Utc::now().timestamp();
    let login = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    app.db(move |db| {
        crate::social::bind_report(db, 1, 1, None, None, Some(login))?;
        db.execute("UPDATE schedules SET next_at=?1", [now])?;
        tick(db, now)?;
        tick(db, now)?;
        let captured: String = db.query_row("SELECT game_session FROM command_accounts", [], |row| row.get(0))?;
        assert_eq!(captured, login);
        Ok(())
    }).await.unwrap();
    let result = request("GET", &receipts, &friend, Value::Null).await.1;
    assert_eq!(result["commands"].as_array().unwrap().len(), 1);
    assert_eq!(result["commands"][0]["status"], "queued");
    assert_eq!(request("GET", &receipts, &owner, Value::Null).await.0, 404);
    app.db(move |db| {
        db.execute(r#"UPDATE sroster_friendgrant SET permissions='["training_area"]'"#, [])?;
        db.execute("UPDATE schedules SET next_at=?1", [now + 1])?;
        Ok(())
    }).await.unwrap();
    let gone = request("GET", list, &friend, Value::Null).await.1;
    assert_eq!(gone["characters"], json!([]));
    assert_eq!(gone["schedules"][0]["available"], false);
    assert!(gone["schedules"][0]["character"].is_null());
    assert_eq!(request("GET", &receipts, &friend, Value::Null).await.1["commands"], json!([]));
    let reply = api.clone().oneshot(Request::post("/v1/commands/next")
        .header("authorization", format!("Bearer {publisher}"))
        .header("content-type", "application/json")
        .body(Body::from(json!({"server":"Legion","name":"Blade"}).to_string())).unwrap()).await.unwrap();
    assert_eq!(reply.status(), 200);
    let body: Value = serde_json::from_slice(&to_bytes(reply.into_body(), 8192).await.unwrap()).unwrap();
    assert_eq!(body["command"], Value::Null);
    app.db(move |db| {
        tick(db, now + 1)?;
        assert_eq!(db.query_row("SELECT status FROM gameplay_commands", [], |row| row.get::<_, String>(0))?, "cancelled");
        assert_eq!(db.query_row("SELECT last_count FROM schedules", [], |row| row.get::<_, i64>(0))?, 0);
        db.execute(r#"UPDATE sroster_friendgrant SET permissions='["run_bot"]'"#, [])?;
        db.execute("UPDATE schedules SET next_at=?1", [now + 2])?;
        tick(db, now + 2)?;
        db.execute("UPDATE sroster_friendgrant SET permissions='[]'", [])?;
        Ok(())
    }).await.unwrap();
    let pause = json!({"revision":1,"enabled":false});
    assert_eq!(request("PATCH", &path, &owner, pause.clone()).await.0, 404);
    assert_eq!(request("PATCH", &path, &friend, pause.clone()).await, (StatusCode::OK, json!({"revision":2})));
    assert_eq!(request("PATCH", &path, &friend, pause).await.0, 409);
    let resume = json!({"revision":2,"enabled":true});
    assert_eq!(request("PATCH", &path, &friend, resume.clone()).await.0, 404);
    app.db(move |db| {
        assert_eq!(db.query_row("SELECT count(*) FROM gameplay_commands WHERE status='cancelled'", [], |r| r.get::<_, i64>(0))?, 2);
        db.execute(r#"UPDATE sroster_friendgrant SET permissions='["run_bot"]'"#, [])?;
        db.execute("UPDATE schedules SET next_at=?1", [now + 3])?;
        tick(db, now + 3)?;
        assert_eq!(db.query_row("SELECT count(*) FROM gameplay_commands", [], |r| r.get::<_, i64>(0))?, 2);
        Ok(())
    }).await.unwrap();
    assert_eq!(request("PATCH", &path, &friend, resume).await, (StatusCode::OK, json!({"revision":3})));
}

#[tokio::test]
async fn schedule_api_and_clock_check_scope_once_per_occurrence() {
    let (_temp, app, friend) = fixture().await;
    let id = Uuid::new_v4();
    let api = router(app.clone());
    let owner = auth::random();
    let hash = auth::digest(&owner);
    let now = chrono::Utc::now().timestamp();
    app.db(move |db| {
        db.execute(
            "INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)",
            [hash],
        )?;
        db.execute(
            "UPDATE sroster_character SET latest=json_set(latest,'$.bot_controls',1)",
            [],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    let save = |session: &str, body: Value| {
        Request::put(format!("/api/schedules/{id}"))
            .header("cookie", format!("sroster_session={session}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    };
    let mut body = json!({"revision":0,"scope":"character","character":1,"action":"stop_bot","days":[1,2,3,4,5],"time":"08:00","timezone":"Europe/Istanbul","enabled":true});
    assert_eq!(
        api.clone()
            .oneshot(save(&friend, body.clone()))
            .await
            .unwrap()
            .status(),
        404
    );
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play'", [])?;
        Ok(())
    })
    .await
    .unwrap();
    let response = api.clone().oneshot(Request::get("/api/schedules")
        .header("cookie", format!("sroster_session={friend}"))
        .body(Body::empty()).unwrap()).await.unwrap();
    let choices: Value = serde_json::from_slice(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap();
    body["target_binding"] = target_binding(&choices, 1);
    assert_eq!(
        api.clone()
            .oneshot(save(&friend, body.clone()))
            .await
            .unwrap()
            .status(),
        200
    );
    assert_eq!(
        api.clone()
            .oneshot(save(&friend, body.clone()))
            .await
            .unwrap()
            .status(),
        409
    );
    assert_eq!(
        api.clone()
            .oneshot(save(&owner, body.clone()))
            .await
            .unwrap()
            .status(),
        404
    );
    let key = id.to_string();
    let key2 = key.clone();
    app.db(move |db| {
        db.execute(
            "UPDATE schedules SET next_at=?1 WHERE id=?2",
            params![now, key],
        )?;
        tick(db, now)?;
        tick(db, now)?;
        let count: i64 = db.query_row(
            "SELECT count(*) FROM gameplay_commands WHERE status='queued'",
            [],
            |r| r.get(0),
        )?;
        assert_eq!(count, 1);
        Ok(())
    })
    .await
    .unwrap();
    body["revision"] = json!(1);
    body["enabled"] = json!(false);
    assert_eq!(
        api.clone()
            .oneshot(save(&friend, body.clone()))
            .await
            .unwrap()
            .status(),
        200
    );
    body["revision"] = json!(2);
    body["enabled"] = json!(true);
    assert_eq!(
        api.clone()
            .oneshot(save(&friend, body.clone()))
            .await
            .unwrap()
            .status(),
        200
    );
    app.db(move |db| {
        assert_eq!(
            db.query_row("SELECT status FROM gameplay_commands", [], |r| r
                .get::<_, String>(0))?,
            "cancelled"
        );
        // Restart after the minute expires never catches up old gameplay actions.
        db.execute("UPDATE schedules SET next_at=?1", [now - 60])?;
        tick(db, now)?;
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        db.execute("UPDATE schedules SET next_at=?1", [now + 1])?;
        tick(db, now + 1)?;
        assert_eq!(
            db.query_row(
                "SELECT last_count FROM schedules WHERE id=?1",
                [key2],
                |r| r.get::<_, i64>(0)
            )?,
            0
        );
        assert_eq!(
            db.query_row("SELECT count(*) FROM gameplay_commands", [], |r| r
                .get::<_, i64>(0))?,
            1
        );
        Ok(())
    })
    .await
    .unwrap();
    let get = Request::get("/api/schedules")
        .header("cookie", format!("sroster_session={friend}"))
        .body(Body::empty())
        .unwrap();
    let reply = api.clone().oneshot(get).await.unwrap();
    let data: Value =
        serde_json::from_slice(&to_bytes(reply.into_body(), 8192).await.unwrap()).unwrap();
    assert!(data["schedules"][0]["character"].is_null());
    assert_eq!(data["schedules"][0]["available"], false);
    body["revision"] = json!(3);
    body["character"] = Value::Null;
    assert_eq!(
        api.clone()
            .oneshot(save(&friend, body.clone()))
            .await
            .unwrap()
            .status(),
        400
    );
    body["scope"] = json!("all_owned");
    body.as_object_mut().unwrap().remove("target_binding");
    assert_eq!(
        api.clone()
            .oneshot(save(&friend, body))
            .await
            .unwrap()
            .status(),
        200
    );
    app.db(move |db| {
        db.execute("UPDATE sroster_character SET owner_id=1", [])?;
        db.execute(
            "INSERT INTO sroster_friendgrant(access,character_id,grantee_id) VALUES('play',1,2)",
            [],
        )?;
        db.execute("UPDATE schedules SET next_at=?1", [now + 2])?;
        tick(db, now + 2)?;
        assert_eq!(
            db.query_row("SELECT count(*) FROM gameplay_commands", [], |r| r
                .get::<_, i64>(0))?,
            1
        );
        Ok(())
    })
    .await
    .unwrap();
    let delete = Request::delete(format!("/api/schedules/{id}?revision=4"))
        .header("cookie", format!("sroster_session={friend}"))
        .header("x-csrf-token", "fixture-csrf")
        .body(Body::empty())
        .unwrap();
    assert_eq!(api.oneshot(delete).await.unwrap().status(), 204);
}

#[tokio::test]
async fn travel_schedules_dispatch_only_for_the_matching_action_and_current_grant() {
    let (_tmp, app, _friend) = fixture().await;
    app.db(|db|{
        let now=chrono::Utc::now().timestamp();
        db.execute_batch("UPDATE sroster_friendgrant SET access='play';
            UPDATE sroster_character SET latest=json_object('bot_controls',json('true'),'return_controls',json('true'));")?;
        for (id,action) in [("return","return_to_town"),("leave","disconnect")] {
            db.execute("INSERT INTO schedules VALUES(?1,2,1,?2,0,127,'UTC',1,1,?3,NULL,NULL)",params![id,action,now])?;
        }
        tick(db,now)?;
        assert_eq!(db.query_row("SELECT count(*) FROM gameplay_commands WHERE action='return_to_town'",[],|r|r.get::<_,i64>(0))?,1);
        assert_eq!(db.query_row("SELECT last_count FROM schedules WHERE id='leave'",[],|r|r.get::<_,i64>(0))?,0);
        db.execute_batch("UPDATE sroster_character SET latest=json_object('bot_controls',json('true'),'disconnect_controls',json('true'));")?;
        db.execute("UPDATE schedules SET next_at=?1",[now+1])?;
        tick(db,now+1)?;
        assert_eq!(db.query_row("SELECT count(*) FROM gameplay_commands WHERE action='disconnect'",[],|r|r.get::<_,i64>(0))?,1);
        db.execute("UPDATE schedules SET next_at=?1",[now+2])?;
        db.execute("DELETE FROM sroster_friendgrant",[])?;
        tick(db,now+2)?;
        assert_eq!(db.query_row("SELECT count(*) FROM gameplay_commands",[],|r|r.get::<_,i64>(0))?,2);
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn receipts_follow_the_last_run_and_current_target_access() {
    let (_temp, app, friend) = fixture().await;
    let service = router(app.clone());
    let selected = Uuid::new_v4();
    let all_owned = Uuid::new_v4();
    let owner = auth::random();
    let owner_hash = auth::digest(&owner);
    let now = chrono::Utc::now().timestamp();
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [owner_hash])?;
        db.execute_batch("UPDATE sroster_friendgrant SET access='play';
            INSERT INTO sroster_gameaccount VALUES(1,'Legion',101,1);
            UPDATE sroster_character SET account_id=1,latest=json_object('bot_controls',1);
            INSERT INTO sroster_installation VALUES(2,'Other PC','other',CURRENT_TIMESTAMP,NULL,2);")?;
        for (schedule,target) in [(selected,Some(1)),(all_owned,None)] {
            db.execute("INSERT INTO schedules(id,actor,character,action,minute,weekdays,timezone,enabled,revision,next_at)
                VALUES(?1,2,?2,'start_bot',0,127,'UTC',1,1,?3)",params![schedule.to_string(),target,now])?;
        }
        db.execute("INSERT INTO schedule_accounts(schedule,account) VALUES(?1,1)", [selected.to_string()])?;
        Ok(())
    }).await.unwrap();
    let read = |id: Uuid, session: &str| {
        let request = Request::get(format!("/api/schedules/{id}/receipts"))
            .header("cookie", format!("sroster_session={session}"))
            .body(Body::empty())
            .unwrap();
        service.clone().oneshot(request)
    };
    let results = |id: Uuid| {
        let reply = read(id, &friend);
        async move {
            let reply = reply.await.unwrap();
            assert_eq!(reply.status(), 200);
            serde_json::from_slice::<Value>(&to_bytes(reply.into_body(), 8192).await.unwrap())
                .unwrap()
        }
    };
    assert_eq!(results(selected).await, json!({"at":null,"commands":[]}));
    assert_eq!(read(selected, &owner).await.unwrap().status(), 404);
    app.db(move |db| {
        // Both characters joined after the all-owned schedule was created.
        for (name, enabled) in [("New arrival",true),("Disabled",false)] {
            db.execute("INSERT INTO sroster_character(server,name,reported_at,received_at,latest,xp_samples,owner_id,installation_id)
                VALUES('Legion',?1,?2,CURRENT_TIMESTAMP,json_object('bot_controls',?3),'[]',2,2)",
                params![name,now,enabled])?;
        }
        tick(db,now)?;
        Ok(())
    }).await.unwrap();
    let first = results(selected).await;
    assert_eq!(first["commands"].as_array().unwrap().len(), 1);
    assert_eq!(first["commands"][0]["name"], "Blade");
    assert_eq!(first["commands"][0]["status"], "queued");
    let owned = results(all_owned).await;
    assert_eq!(owned["commands"].as_array().unwrap().len(), 1);
    assert_eq!(owned["commands"][0]["name"], "New arrival");
    app.db(move |db| {
        db.execute(
            "UPDATE gameplay_commands SET status='done',completed=?1",
            [now],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(results(selected).await["commands"][0]["completed"], now);
    app.db(move |db| {
        db.execute("UPDATE schedules SET next_at=?1", [now + 1])?;
        tick(db, now + 1)?;
        Ok(())
    })
    .await
    .unwrap();
    let second = results(selected).await;
    assert_eq!(second["at"], now + 1);
    assert_eq!(second["commands"].as_array().unwrap().len(), 1);
    assert_ne!(second["commands"][0]["id"], first["commands"][0]["id"]);
    app.db(|db| {
        db.execute(
            "UPDATE sroster_character SET account_id=NULL WHERE id=1",
            [],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(results(selected).await["commands"], json!([]));
    app.db(|db| {
        db.execute("UPDATE sroster_character SET account_id=1 WHERE id=1", [])?;
        db.execute("UPDATE sroster_friendgrant SET access='read'", [])?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(results(selected).await["commands"], json!([]));
}
