use crate::{db::App, history::record_report, telemetry::Previous};
use serde_json::json;

#[tokio::test]
async fn death_recap_is_idempotent_and_requires_the_current_login_and_character_access() {
    use crate::{auth, router, tests::fixture};
    use axum::{body::{Body, to_bytes}, http::{Request, StatusCode}};
    use serde_json::Value;
    use tower::ServiceExt;

    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let owner = auth::random();
    let at = chrono::Utc::now().timestamp() - 5;
    let (digest, owner_digest) = (auth::digest(&token), auth::digest(&owner));
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'csrf',unixepoch()+600)", [owner_digest])?;
        db.execute_batch(r#"INSERT INTO alert_preferences(player,revision,in_app,shared,kinds) VALUES
            (1,1,1,0,'["death"]'),(2,1,1,1,'["death"]');"#)?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let post = async |path: &str, body: Value| {
        api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap().status()
    };
    let read = async |path: &str, viewer: &str| {
        let response = api.clone().oneshot(Request::get(path).header("cookie", format!("sroster_session={viewer}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        let status = response.status();
        let body = to_bytes(response.into_body(), 65536).await.unwrap();
        (status, serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null))
    };
    let current = "a".repeat(32);
    let previous = "b".repeat(32);
    let report = |time, account, session: &str| json!({
        "version":1,"level":114,"server":"Legion","name":"Blade","at":time,
        "game_account_id":account,"game_session":session,"game_locale":22,
    });
    let context = json!({"hits":[{"before_ms":17,"skill":714,"skill_name":"Bite","damage":84,"fatal":true,
        "attacker":{"kind":"monster","model":1933,"name":"Wolf","native_rank":0}}],
        "hp":[{"before_ms":7000,"hp":100,"max":100},{"before_ms":750,"hp":71,"max":null},
            {"before_ms":500,"hp":84,"max":100},{"before_ms":17,"hp":84,"max":100},{"before_ms":0,"hp":0,"max":100}],
        "buffs":[{"id":4,"name":"Shield"}]});
    let event = |session: &str| json!({"id":uuid::Uuid::new_v4(),"at":at+1,"kind":"death",
        "death_recap":{"session":session,"context":context}});
    let batch = |events| json!({"server":"Legion","name":"Blade","at":at+1,"events":events});
    assert_eq!(post("/v1/report", report(at, 17, &previous)).await, 204);
    assert_eq!(post("/v1/report", report(at+1, 17, &current)).await, 204);
    let mut invalid = event(&current);
    invalid["death_recap"]["context"]["hits"][0]["before_ms"] = json!(30_001);
    assert_eq!(post("/v1/events", batch(json!([invalid]))).await, 400);
    let mut unordered_health = event(&current);
    unordered_health["death_recap"]["context"]["hp"].as_array_mut().unwrap().swap(1, 2);
    assert_eq!(post("/v1/events", batch(json!([unordered_health]))).await, 400);
    let mut transport = event(&current);
    transport["kind"] = json!("transport_death");
    assert_eq!(post("/v1/events", batch(json!([transport]))).await, 400);
    let potions = json!({"covered":true,"uses":[{"before_ms":4750,"model":644,"kind":"hp","name":"Can İksiri (Büyük)"}]});
    let mut found = event(&current);
    found["death_recap_potions"] = potions.clone();
    let mut expired = event(&previous);
    expired["death_recap_potions"] = potions.clone();
    let mut malformed = found.clone();
    malformed["death_recap_potions"]["uses"][0]["before_ms"] = json!(30_001);
    assert_eq!(post("/v1/events", batch(json!([malformed]))).await, 400);
    let unattached = json!({"id":uuid::Uuid::new_v4(),"kind":"death","at":at+1,"death_recap_potions":potions});
    assert_eq!(post("/v1/events", batch(json!([unattached]))).await, 400);
    let mut player = event(&current);
    player["death_recap"]["context"]["hits"][0]["attacker"] =
        json!({"kind":"player","model":null,"name":"Rival","native_rank":null});
    player["death_recap_fatal_pvp"] = json!(2);
    let mut impossible = found.clone();
    impossible["death_recap_fatal_pvp"] = json!(2);
    assert_eq!(post("/v1/events", batch(json!([impossible]))).await, 400);
    let mut unknown_state = player.clone();
    unknown_state["death_recap_fatal_pvp"] = json!(3);
    assert_eq!(post("/v1/events", batch(json!([unknown_state]))).await, 400);
    let mut unnamed = event(&current);
    unnamed["death_recap"]["context"]["hits"][0]["attacker"] = Value::Null;
    let mut ambiguous = event(&current);
    let hits = ambiguous["death_recap"]["context"]["hits"].as_array_mut().unwrap();
    hits.push(context["hits"][0].clone());
    let accepted = batch(json!([expired, found, unnamed, ambiguous, player,
        {"id":uuid::Uuid::new_v4(),"kind":"death","at":at+1}]));
    assert_eq!(post("/v1/events", accepted.clone()).await, 204);
    assert_eq!(post("/v1/events", accepted).await, 204);

    let (status, page) = read("/api/history?kind=death", &friend).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["total"], 6);
    let entries = page["events"].as_array().unwrap();
    assert_eq!(entries[4]["has_death_recap"], true);
    assert!(entries[0].get("has_death_recap").is_none() && entries[5].get("has_death_recap").is_none());
    let path = format!("/api/history/deaths/{}/recap", entries[4]["id"]);
    let mut expected = context.clone();
    expected["potions"] = potions;
    assert_eq!(read(&path, &friend).await, (StatusCode::OK, expected.clone()));
    assert_eq!(read(&path, &owner).await, (StatusCode::OK, expected));
    let older_path = format!("/api/history/deaths/{}/recap", entries[3]["id"]);
    assert!(read(&older_path, &owner).await.1.get("potions").is_none());
    let player_path = format!("/api/history/deaths/{}/recap", entries[1]["id"]);
    assert_eq!(read(&player_path, &friend).await.1["fatal_pvp"], 2);
    assert!(read(&path, &friend).await.1.get("fatal_pvp").is_none());
    assert_eq!(read(&path, "no_session").await.0, StatusCode::UNAUTHORIZED);
    let (_, inbox) = read("/api/alerts", &friend).await;
    let summaries = inbox["alerts"].as_array().unwrap().iter().filter_map(|row| row.get("death_summary")).collect::<Vec<_>>();
    assert_eq!(summaries, vec![&json!({"killer":"Rival","damage":84}), &json!({"killer":"Wolf","damage":84})]);
    assert!(!inbox.to_string().contains("\"hits\""));
    assert!(!inbox.to_string().contains("\"fatal_pvp\""));
    app.db(|db| { db.execute("DELETE FROM sroster_friendgrant", [])?; Ok(()) }).await.unwrap();
    assert_eq!(read(&path, &friend).await.0, StatusCode::NOT_FOUND);
    assert_eq!(read("/api/alerts", &friend).await.1["alerts"], json!([]));

    assert_eq!(post("/v1/report", report(at+2, 18, &previous)).await, 204);
    assert_eq!(read(&path, &owner).await.0, StatusCode::NOT_FOUND);
    let (_, inbox) = read("/api/alerts", &owner).await;
    assert!(inbox["alerts"].as_array().unwrap().iter().all(|row| row.get("death_summary").is_none()));
}

#[tokio::test]
async fn history_search_keeps_the_native_locale_of_each_accepted_receipt() {
    use crate::{auth, router, tests::fixture};
    use axum::{body::{Body, to_bytes}, http::Request};
    use serde_json::Value;
    use tower::ServiceExt;

    let (_tmp, app, viewer) = fixture().await;
    let api = router(app.clone());
    let publisher = format!("sroster_{}", auth::random());
    let digest = auth::digest(&publisher);
    let at = chrono::Utc::now().timestamp() - 5;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at-1])?;
        db.execute("INSERT INTO character_events(character,event_key,at,kind,label,amount)
            VALUES(1,'legacy',?1,'drop','IŞIK',900)", [at-1])?;
        Ok(())
    }).await.unwrap();
    let post = async |path: &str, body: Value| {
        api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {publisher}"))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap().status()
    };
    let report = async |at, game_locale: Option<i64>| {
        assert_eq!(post("/v1/report", json!({
            "version":1,"server":"Legion","name":"Blade","level":114,"at":at,"game_locale":game_locale
        })).await, 204);
    };
    let events = async |at, rows: Vec<Value>| {
        assert_eq!(post("/v1/events", json!({"server":"Legion","name":"Blade","at":at,"events":rows})).await, 204);
    };
    let read = async |filters: &str| {
        let response = api.clone().oneshot(Request::get(format!("/api/history?range=7d&{filters}"))
            .header("cookie", format!("sroster_session={viewer}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 65_536).await.unwrap()).unwrap()
    };
    let name = "IŞIK I\u{0307}NCİ";
    let drop = |at, model, tid2| json!({
        "id":uuid::Uuid::new_v4(),"at":at,"kind":"drop","amount":model,"label":name,
        "drop_item":{"source":"equipment","tid1":1,"tid2":tid2}
    });
    report(at, Some(56)).await;
    let mut native = (100..=150).map(|model| drop(at, model, 6)).collect::<Vec<_>>();
    native.push(drop(at, 151, 4));
    let retry = native[0].clone();
    events(at, native).await;
    report(at + 1, None).await;
    events(at + 1, vec![retry, drop(at + 1, 901, 6)]).await;

    let q = "%C4%B1%C5%9F%C4%B1k%20inci";
    let filtered = format!("kind=drops&item_type=weapons&item={q}");
    let first = read(&filtered).await;
    assert_eq!(first["events"].as_array().unwrap().len(), 50);
    assert_eq!(first["events"][0]["label"], name);
    assert_eq!(first["events"][0]["amount"], 150);
    assert!(first["events"][0].get("game_locale").is_none());
    let before = first["next"].as_str().unwrap();
    let older = read(&format!("{filtered}&before={before}")).await;
    assert_eq!(older["events"].as_array().unwrap().len(), 1);
    assert_eq!(older["events"][0]["amount"], 100);
    assert!(older["next"].is_null());
    let generic = read(&format!("kind=drop&q={q}")).await;
    assert_eq!(generic["events"][0]["amount"], 151);
    let standard = read("kind=drops&item=i%C5%9Fik").await;
    assert_eq!(standard["events"].as_array().unwrap().len(), 2);
    assert_eq!(standard["events"][0]["amount"], 901);
    assert_eq!(standard["events"][1]["amount"], 900);
    assert_eq!(read("kind=drops&item=100").await["events"][0]["label"], name);

    app.db(|db| { db.execute("DELETE FROM sroster_friendgrant", [])?; Ok(()) }).await.unwrap();
    assert_eq!(read(&filtered).await["events"], json!([]));
}

#[tokio::test]
async fn finite_history_pages_refresh_when_a_row_or_the_next_cursor_expires() {
    use crate::{router, tests::fixture};
    use axum::{body::{Body, to_bytes}, http::Request};
    use rusqlite::params;
    use serde_json::Value;
    use tower::ServiceExt;

    let (_tmp, app, viewer) = fixture().await;
    let day = 86_400;
    let cutoff = chrono::Utc::now().timestamp() - day;
    let oldest = cutoff + 120;
    app.db(move |db| {
        let mut insert = db.prepare("INSERT INTO character_events(character,account,event_key,at,kind,label)
            SELECT id,account_id,?1,?2,'unique',?3 FROM sroster_character WHERE id=1")?;
        for offset in 0..51 {
            insert.execute(params![format!("duration-match:{offset}"), oldest + offset, "Boundary match"])?;
        }
        insert.execute(params!["duration-filtered", oldest - 1, "Unrelated sighting"])?;
        insert.execute(params!["duration-expired", cutoff - 1, "Boundary match"])?;
        Ok(())
    }).await.unwrap();
    let api = router(app);
    let read = async |query: &str| {
        let response = api.clone().oneshot(Request::get(format!("/api/history?kind=unique&{query}"))
            .header("cookie", format!("sroster_session={viewer}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 65_536).await.unwrap()).unwrap()
    };

    let first = read("range=24h&q=boundary").await;
    assert_eq!(first["events"].as_array().unwrap().len(), 50);
    assert_eq!(first["events"][49]["at"], oldest + 1);
    assert_eq!(first["expires_at"], oldest + day + 1);
    let next = first["next"].as_str().unwrap();
    let older = read(&format!("range=24h&q=boundary&before={next}")).await;
    assert_eq!(older["events"].as_array().unwrap().len(), 1);
    assert_eq!(older["events"][0]["at"], oldest);
    assert_eq!(older["next"], Value::Null);
    assert_eq!(older["expires_at"], oldest + day + 1);

    let empty = read("range=24h&q=absent").await;
    assert_eq!(empty["events"], json!([]));
    assert_eq!(empty["expires_at"], Value::Null);
    let all = read("range=all&q=boundary").await;
    assert!(all["next"].is_string());
    assert_eq!(all["expires_at"], Value::Null);
}

#[tokio::test]
async fn alchemy_pages_and_markers_share_the_inclusive_period_boundary() {
    use super::{AlchemyRange, alchemy_history_version};
    use crate::{db::ApiError, router, tests::fixture};
    use axum::{body::{Body, to_bytes}, http::{Request, StatusCode}};
    use rusqlite::params;
    use serde_json::Value;
    use tower::ServiceExt;

    let (_tmp, app, viewer) = fixture().await;
    let now = chrono::Utc::now().timestamp();
    let day = 86_400;
    let oldest = now - day + 120;
    app.db(move |db| {
        let add = |key: &str, at, private_owner: Option<i64>| -> rusqlite::Result<()> {
            db.execute("INSERT INTO character_events(character,account,event_key,at,kind,label,private_owner)
                SELECT id,account_id,?1,?2,'alchemy_attempt',?1,?3 FROM sroster_character WHERE id=1",
                params![key, at, private_owner])?;
            db.execute("INSERT INTO alchemy_attempts(event,slot,success) VALUES(last_insert_rowid(),13,1)", [])?;
            Ok(())
        };
        add("First attempt at cutoff", oldest, None)?;
        add("Second attempt at cutoff", oldest, None)?;
        for offset in 0..49 {
            add(&format!("Recent attempt {offset}"), now - offset, None)?;
        }
        add("Weekly attempt", now - 7 * day + 120, None)?;
        add("Monthly attempt", now - 30 * day + 120, None)?;
        add("Owner-only attempt", oldest - 12, Some(1))?;

        let at_cutoff = alchemy_history_version(db, 2, 1, AlchemyRange::Day, oldest + day)?;
        assert_eq!(at_cutoff["count"], 51);
        assert_eq!(at_cutoff["expires_at"], oldest + day + 1);
        let after = alchemy_history_version(db, 2, 1, AlchemyRange::Day, oldest + day + 1)?;
        assert_eq!(after["count"], 49);
        assert_eq!(after["latest_id"], at_cutoff["latest_id"]);
        assert_eq!(after["expires_at"], now - 48 + day + 1);
        let empty = alchemy_history_version(db, 2, 1, AlchemyRange::Day, now + day + 1)?;
        assert_eq!(empty, json!({"count":0,"latest_id":null,"expires_at":null}));
        for (range, count) in [(AlchemyRange::Week, 52), (AlchemyRange::Month, 53)] {
            let marker = alchemy_history_version(db, 2, 1, range, now)?;
            assert_eq!(marker["count"], count);
            assert_eq!(marker["expires_at"], now + 121);
        }
        Ok(())
    }).await.unwrap();

    let api = router(app.clone());
    let read = async |query: &str| {
        let response = api.clone().oneshot(Request::get(format!("/api/history?character=1&kind=alchemy_attempt&{query}"))
            .header("cookie", format!("sroster_session={viewer}")).body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 65_536).await.unwrap()).unwrap()
    };
    let page = read("range=24h").await;
    assert_eq!(page["events"].as_array().unwrap().len(), 50);
    assert_eq!(page["events"][49]["label"], "Second attempt at cutoff");
    assert_eq!(page["expires_at"], oldest + day + 1);
    let older = read(&format!("range=24h&before={}", page["next"].as_str().unwrap())).await;
    assert_eq!(older["events"].as_array().unwrap().len(), 1);
    assert_eq!(older["events"][0]["label"], "First attempt at cutoff");
    assert_eq!(older["expires_at"], page["expires_at"]);

    app.db(move |db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1 AND grantee_id=2", [])?;
        assert!(matches!(alchemy_history_version(db, 2, 1, AlchemyRange::Day, now),
            Err(ApiError(StatusCode::NOT_FOUND, _))));
        Ok(())
    }).await.unwrap();
    let revoked = read("range=24h").await;
    assert_eq!(revoked["events"], json!([]));
    assert_eq!(revoked["expires_at"], Value::Null);
}

#[tokio::test]
async fn live_job_levels_and_full_reports_share_one_durable_history() {
    use crate::{auth, live::Change, router, tests::fixture};
    use axum::{Router, body::{Body, to_bytes}, http::Request};
    use serde_json::Value;
    use tower::ServiceExt;

    let (temp, app, friend) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let base = chrono::Utc::now().timestamp() - 15;
    app.db(move |db| {
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [base - 1])?;
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let call = async |api: &Router, path: &str, payload: Option<Value>| {
        let request = match payload {
            Some(payload) => Request::post(path).header("authorization", format!("Bearer {credential}"))
                .header("content-type", "application/json").body(Body::from(payload.to_string())),
            None => Request::get(path).header("cookie", format!("sroster_session={friend}")).body(Body::empty()),
        }.unwrap();
        let response = api.clone().oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        let bytes = to_bytes(response.into_body(), 65_536).await.unwrap();
        (status, serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null))
    };
    let first = "a".repeat(32);
    let second = "b".repeat(32);
    let reported = |time: i64, session: &str, account, job: &str, level| json!({"version":1,"server":"Legion","name":"Blade",
        "at":base+time,"level":114,"game_account_id":account,"game_session":session,"job_type":job,"job_level":level});
    let live = |anchor: i64, time: i64, session: &str, sequence, job: &str, level| json!({"server":"Legion","name":"Blade",
        "at":base+anchor,"observed_at":base+time,"sequence":sequence,"teleport":0,"game_session":session,
        "values":{"job_type":job,"job_level":level}});
    let report = "/v1/report";
    let upload = "/v1/telemetry/live";
    let job_history = "/api/history?character=1&kind=job_level_up&range=24h";
    assert_eq!(call(&api, report, Some(reported(0, &first, 17, "Hunter", 2))).await.0, 204);
    assert_eq!(call(&api, upload, Some(live(0, 0, &first, 1, "Hunter", 99))).await.0, 204);
    assert_eq!(call(&api, job_history, None).await.1["events"], json!([]));
    let mut changes = app.view_changes.subscribe();
    let gain = live(0, 2, &first, 2, "Hunter", 3);
    assert_eq!(call(&api, upload, Some(gain.clone())).await.0, 204);
    assert!(std::iter::from_fn(|| changes.try_recv().ok()).any(|change| matches!(change, Change::HistoryEvents(1))));
    let (status, result) = call(&api, job_history, None).await;
    assert_eq!(status, 200);
    assert_eq!(result["events"][0]["amount"], 3);
    assert_eq!(result["events"][0]["at"], base + 2);
    assert_eq!(call(&api, upload, Some(gain)).await.0, 204);
    assert!(changes.try_recv().is_err());
    assert_eq!(call(&api, report, Some(reported(1, &first, 17, "Hunter", 2))).await.0, 204);

    // Reopen the same database with a fresh telemetry cache.
    let restarted = App::new(temp.path().join("test.db"), app.origin.to_string()).await.unwrap();
    let api = router(restarted.clone());
    assert_eq!(call(&api, upload, Some(live(1, 3, &first, 2, "Hunter", 4))).await.0, 204);
    assert_eq!(call(&api, report, Some(reported(3, &first, 17, "Hunter", 3))).await.0, 204);
    assert_eq!(call(&api, report, Some(reported(4, &first, 17, "Hunter", 4))).await.0, 204);
    let read = call(&api, job_history, None).await.1;
    assert_eq!(read["events"].as_array().unwrap().len(), 2);
    assert_eq!(read["events"][0]["elapsed_seconds"], 1);

    assert_eq!(call(&api, upload, Some(live(4, 5, &first, 3, "Trader", 9))).await.0, 204);
    assert_eq!(call(&api, upload, Some(live(4, 6, &first, 4, "Trader", 10))).await.0, 204);
    assert_eq!(call(&api, upload, Some(live(4, 7, &first, 5, "Trader", 8))).await.0, 204);
    let mut incomplete = live(4, 7, &first, 6, "Trader", 30);
    incomplete["values"].as_object_mut().unwrap().remove("job_type");
    assert_eq!(call(&api, upload, Some(incomplete)).await.0, 204);
    assert_eq!(call(&api, report, Some(reported(8, &second, 17, "Trader", 8))).await.0, 204);
    assert_eq!(call(&api, upload, Some(live(8, 9, &first, 1, "Trader", 9))).await.0, 409);
    assert_eq!(call(&api, upload, Some(live(8, 9, &second, 1, "Trader", 9))).await.0, 204);
    assert_eq!(call(&api, report, Some(reported(10, &first, 29, "Trader", 40))).await.0, 204);

    restarted.db(move |db| {
        let levels = db.prepare("SELECT e.at,e.kind,e.amount,e.previous,t.elapsed FROM character_events e
            LEFT JOIN character_level_times t ON t.event=e.id
            WHERE e.kind IN ('job_level_up','job_level_down','job_reset') ORDER BY e.at,e.id")?
            .query_map([], |row| Ok((row.get::<_, i64>(0)? - base, row.get::<_, String>(1)?,
                row.get::<_, Option<i64>>(2)?, row.get::<_, Option<i64>>(3)?, row.get::<_, Option<i64>>(4)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        assert_eq!(levels, [
            (2, "job_level_up".to_owned(), Some(3), Some(2), None),
            (3, "job_level_up".to_owned(), Some(4), Some(3), Some(1)),
            (5, "job_reset".to_owned(), None, None, None),
            (6, "job_level_up".to_owned(), Some(10), Some(9), None),
            (7, "job_level_down".to_owned(), Some(8), Some(10), None),
            (9, "job_level_up".to_owned(), Some(9), Some(8), None),
        ]);
        assert!(!db.prepare("SELECT 1 FROM pending_job_progress")?.exists([])?);
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn native_level_callbacks_and_full_reports_share_one_character_timeline() {
    use crate::{auth, live::Change, router, tests::fixture};
    use axum::{body::Body, http::{Request, StatusCode}};
    use serde_json::Value;
    use uuid::Uuid;
    use tower::ServiceExt;

    let (_tmp, app, _) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let base = chrono::Utc::now().timestamp() - 25;
    app.db(move |db| {
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [base - 1])?;
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute_batch(r#"INSERT INTO alert_preferences(player,revision,in_app,shared,kinds)
            VALUES(1,1,1,0,'["level_up"]');"#)?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let session = "a".repeat(32);
    let send = async |path: &str, body: Value| {
        api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap()
    };
    let full = async |seconds: i64, level, account| {
        let response = send("/v1/report", json!({"version":1,"server":"Legion","name":"Blade","at":base+seconds,
            "level":level,"game_account_id":account,"game_session":&session})).await;
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        assert_eq!(response.headers()["x-sroster-live-level-ups"].to_str().unwrap(), "1");
    };
    let callback = |seconds: i64, level, session: &str| json!({
        "id":Uuid::new_v4(), "at":base+seconds, "kind":"level_up", "amount":level, "level_session":session
    });
    let events = async |reported: i64, event: Value| {
        send("/v1/events", json!({"server":"Legion","name":"Blade","at":base+reported,"events":[event]})).await.status()
    };

    full(0, 50, 17).await;
    let mut changes = app.view_changes.subscribe();
    let first = callback(4, 51, &session);
    assert_eq!(events(0, first.clone()).await, StatusCode::NO_CONTENT);
    assert!(matches!(changes.try_recv(), Ok(Change::HistoryEvents(1))));
    assert!(matches!(changes.try_recv(), Ok(Change::AlertInbox(None))));
    assert_eq!(events(0, first.clone()).await, StatusCode::NO_CONTENT);
    assert!(matches!(changes.try_recv(), Err(tokio::sync::broadcast::error::TryRecvError::Empty)));

    full(1, 50, 17).await;
    assert_eq!(events(1, callback(5, 52, &"b".repeat(32))).await, StatusCode::NO_CONTENT);
    assert_eq!(events(1, callback(5, 54, &session)).await, StatusCode::NO_CONTENT);
    assert_eq!(events(1, callback(5, 256, &session)).await, StatusCode::BAD_REQUEST);
    assert_eq!(events(1, callback(5, 52, &session)).await, StatusCode::NO_CONTENT);
    full(5, 51, 17).await;
    full(6, 52, 17).await;
    assert_eq!(events(6, first).await, StatusCode::NO_CONTENT);

    full(8, 53, 17).await;
    assert_eq!(events(8, callback(8, 53, &session)).await, StatusCode::NO_CONTENT);
    full(10, 52, 17).await;
    assert_eq!(events(10, callback(8, 53, &session)).await, StatusCode::NO_CONTENT);
    assert_eq!(events(10, callback(11, 53, &session)).await, StatusCode::NO_CONTENT);
    full(12, 55, 29).await;

    app.db(move |db| {
        let timeline = db.prepare("SELECT e.at,e.kind,e.amount,e.previous,t.elapsed FROM character_events e
            LEFT JOIN character_level_times t ON t.event=e.id WHERE e.kind IN ('level_up','level_down') ORDER BY e.at,e.id")?
            .query_map([], |r| Ok((r.get::<_, i64>(0)? - base, r.get::<_, String>(1)?, r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?, r.get::<_, Option<i64>>(4)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        assert_eq!(timeline, [
            (4,"level_up".to_owned(),51,50,None), (5,"level_up".to_owned(),52,51,Some(1)),
            (8,"level_up".to_owned(),53,52,Some(3)), (10,"level_down".to_owned(),52,53,None),
            (11,"level_up".to_owned(),53,52,None),
        ]);
        assert_eq!(db.query_row("SELECT count(*) FROM gameplay_alerts WHERE recipient=1 AND kind='level_up'",
            [], |r| r.get::<_, i64>(0))?, 4);
        assert!(!db.prepare("SELECT 1 FROM pending_character_levels")?.exists([])?);
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn native_alert_callbacks_refresh_history_and_inboxes_before_the_next_report() {
    use crate::{auth, live::Change, router, tests::fixture};
    use axum::{body::{Body, to_bytes}, http::{Request, StatusCode}};
    use serde_json::Value;
    use tower::ServiceExt;
    use uuid::Uuid;

    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let owner_digest = auth::digest(&owner);
    let credential = format!("sroster_{}", auth::random());
    let publisher_digest = auth::digest(&credential);
    let report_at = chrono::Utc::now().timestamp() - 5;
    let pet_session = "a".repeat(32);
    let current_session = pet_session.clone();
    app.db(move |db| {
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [report_at])?;
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [publisher_digest])?;
        crate::social::bind_report(db, 1, 1, None, None, Some(&current_session))?;
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'csrf',unixepoch()+600)", [owner_digest])?;
        db.execute_batch(r#"INSERT INTO alert_preferences(player,revision,in_app,shared,kinds) VALUES
            (1,1,1,0,'["alchemy","attack","gm","hunter","thief","transport_death"]'),
            (2,1,1,1,'["hunter"]');"#)?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let mut events: Vec<_> = [
        ("alchemy", None), ("attack", Some("Native attacker")), ("gm", Some("Native GM")),
        ("hunter", Some("Native hunter")), ("thief", Some("Native thief")), ("transport_death", None),
    ].into_iter().map(|(kind, label)| json!({
        "id":Uuid::new_v4(), "at":report_at+4, "kind":kind, "label":label
    })).collect();
    let pet = json!({"id":Uuid::new_v4(),"at":report_at+4,"kind":"transport_death",
        "label":"Native wolf","pet_session":pet_session});
    events.push(pet.clone());
    events.push(json!({"id":Uuid::new_v4(),"at":report_at+4,"kind":"transport_death",
        "label":"Retired login pet","pet_session":"b".repeat(32)}));
    let batch = json!({"server":"Legion","name":"Blade","at":report_at,"events":events});
    let publish = async |data: &Value| {
        api.clone().oneshot(Request::post("/v1/events").header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json").body(Body::from(data.to_string())).unwrap())
            .await.unwrap().status()
    };
    let inbox = async |session: &str| {
        let response = api.clone().oneshot(Request::get("/api/alerts")
            .header("cookie", format!("sroster_session={session}")).body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap()
    };
    let mut changes = app.view_changes.subscribe();
    let mut invalid = batch.clone();
    invalid["events"] = json!([pet]);
    invalid["events"][0]["amount"] = json!(11); // Native actor IDs stay with phBot.
    assert_eq!(publish(&invalid).await, StatusCode::BAD_REQUEST);
    assert_eq!(publish(&batch).await, StatusCode::NO_CONTENT);
    assert!(matches!(changes.try_recv(), Ok(Change::HistoryEvents(1))));
    assert!(matches!(changes.try_recv(), Ok(Change::AlertInbox(None))));
    assert_eq!(publish(&batch).await, StatusCode::NO_CONTENT);
    assert!(matches!(changes.try_recv(), Err(tokio::sync::broadcast::error::TryRecvError::Empty)));

    let receipts = inbox(&owner).await;
    let mut kinds: Vec<_> = receipts["alerts"].as_array().unwrap().iter()
        .map(|alert| alert["kind"].as_str().unwrap()).collect();
    kinds.sort_unstable();
    assert_eq!(kinds, ["alchemy", "attack", "gm", "hunter", "thief", "transport_death", "transport_death"]);
    assert!(receipts["alerts"].as_array().unwrap().iter().any(|alert| alert["label"] == "Native wolf"));
    let shared = inbox(&friend).await;
    assert_eq!(shared["unread"], 1);
    assert_eq!(shared["alerts"][0]["label"], "Native hunter");
    let history = api.clone().oneshot(Request::get("/api/history?kind=deaths&character=1&range=24h")
        .header("cookie", format!("sroster_session={friend}"))
        .body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(history.status(), StatusCode::OK);
    let history: Value = serde_json::from_slice(&to_bytes(history.into_body(), 8192).await.unwrap()).unwrap();
    let deaths = history["events"].as_array().unwrap();
    assert_eq!(deaths.len(), 2);
    assert!(deaths.iter().any(|event| event["label"] == "Native wolf"));
    assert!(deaths.iter().all(|event| event.get("pet_session").is_none() && event["amount"].is_null()));
    app.db(move |db| {
        assert_eq!(db.query_row("SELECT reported_at FROM sroster_character WHERE id=1",
            [], |r| r.get::<_, i64>(0))?, report_at);
        assert_eq!(db.query_row("SELECT count(*) FROM character_events WHERE character=1",
            [], |r| r.get::<_, i64>(0))?, 7);
        assert!(!db.prepare("SELECT 1 FROM character_events WHERE label='Retired login pet'")?.exists([])?);
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn overview_recent_events_keep_five_per_card_and_share_the_live_projection() {
    use crate::{auth, router, tests::fixture};
    use axum::{body::{Body, to_bytes}, http::{Request, StatusCode}};
    use futures_util::{SinkExt, StreamExt};
    use rusqlite::params;
    use serde_json::Value;
    use std::time::Duration;
    use tokio::net::{TcpListener, TcpStream};
    use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async,
        tungstenite::{Message, client::IntoClientRequest}};
    use tower::ServiceExt;
    use uuid::Uuid;

    type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
    async fn frame(socket: &mut Socket, view: &Value) -> Value {
        tokio::time::timeout(Duration::from_secs(2), async {
            while let Some(Ok(message)) = socket.next().await {
                if let Message::Text(text) = message {
                    let body: Value = serde_json::from_str(text.as_str()).unwrap();
                    if body["type"] == "view" && &body["view"] == view {
                        return body["data"].clone();
                    }
                }
            }
            panic!("recent-events subscription closed");
        }).await.unwrap()
    }

    let (_tmp, app, viewer) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let at = chrono::Utc::now().timestamp() - 3;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute_batch("INSERT INTO sroster_gameaccount(id,owner_id,server,number)
            VALUES(1,1,'Legion',17),(2,1,'Legion',18); UPDATE sroster_character SET account_id=1 WHERE id=1;")?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at])?;
        for n in 0..6 {
            db.execute("INSERT INTO character_events(character,account,event_key,at,kind,label)
                VALUES(1,1,?1,?2,'drop',?1)", params![format!("Drop {n}"), at - 5 - (n / 2)])?;
        }
        db.execute("INSERT INTO character_events(character,account,event_key,at,kind,label,private_owner) VALUES
            (1,2,'prior',?1,'drop','Prior account',NULL),(1,1,'owner',?1,'drop','Owner only',1),
            (1,1,'boundary',?2,'death',NULL,NULL),(1,1,'transport',?1,'transport_death',NULL,NULL)",
            params![at, at - 86400])?;
        let snapshot = super::recent::snapshot(db, 2, 1, at)?;
        assert_eq!(snapshot["drops"].as_array().unwrap().iter().map(|row| row["label"].as_str().unwrap())
            .collect::<Vec<_>>(), ["Drop 1", "Drop 0", "Drop 3", "Drop 2", "Drop 5"]);
        assert_eq!(snapshot["deaths"].as_array().unwrap().len(), 1);
        assert_eq!(snapshot["expires_at"], at + 1);
        assert_eq!(super::recent::snapshot(db, 2, 1, at + 1)?["deaths"], json!([]));
        assert_eq!(super::recent::snapshot(db, 1, 1, at)?["drops"][0]["label"], "Owner only");
        Ok(())
    }).await.unwrap();

    let api = router(app.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
    request.headers_mut().insert("origin", app.origin.parse().unwrap());
    request.headers_mut().insert("cookie", format!("sroster_session={viewer}").parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    let view = json!({"topic":"recent_events","character":1});
    socket.send(Message::Text(json!({"type":"subscribe","views":[view]}).to_string().into())).await.unwrap();
    let first = frame(&mut socket, &view).await;
    assert_eq!(first["deaths"], json!([]));
    assert_eq!(first["drops"][0]["label"], "Drop 1");

    let body = json!({"name":"Blade","server":"Legion","at":at,"events":[
        {"id":Uuid::new_v4(),"kind":"drop","at":at-1,"label":"Native rare","amount":41,
            "drop_item":{"source":"equipment","tid1":1,"tid2":6,"facts":{"rare":true}}},
        {"id":Uuid::new_v4(),"kind":"death","at":at}
    ]}).to_string();
    let publish = async || {
        let reply = api.clone().oneshot(Request::post("/v1/events")
            .header("authorization", format!("Bearer {credential}")).header("content-type", "application/json")
            .body(Body::from(body.clone())).unwrap()).await.unwrap();
        assert_eq!(reply.status(), StatusCode::NO_CONTENT);
    };
    let get = || Request::get("/api/characters/1/recent-events")
        .header("cookie", format!("sroster_session={viewer}")).body(Body::empty()).unwrap();
    publish().await;
    let updated = frame(&mut socket, &view).await;
    assert_eq!(updated["drops"].as_array().unwrap().len(), 5);
    assert_eq!(updated["drops"][0]["kind"], "rare_drop");
    assert_eq!(updated["drops"][0]["label"], "Native rare");
    assert_eq!(updated["deaths"][0]["at"], at);
    let response = api.clone().oneshot(get()).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap(), updated);
    publish().await;
    assert!(tokio::time::timeout(Duration::from_millis(150), frame(&mut socket, &view)).await.is_err());

    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    assert_eq!(frame(&mut socket, &view).await, Value::Null);
    assert_eq!(api.clone().oneshot(get()).await.unwrap().status(), StatusCode::NOT_FOUND);
    server.abort();
}

#[tokio::test]
async fn journal_head_detects_late_events_and_excludes_inaccessible_reporters() {
    use crate::{auth, router, tests::fixture};
    use axum::{
        body::{Body, to_bytes},
        http::Request,
    };
    use futures_util::{SinkExt, StreamExt};
    use serde_json::Value;
    use std::time::Duration;
    use tokio::net::{TcpListener, TcpStream};
    use tokio_tungstenite::{
        MaybeTlsStream, WebSocketStream, connect_async,
        tungstenite::{Message, client::IntoClientRequest},
    };
    use tower::ServiceExt;
    use uuid::Uuid;

    type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
    async fn version(socket: &mut Socket, view: &Value) -> Option<i64> {
        tokio::time::timeout(Duration::from_secs(2), async {
            while let Some(Ok(message)) = socket.next().await {
                if let Message::Text(text) = message {
                    let frame: Value = serde_json::from_str(text.as_str()).unwrap();
                    if frame["type"] == "view" {
                        assert_eq!(&frame["view"], view);
                        return frame["data"]["latest_id"].as_i64();
                    }
                }
            }
            panic!("journal subscription closed");
        }).await.unwrap()
    }

    let (_tmp, app, viewer) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let at = chrono::Utc::now().timestamp() - 3;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at])?;
        db.execute("INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES(2,'Private','Legion',1,1,CURRENT_TIMESTAMP,?1,'{}','[]')", [at])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
    request.headers_mut().insert("origin", app.origin.parse().unwrap());
    request.headers_mut().insert("cookie", format!("sroster_session={viewer}").parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    let first = socket.next().await.unwrap().unwrap();
    let roster: Value = serde_json::from_str(first.to_text().unwrap()).unwrap();
    assert!(roster["view_topics"].as_array().unwrap().contains(&json!("history_head")));
    let all = json!({"topic":"history_head","character":null});
    let blade = json!({"topic":"history_head","character":1});
    socket.send(Message::Text(json!({"type":"subscribe","views":[all,blade]}).to_string().into())).await.unwrap();
    assert_eq!(version(&mut socket, &all).await, None);
    assert_eq!(version(&mut socket, &blade).await, None);

    let event = |character: &str, observed_at, label: &str| json!({"name":character,"server":"Legion","at":at,
        "events":[{"id":Uuid::new_v4(),"kind":"unique","at":observed_at,"label":label}]});
    let publish = async |body: Value| {
        let reply = api.clone().oneshot(Request::post("/v1/events")
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap();
        assert_eq!(reply.status(), 204);
    };
    publish(event("Blade", at, "First received")).await;
    let first_id = version(&mut socket, &all).await.unwrap();
    assert_eq!(version(&mut socket, &blade).await, Some(first_id));
    let late = event("Blade", at - 10, "Earlier sighting");
    publish(late.clone()).await;
    let late_id = version(&mut socket, &all).await.unwrap();
    assert!(late_id > first_id);
    assert_eq!(version(&mut socket, &blade).await, Some(late_id));
    publish(late).await;
    publish(event("Private", at, "Other reporter")).await;
    assert!(tokio::time::timeout(Duration::from_millis(150), socket.next()).await.is_err());

    let reply = api.clone().oneshot(Request::get("/api/history?range=all")
        .header("cookie", format!("sroster_session={viewer}"))
        .body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(reply.status(), 200);
    let journal: Value = serde_json::from_slice(&to_bytes(reply.into_body(), 8192).await.unwrap()).unwrap();
    assert_eq!(journal["events"].as_array().unwrap().len(), 2);
    assert_eq!(journal["events"][0]["id"], first_id);
    assert_eq!(journal["events"][1]["id"], late_id);
    assert!(journal["now"].as_i64().is_some_and(|now| now >= at));

    assert!(roster["view_topics"].as_array().unwrap().contains(&json!("death_history_head")));
    let all = json!({"topic":"death_history_head","character":null});
    let blade = json!({"topic":"death_history_head","character":1});
    socket.send(Message::Text(json!({"type":"subscribe","views":[all,blade]}).to_string().into())).await.unwrap();
    assert_eq!(version(&mut socket, &all).await, None);
    assert_eq!(version(&mut socket, &blade).await, None);
    let death = |name: &str, kind: &str| json!({"name":name,"server":"Legion","at":at,
        "events":[{"id":Uuid::new_v4(),"kind":kind,"at":at}]});
    let died = death("Blade", "death");
    publish(died.clone()).await;
    let death_id = version(&mut socket, &all).await.unwrap();
    assert!(death_id > late_id);
    assert_eq!(version(&mut socket, &blade).await, Some(death_id));
    publish(died).await;
    publish(death("Private", "death")).await;
    publish(death("Blade", "transport_death")).await;
    assert!(tokio::time::timeout(Duration::from_millis(150), socket.next()).await.is_err());

    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    assert_eq!(version(&mut socket, &all).await, None);
    assert_eq!(version(&mut socket, &blade).await, None);
    server.abort();
}

#[tokio::test]
async fn drop_rarity_agrees_across_the_journal_map_counters_and_alert_rules() {
    use crate::{auth, router, tests::fixture};
    use axum::{body::{Body, to_bytes}, http::{Request, StatusCode}};
    use serde_json::Value;
    use tower::ServiceExt;

    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let owner_digest = auth::digest(&owner);
    let token = format!("sroster_{}", auth::random());
    let digest = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 5;
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'csrf',unixepoch()+600)", [owner_digest])?;
        db.execute("INSERT INTO alert_preferences(player,revision,in_app,shared,kinds)
            VALUES(1,1,1,0,'[\"drop\",\"rare_drop\"]')", [])?;
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1,latest=json_object('region',12,'overview_since',?1-10) WHERE id=1", [at])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let read = async |path: &str, session: &str| {
        let reply = api.clone().oneshot(Request::get(path).header("cookie", format!("sroster_session={session}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(reply.status(), StatusCode::OK, "{path}");
        serde_json::from_slice::<Value>(&to_bytes(reply.into_body(), 65_536).await.unwrap()).unwrap()
    };
    let event = |kind: &str, name: &str, model: u32, rare: Option<bool>| {
        let mut row = json!({"id":uuid::Uuid::new_v4(),"kind":kind,"at":at,"label":name,"amount":model,
            "position":{"region":12,"x":25,"y":13}});
        if let Some(rare) = rare {
            row["drop_item"] = json!({"source":"equipment","tid1":1,"tid2":6,"facts":{"rare":rare}});
        }
        row
    };
    let rows = [
        event("drop", "Catalog rare", 41, Some(true)),
        event("rare_drop", "Rare callback", 42, Some(false)),
        event("drop", "Standard model", 43, Some(false)),
        event("drop", "Legacy observation", 44, None),
    ];
    let body = json!({"name":"Blade","server":"Legion","at":at,"events":rows}).to_string();
    for _ in 0..2 {
        let response = api.clone().oneshot(Request::post("/v1/events")
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json").body(Body::from(body.clone())).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
    }
    let rare = read("/api/history?kind=rare_drop&item_type=weapons", &friend).await;
    let rare = rare["events"].as_array().unwrap();
    assert_eq!(rare.len(), 2);
    assert!(rare.iter().all(|row| row["kind"] == "rare_drop"));
    assert_eq!(rare[0]["label"], "Rare callback");
    assert_eq!(rare[1]["label"], "Catalog rare");
    let event_id = rare[1]["id"].as_i64().unwrap();
    let standard = read("/api/history?kind=drop", &friend).await;
    assert_eq!(standard["events"].as_array().unwrap().iter().map(|row| row["label"].as_str().unwrap())
        .collect::<Vec<_>>(), ["Legacy observation", "Standard model"]);
    let map = read("/api/characters/1/map/events?deaths=false&rares=true&equipment=false", &friend).await;
    assert_eq!(map["markers"].as_array().unwrap().len(), 2);
    assert_eq!(map["markers"][1]["kind"], "rare_drop");
    let console = read("/api/console?source=events&character=1", &friend).await;
    let correction = console["events"].as_array().unwrap().iter().find(|row| row["label"] == "Catalog rare").unwrap();
    assert_eq!(correction["kind"], "rare_drop");
    let card = read(&format!("/api/characters/1/cards/drop/{event_id}"), &friend).await;
    assert_eq!(card["item"]["rare"], true);
    let overview = read("/api/characters/1/overview-metrics", &friend).await;
    assert_eq!(overview["values"]["loot_count"], 4);
    assert_eq!(overview["values"]["rare_drops"], 2);
    let date = chrono::DateTime::from_timestamp(at, 0).unwrap().date_naive();
    let today = read(&format!("/api/history/summary?date={date}&timezone=UTC"), &friend).await;
    assert_eq!(today["totals"]["rare_drops"], 2);
    let history = read("/api/characters/1/statistics?range=6h", &friend).await;
    let sum = |field: &str| history["buckets"].as_array().unwrap().iter()
        .filter_map(|bucket| bucket[field].as_i64()).sum::<i64>();
    assert_eq!((sum("drops"), sum("rare_drops")), (4, 2));
    let inbox = read("/api/alerts", &owner).await;
    assert_eq!(inbox["alerts"].as_array().unwrap().iter().map(|row| (row["kind"].as_str().unwrap(), row["label"].as_str().unwrap()))
        .collect::<Vec<_>>(), [("drop", "Legacy observation"), ("drop", "Standard model"),
            ("rare_drop", "Rare callback"), ("rare_drop", "Catalog rare")]);
    app.db(move |db| {
        let kind: String = db.query_row("SELECT kind FROM character_events WHERE id=?1", [event_id], |row| row.get(0))?;
        assert_eq!(kind, "drop");
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn party_loot_has_one_retry_safe_receipt_and_uses_the_witness_grant() {
    use crate::{auth, router, tests::fixture};
    use axum::{body::{Body, to_bytes}, http::Request};
    use serde_json::Value;
    use tower::ServiceExt;

    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let digest = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 10;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let post = async |path: &str, body: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(body.to_string())).unwrap()).await.unwrap().status();
    let read = async |filter: &str| {
        let response = api.clone().oneshot(Request::get(format!("/api/history?range=24h&{filter}"))
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 12000).await.unwrap()).unwrap()
    };
    let session = "a".repeat(32);
    let report = |time, enabled| json!({"version":1,"level":114,"server":"Legion","name":"Blade","at":time,
        "game_account_id":17,"game_session":session,"party_loot_observation":enabled});
    let receipt = |source: &str| json!({"id":uuid::Uuid::new_v4(),"at":at,"kind":"party_loot",
        "party_loot_session":source,"label":"Native sword","amount":731,
        "party_loot":{"recipient":"Bard","plus":5,"tid1":1,"tid2":6}});
    let batch = |time, events| json!({"server":"Legion","name":"Blade","at":time,"events":events});

    let sword = receipt(&session);
    assert_eq!(post("/v1/report", report(at, false)).await, 204);
    assert_eq!(post("/v1/events", batch(at, json!([sword.clone()]))).await, 204);
    assert_eq!(read("kind=party_loot").await["events"], json!([]));
    assert_eq!(post("/v1/report", report(at + 1, true)).await, 204);
    let mut invalid = receipt(&session);
    invalid["party_loot"]["quantity"] = json!(1);
    assert_eq!(post("/v1/events", batch(at + 1, json!([invalid]))).await, 400);
    let accepted = batch(at + 1, json!([sword, receipt(&session), receipt(&"b".repeat(32))]));
    assert_eq!(post("/v1/events", accepted.clone()).await, 204);
    assert_eq!(post("/v1/events", accepted).await, 204);

    let body = read("kind=drops&character=1&item_type=weapons&item=731&q=Bard").await;
    let rows = body["events"].as_array().unwrap();
    assert_eq!(rows.len(), 2); // Both identical native distributions remain.
    assert_eq!(rows[0]["character"], "Blade");
    assert_eq!(rows[0]["party_loot"], json!({"recipient":"Bard","quantity":null,"plus":5,"category":"weapons"}));
    assert!(rows[0].get("party_loot_session").is_none());
    assert_eq!(read("kind=party_loot&item_type=armor").await["events"], json!([]));
    assert_eq!(read("kind=equipment_drops").await["events"], json!([]));
    let anonymous = api.clone().oneshot(Request::get("/api/history?kind=party_loot")
        .body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(anonymous.status(), 401);
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read("kind=party_loot").await["events"], json!([]));
}

#[tokio::test]
async fn item_acquisitions_require_the_active_report_and_match_each_watch_list_once() {
    use crate::{auth, live::Change, router, tests::fixture};
    use axum::{body::{Body, to_bytes}, http::Request};
    use serde_json::Value;
    use tower::ServiceExt;

    let (_temp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let digest = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 10;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        db.execute_batch("INSERT INTO alert_preferences(player,revision,in_app,shared,kinds,watch_terms)
            VALUES(2,1,1,1,'[]','[\"native\",\"elixir\"]');
            INSERT INTO discord_alert_settings(player,revision,enabled,webhook) VALUES(2,1,1,X'00');
            INSERT INTO push_devices(id,player,endpoint_digest,browser_digest,session,subscription,vapid_public,name,created)
            VALUES('trade-phone',2,'trade-endpoint','trade-browser','session',X'01','vapid','Phone',unixepoch());")?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let post = async |path: &str, body: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(body.to_string())).unwrap()).await.unwrap().status();
    let read = async |path: &str| {
        let response = api.clone().oneshot(Request::get(path)
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 12000).await.unwrap()).unwrap()
    };
    let session = "a".repeat(32);
    let report = |time, account, enabled| json!({"version":1,"level":114,"server":"Legion","name":"Blade","at":time,
        "game_account_id":account,"game_session":session,"item_watch_observation":enabled});
    let receipt = |kind: &str, source: &str, name: &str, model| json!({"id":uuid::Uuid::new_v4(),"at":at,"kind":kind,
        "acquisition_session":source,"label":name,"amount":model});
    let batch = |time, events| json!({"server":"Legion","name":"Blade","at":time,"events":events});
    let item = receipt("item_trade", &session, "Native elixir", 731);
    let picked_up = receipt("item_pickup", &session, "Native material", 737);
    let purchased = receipt("item_purchase", &session, "Native scroll", 738);

    assert_eq!(post("/v1/report", report(at, 17, false)).await, 204);
    assert_eq!(post("/v1/events", batch(at, json!([item.clone(), picked_up.clone(), purchased.clone()]))).await, 204);
    assert_eq!(read("/api/history?kind=item_trade").await["events"], json!([]));
    assert_eq!(read("/api/history?kind=item_pickup").await["events"], json!([]));
    assert_eq!(read("/api/history?kind=item_purchase").await["events"], json!([]));
    assert_eq!(post("/v1/report", report(at + 1, 17, true)).await, 204);
    assert_eq!(post("/v1/events", batch(at + 1, json!([receipt("item_trade", &session, "Native elixir", 0)]))).await, 400);
    let mut invalid_pickup = picked_up.clone();
    invalid_pickup.as_object_mut().unwrap().remove("acquisition_session");
    assert_eq!(post("/v1/events", batch(at + 1, json!([invalid_pickup]))).await, 400);
    let accepted = batch(at + 1, json!([item, picked_up, purchased, receipt("item_trade", &session, "Potion", 739),
        receipt("item_pickup", &"b".repeat(32), "Native elixir", 731)]));
    let mut changes = app.view_changes.subscribe();
    assert_eq!(post("/v1/events", accepted.clone()).await, 204);
    assert!(matches!(changes.try_recv(), Ok(Change::HistoryEvents(1))));
    assert!(matches!(changes.try_recv(), Ok(Change::AlertInbox(None))));
    assert_eq!(post("/v1/events", accepted).await, 204);
    assert!(matches!(changes.try_recv(), Err(tokio::sync::broadcast::error::TryRecvError::Empty)));
    let history = read("/api/history?kind=item_trade").await;
    assert_eq!(history["events"].as_array().unwrap().len(), 2);
    let pickups = read("/api/history?kind=item_pickup").await;
    assert_eq!(pickups["events"].as_array().unwrap().len(), 1);
    assert_eq!(pickups["events"][0]["label"], "Native material");
    let purchases = read("/api/history?kind=item_purchase").await;
    assert_eq!(purchases["events"].as_array().unwrap().len(), 1);
    assert_eq!(purchases["events"][0]["label"], "Native scroll");
    assert_eq!(read("/api/history?kind=drops").await["events"], json!([]));
    let rows = read("/api/alerts").await;
    let alerts: Vec<_> = rows["alerts"].as_array().unwrap().iter().filter(|row| row["kind"] == "item_watch").collect();
    assert_eq!(alerts.len(), 3);
    assert!(alerts.iter().any(|row| row["label"] == "Native elixir"));
    assert!(alerts.iter().any(|row| row["label"] == "Native material"));
    assert!(alerts.iter().any(|row| row["label"] == "Native scroll"));
    app.db(move |db| {
        assert_eq!(db.query_row("SELECT reported_at FROM sroster_character WHERE id=1", [],
            |row| row.get::<_, i64>(0))?, at + 1);
        for table in ["discord_alert_deliveries", "push_alert_deliveries"] {
            let count: i64 = db.query_row(&format!("SELECT count(*) FROM {table} WHERE kind='item_watch'"), [], |r| r.get(0))?;
            assert_eq!(count, 3);
        }
        Ok(())
    }).await.unwrap();
    let anonymous = api.clone().oneshot(Request::get("/api/history?kind=item_trade").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(anonymous.status(), 401);
    assert_eq!(post("/v1/report", report(at + 2, 18, true)).await, 204);
    assert_eq!(read("/api/history?kind=item_trade").await["events"], json!([]));
    assert_eq!(read("/api/history?kind=item_pickup").await["events"], json!([]));
    assert_eq!(read("/api/history?kind=item_purchase").await["events"], json!([]));
    assert!(read("/api/alerts").await["alerts"].as_array().unwrap().iter().all(|r| r["kind"] != "item_watch"));
}

#[tokio::test]
async fn drop_pickup_options_follow_the_active_report_without_discarding_legacy_drops() {
    use crate::{auth, router, tests::fixture};
    use axum::{body::{Body, to_bytes}, http::Request};
    use serde_json::Value;
    use tower::ServiceExt;

    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let digest = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 10;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app);
    let post = async |path: &str, body: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(body.to_string())).unwrap()).await.unwrap().status();
    let session = "a".repeat(32);
    let report = |time, enabled| json!({"version":1,"level":114,"server":"Legion","name":"Blade","at":time,
        "game_account_id":17,"game_session":session,"item_watch_observation":enabled});
    let drop = |label: &str, source: &str, count: u16| json!({
        "id":uuid::Uuid::new_v4(),"at":at,"kind":"drop","label":label,"amount":731,
        "drop_item":{"source":"equipment","tid1":1,"tid2":6,"facts":{"level":52,"blue_options":99,"stat_rolls":{"critical":99}}},
        "drop_pickup":{"session":source,"blue_options":count},
        "drop_stat_values":{"physical_attack":[156,256],"block_rate":[18,18],"critical":[10,3]},
        "drop_variance":(31_u64<<30)|(15<<20)|6
    });
    let batch = |time, events| json!({"server":"Legion","name":"Blade","at":time,"events":events});

    let known_attributes = json!([{"id":11,"label":"Str 5 Increase"}]);
    let with_attributes = |mut drop: Value| {
        drop["drop_attributes"] = known_attributes.clone();
        drop
    };
    assert_eq!(post("/v1/report", report(at, false)).await, 204);
    assert_eq!(post("/v1/events", batch(at, json!([with_attributes(drop("Disabled", &session, 3))]))).await, 204);
    assert_eq!(post("/v1/report", report(at + 1, true)).await, 204);
    assert_eq!(post("/v1/events", batch(at + 1, json!([drop("Malformed", &session, 256)]))).await, 422);
    assert_eq!(post("/v1/events", batch(at + 1, json!([with_attributes(drop("No options", &session, 0))]))).await, 400);
    let mut ordinary = drop("Ordinary", &session, 0);
    ordinary.as_object_mut().unwrap().remove("drop_variance");
    let accepted = batch(at + 1, json!([
        with_attributes(drop("Stale session", &"b".repeat(32), 8)),
        ordinary,
        with_attributes(drop("Blue", &session, 3)),
    ]));
    assert_eq!(post("/v1/events", accepted.clone()).await, 204);
    assert_eq!(post("/v1/events", accepted).await, 204);

    let response = api.clone().oneshot(Request::get("/api/history?kind=equipment_drops")
        .header("cookie", format!("sroster_session={friend}"))
        .body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(response.status(), 200);
    let body: Value = serde_json::from_slice(&to_bytes(response.into_body(), 12000).await.unwrap()).unwrap();
    let rows = body["events"].as_array().unwrap();
    assert_eq!(rows.len(), 4);
    for (row, (label, blue)) in rows.iter().zip([
        ("Blue", Some(3)), ("Ordinary", Some(0)), ("Stale session", None), ("Disabled", None),
    ]) {
        assert_eq!(row["label"], label);
        assert_eq!(row["drop_item"]["facts"]["level"], 52);
        assert_eq!(row["drop_item"]["facts"]["blue_options"].as_u64(), blue);
        assert!(row.get("drop_pickup").is_none());
        assert!(row.get("drop_attributes").is_none());
        assert!(row.get("drop_variance").is_none());
        assert!(row.get("drop_stat_values").is_none());
    }
    assert_eq!(rows[0]["drop_item"]["facts"]["blue_attributes"], known_attributes);
    assert_eq!(rows[0]["drop_item"]["facts"]["stat_rolls"], json!({"durability_capacity":19,
        "physical_reinforcement":0,"magical_reinforcement":0,"attack_rate":0,"physical_attack":48,
        "magical_attack":0,"critical":100}));
    assert_eq!(rows[0]["drop_item"]["facts"]["stat_values"], json!({"physical_attack":[156.0,256.0]}));
    assert!(rows[1..].iter().all(|row| row["drop_item"]["facts"].get("blue_attributes").is_none()));
    assert!(rows[1..].iter().all(|row| row["drop_item"]["facts"].get("stat_rolls").is_none()));
    assert!(rows[1..].iter().all(|row| row["drop_item"]["facts"].get("stat_values").is_none()));
}

#[test]
fn equipment_variance_reads_family_specific_order_and_rejects_unknown_widths() {
    use crate::items::{EquipmentStat::*, equipment_rolls};

    let armor = equipment_rolls(Some(1), (31 << 25) | (24 << 15));
    assert_eq!(armor[&ParryRate], 100);
    assert_eq!(armor[&PhysicalDefense], 77);
    assert_eq!(armor[&DurabilityCapacity], 0);
    assert!(!armor.contains_key(&BlockRate));
    let shield = equipment_rolls(Some(4), (31 << 25) | (24 << 15));
    assert_eq!(shield[&MagicalDefense], 100);
    assert_eq!(shield[&BlockRate], 77);
    assert!(!shield.contains_key(&ParryRate));
    let accessory = equipment_rolls(Some(12), (1 << 5) | 31);
    assert_eq!(accessory[&PhysicalAbsorption], 100);
    assert_eq!(accessory[&MagicalAbsorption], 3);
    assert_eq!(accessory.len(), 2);
    assert!(equipment_rolls(Some(12), 1 << 10).is_empty());
    assert!(equipment_rolls(Some(6), 1 << 35).is_empty());
    assert!(equipment_rolls(Some(14), 0).is_empty());
}

#[tokio::test]
async fn native_stall_sales_follow_game_session_and_character_grants() {
    use crate::{auth, router, tests::fixture};
    use axum::{body::{Body, to_bytes}, http::Request};
    use futures_util::{SinkExt, StreamExt};
    use serde_json::Value;
    use std::time::Duration;
    use tokio::net::{TcpListener, TcpStream};
    use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async,
        tungstenite::{Message, client::IntoClientRequest}};
    use tower::ServiceExt;

    async fn sale_version(socket: &mut WebSocketStream<MaybeTlsStream<TcpStream>>) -> Value {
        tokio::time::timeout(Duration::from_secs(2), async {
            while let Some(message) = socket.next().await {
                if let Message::Text(text) = message.unwrap() {
                    let frame: Value = serde_json::from_str(text.as_str()).unwrap();
                    if frame["type"] == "view" {
                        assert_eq!(frame["view"], json!({"topic":"stall_sales","character":1}));
                        return frame["data"].clone();
                    }
                }
            }
            panic!("Sales subscription closed");
        }).await.unwrap()
    }

    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let owner = auth::random();
    let (installation, owner_session) = (auth::digest(&token), auth::digest(&owner));
    let at = chrono::Utc::now().timestamp() - 10;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [installation])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'csrf',unixepoch()+600)", [owner_session])?;
        db.execute_batch("INSERT INTO discord_alert_settings(player,revision,enabled,webhook) VALUES(2,1,1,X'01');
            INSERT INTO push_devices(id,player,endpoint_digest,browser_digest,session,subscription,vapid_public,name,created)
              VALUES('sale-device',2,'stall-endpoint','stall-browser','session',X'01','vapid','Fixture device',unixepoch());")?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let post = async |path: &str, body: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(body.to_string())).unwrap()).await.unwrap().status();
    let read = async |viewer: &str, query: &str| {
        let response = api.clone().oneshot(Request::get(format!("/api/history?kind=stall_sale&character=1&{query}"))
            .header("cookie", format!("sroster_session={viewer}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 12000).await.unwrap()).unwrap()
    };
    let inbox = async |viewer: &str| {
        let response = api.clone().oneshot(Request::get("/api/alerts")
            .header("cookie", format!("sroster_session={viewer}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 12000).await.unwrap()).unwrap()
    };
    let enable = api.clone().oneshot(Request::put("/api/alerts/settings")
        .header("cookie", format!("sroster_session={friend}"))
        .header("x-csrf-token", "fixture-csrf")
        .header("content-type", "application/json")
        .body(Body::from(json!({"revision":0,"in_app":true,"shared":true,"kinds":["stall_sale"]}).to_string()))
        .unwrap()).await.unwrap();
    assert_eq!(enable.status(), 200);
    let current = "a".repeat(32);
    let old = "b".repeat(32);
    let report = |time, enabled| json!({"version":1,"level":114,"server":"Legion","name":"Blade","at":time,
        "game_account_id":17,"game_session":current,"gold":1000,"stall_sale_observation":enabled});
    let sale = |session: &str, listing| json!({"id":uuid::Uuid::new_v4(),"at":at+2,"kind":"stall_sale","sale_session":session,
        "stall_sale":{"slot":2,"buyer":"Native buyer","listing":listing}});
    let batch = |time, events| json!({"server":"Legion","name":"Blade","at":time,"events":events});
    let listing = json!({"model":731,"name":"Native item","quantity":3,"total_gold":9007199254740993i64});
    let mut receipt = sale(&current, listing.clone());
    receipt["balance_from_at"] = json!(at+1);
    assert_eq!(post("/v1/report", report(at, false)).await, 204);
    assert_eq!(post("/v1/events", batch(at, json!([receipt.clone()]))).await, 204);
    assert_eq!(read(&owner, "range=24h").await["events"], json!([]));
    assert_eq!(post("/v1/report", report(at + 1, true)).await, 204);
    let mut invalid = sale(&current, listing);
    invalid["stall_sale"]["listing"]["quantity"] = json!(0);
    assert_eq!(post("/v1/events", batch(at + 1, json!([invalid]))).await, 400);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
    request.headers_mut().insert("origin", app.origin.parse().unwrap());
    request.headers_mut().insert("cookie", format!("sroster_session={friend}").parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    socket.send(Message::Text(json!({"type":"subscribe","views":[
        {"topic":"stall_sales","character":1}]}).to_string().into())).await.unwrap();
    assert_eq!(sale_version(&mut socket).await, json!({"latest_id":null}));

    let accepted = batch(at + 1, json!([receipt, sale(&old, Value::Null), sale(&current, Value::Null)]));
    assert_eq!(post("/v1/events", accepted.clone()).await, 204);
    let sale_head = sale_version(&mut socket).await;
    assert!(sale_head["latest_id"].as_i64().is_some());
    assert_eq!(post("/v1/events", accepted.clone()).await, 204);
    app.db(|db| {
        assert!(!db.prepare("SELECT 1 FROM gold_stall_credits")?.exists([])?);
        Ok(())
    }).await.unwrap();
    let sales = read(&friend, "range=7d").await;
    let rows = sales["events"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["stall_sale"]["listing"], Value::Null);
    assert_eq!(rows[1]["stall_sale"]["listing"]["total_gold"], "9007199254740993");
    assert!(rows.iter().all(|row| row.get("sale_session").is_none() && row.get("balance_from_at").is_none()));
    let alerts = inbox(&friend).await;
    assert_eq!(alerts["unread"], 2);
    assert_eq!(alerts["alerts"][0]["stall_sale"], rows[0]["stall_sale"]);
    assert_eq!(alerts["alerts"][1]["stall_sale"], rows[1]["stall_sale"]);
    assert_eq!(inbox(&owner).await["unread"], 0);
    assert_eq!(read(&owner, "range=30d&q=Native%20item").await["events"].as_array().unwrap().len(), 1);
    let anonymous = api.clone().oneshot(Request::get("/api/history?kind=stall_sale")
        .body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(anonymous.status(), 401);
    let mut closing = report(at + 2, true);
    closing["gold"] = json!(1100);
    assert_eq!(post("/v1/report", closing).await, 204);
    // This replay uses an altered price at the exact adjacent report boundary.
    let mut replay = accepted["events"][0].clone();
    replay.as_object_mut().unwrap().remove("kind");
    replay["stall_sale"]["listing"]["total_gold"] = json!(5);
    let mut next = report(at + 3, true);
    next["gold"] = json!(1200);
    next["stall_sale_events"] = json!([replay]);
    assert_eq!(post("/v1/report", next).await, 204);
    app.db(|db| {
        let credits = db.prepare("SELECT amount FROM gold_stall_credits ORDER BY at")?
            .query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
        assert_eq!(credits, ["9007199254740993"]);
        assert_eq!(db.query_row("SELECT count(*) FROM discord_alert_deliveries WHERE kind='stall_sale' AND state='queued'",
            [], |r| r.get::<_,i64>(0))?, 2);
        assert_eq!(db.query_row("SELECT count(*) FROM push_alert_deliveries WHERE kind='stall_sale' AND state='queued'",
            [], |r| r.get::<_,i64>(0))?, 2);
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    assert!(sale_version(&mut socket).await.is_null());
    assert_eq!(read(&friend, "range=7d").await["events"], json!([]));
    assert_eq!(inbox(&friend).await["unread"], 0);
    app.db(|db| {
        db.execute_batch("INSERT INTO sroster_gameaccount(server,number,owner_id) VALUES('Legion',18,1);
            UPDATE sroster_character SET account_id=(SELECT id FROM sroster_gameaccount WHERE number=18) WHERE id=1;")?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read(&owner, "range=7d").await["events"], json!([]));
    server.abort();
}

#[tokio::test]
async fn journal_categories_select_their_native_events_under_the_current_grant() {
    use crate::{router, tests::fixture};
    use axum::{body::{Body, to_bytes}, http::Request};
    use serde_json::Value;
    use tower::ServiceExt;

    let (_tmp, app, friend) = fixture().await;
    app.db(|db| {
        for (offset, kind) in ["death", "transport_death", "drop", "rare_drop", "level_up", "job_level_up",
            "level_down", "alchemy", "alchemy_attempt", "back_in_game", "bot_stop", "attack", "gm", "unique"]
            .into_iter().enumerate()
        {
            db.execute("INSERT INTO character_events(character,event_key,at,kind) VALUES(1,?1,unixepoch()-100+?2,?1)",
                rusqlite::params![kind, offset as i64])?;
        }
        db.execute("INSERT INTO character_events(character,event_key,at,kind) VALUES(1,'older',unixepoch()-90000,'death')", [])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let read = async |filter: &str| {
        let response = api.clone().oneshot(Request::get(format!("/api/history?{filter}"))
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        let body: Value = serde_json::from_slice(&to_bytes(response.into_body(), 12000).await.unwrap()).unwrap();
        body["events"].as_array().unwrap().iter()
            .map(|event| event["kind"].as_str().unwrap().to_owned()).collect::<Vec<_>>()
    };
    for (kind, expected) in [
        ("deaths", &["transport_death", "death"][..]),
        ("death", &["death"]),
        ("drops", &["rare_drop", "drop"]),
        ("levels", &["job_level_up", "level_up"]),
        ("alchemy", &["alchemy_attempt", "alchemy"]),
        ("connection", &["bot_stop", "back_in_game"]),
        ("attack", &["attack"]), ("gm", &["gm"]), ("unique", &["unique"]),
    ] {
        let actual = read(&format!("range=24h&character=1&kind={kind}")).await;
        assert_eq!(actual.iter().map(String::as_str).collect::<Vec<_>>().as_slice(), expected, "{kind}");
    }
    assert_eq!(read("kind=deaths&range=all&q=Blade").await,
        vec![String::from("transport_death"), String::from("death"), String::from("death")]);
    assert!(read("kind=deaths&character=2").await.is_empty());
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    assert!(read("kind=deaths").await.is_empty());
}

#[tokio::test]
async fn death_journal_counts_only_visible_matches_across_cursor_pages() {
    use crate::{router, tests::fixture};
    use axum::{body::{Body, to_bytes}, http::Request};
    use serde_json::Value;
    use tower::ServiceExt;

    let (_tmp, app, friend) = fixture().await;
    let now = chrono::Utc::now().timestamp();
    let oldest = now - 30 * 86_400 + 120;
    app.db(move |db| {
        db.execute("INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES(2,'Private','Legion',1,1,CURRENT_TIMESTAMP,?1,'{}','[]')", [now])?;
        db.execute("INSERT INTO character_events(character,event_key,at,kind,label) VALUES
            (1,'pet',?1,'transport_death','Native frost'),
            (2,'private',?1,'death','Native frost'),
            (1,'outside',?2,'death','Native frost'),
            (1,'oldest',?3,'death','Native frost'),
            (1,'unmatched',?1,'death','Native flame')", rusqlite::params![now, oldest-121, oldest])?;
        for index in 0..51 {
            db.execute("INSERT INTO character_events(character,event_key,at,kind,label)
                VALUES(1,?1,?2,'death','Native frost')", rusqlite::params![format!("death-{index}"),now-10])?;
        }
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let read = async |filter: &str| {
        let response = api.clone().oneshot(Request::get(format!("/api/history?kind=death&{filter}"))
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 65536).await.unwrap()).unwrap()
    };
    let filter = "range=30d&q=frost";
    let first = read(filter).await;
    assert_eq!(first["events"].as_array().unwrap().len(), 50);
    assert_eq!(first["total"], 52);
    assert_eq!(first["expires_at"], oldest + 30 * 86_400 + 1);
    let next = first["next"].as_str().unwrap();
    let second = read(&format!("{filter}&before={next}")).await;
    assert_eq!(second["events"].as_array().unwrap().len(), 2);
    assert_eq!(second["total"], first["total"]);
    assert_eq!(second["events"][1]["at"], oldest);
    assert!(second["next"].is_null());
    assert_ne!(first["events"][49]["id"], second["events"][0]["id"]);
    assert_eq!(read("range=all&q=frost").await["total"], 53);
    assert_eq!(read("range=30d&character=2").await["total"], 0);
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    let revoked = read(filter).await;
    assert_eq!(revoked["total"], 0);
    assert_eq!(revoked["events"], json!([]));
}

#[tokio::test]
async fn message_arrivals_require_the_current_publisher_session_and_stay_owner_only() {
    use crate::{auth, router, tests::fixture};
    use axum::{body::{Body, to_bytes}, http::Request};
    use serde_json::Value;
    use tower::ServiceExt;

    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let token = format!("sroster_{}", auth::random());
    let (owner_hash, credential) = (auth::digest(&owner), auth::digest(&token));
    let at = chrono::Utc::now().timestamp() - 10;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [credential])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [owner_hash])?;
        db.execute_batch("INSERT INTO alert_preferences(player,revision,in_app,shared,kinds) VALUES
            (1,1,1,1,'[\"gm_message\",\"private_message\"]'),(2,1,1,1,'[\"gm_message\",\"private_message\"]');
            INSERT INTO discord_alert_settings(player,revision,enabled,webhook) VALUES(1,1,1,X'00'),(2,1,1,X'00');
            INSERT INTO push_devices(id,player,endpoint_digest,browser_digest,session,subscription,vapid_public,name,created)
            VALUES('one',1,'e1','b1','s1',X'01','vapid','Owner',unixepoch()),
                  ('two',2,'e2','b2','s2',X'01','vapid','Friend',unixepoch());")?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let post = async |path: &str, body: Value| {
        api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json").body(Body::from(body.to_string())).unwrap())
            .await.unwrap().status()
    };
    let read = async |path: &str, viewer: &str| {
        let response = api.clone().oneshot(Request::get(path)
            .header("cookie", format!("sroster_session={viewer}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 20000).await.unwrap()).unwrap()
    };
    let session = "a".repeat(32);
    let changed = "b".repeat(32);
    let report = |time, enabled, game: &str| json!({"server":"Legion","name":"Blade","at":time,
        "version":1,"level":114,"game_session":game,"message_alerts":enabled});
    let envelope = |time, events| json!({"server":"Legion","name":"Blade","at":time,"events":events});
    let arrival = |kind: &str, game: &str| json!({"id":uuid::Uuid::new_v4(),"at":at,"kind":kind,"message_session":game});

    assert_eq!(post("/v1/report", report(at, false, &session)).await, 204);
    assert_eq!(post("/v1/events", envelope(at, json!([arrival("private_message", &session)]))).await, 204);
    assert_eq!(read("/api/history?kind=messages", &owner).await["events"], json!([]));
    assert_eq!(post("/v1/report", report(at + 1, true, &session)).await, 204);
    let mut invalid = arrival("private_message", &session);
    invalid["label"] = json!("must never become a stored message");
    assert_eq!(post("/v1/events", envelope(at + 1, json!([invalid]))).await, 400);
    let accepted = envelope(at + 1, json!([arrival("private_message", &session), arrival("gm_message", &session)]));
    assert_eq!(post("/v1/events", accepted.clone()).await, 204);
    assert_eq!(post("/v1/events", accepted).await, 204);
    assert_eq!(post("/v1/report", report(at + 2, true, &changed)).await, 204);
    assert_eq!(post("/v1/events", envelope(at + 2, json!([arrival("gm_message", &session)]))).await, 204);

    let history = read("/api/history?kind=messages", &owner).await;
    let messages = history["events"].as_array().unwrap();
    assert_eq!(messages.len(), 2);
    assert!(messages.iter().all(|e| e["label"].is_null() && e["amount"].is_null() && e.get("message_session").is_none()));
    assert_eq!(read("/api/history?kind=messages", &friend).await["events"], json!([]));
    let console = read("/api/console?source=events&character=1", &owner).await;
    assert!(console["events"].as_array().unwrap().iter().all(|e|
        e["kind"] != "private_message" && e["kind"] != "gm_message"));
    assert_eq!(read("/api/alerts", &owner).await["unread"], 2);
    assert_eq!(read("/api/alerts", &friend).await["unread"], 0);
    app.db(|db| {
        assert_eq!(db.query_row("SELECT count(*) FROM discord_alert_deliveries WHERE recipient=1", [], |r| r.get::<_,i64>(0))?, 2);
        assert_eq!(db.query_row("SELECT count(*) FROM discord_alert_deliveries WHERE recipient=2", [], |r| r.get::<_,i64>(0))?, 0);
        assert_eq!(db.query_row("SELECT count(*) FROM push_alert_deliveries WHERE device='one'", [], |r| r.get::<_,i64>(0))?, 2);
        assert_eq!(db.query_row("SELECT count(*) FROM push_alert_deliveries WHERE device='two'", [], |r| r.get::<_,i64>(0))?, 0);
        db.execute_batch("INSERT INTO sroster_gameaccount(id,server,number,owner_id) VALUES(15,'Legion',15,1);
            UPDATE sroster_character SET account_id=15 WHERE id=1;")?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read("/api/history?kind=messages", &owner).await["events"], json!([]));
    assert_eq!(read("/api/alerts", &owner).await["unread"], 0);
}

#[tokio::test]
async fn a_native_disconnect_updates_presence_and_controls_for_only_the_matching_login() {
    use crate::{auth, router, tests::fixture};
    use axum::{body::{Body, to_bytes}, http::{Request, StatusCode}};
    use serde_json::Value;
    use tower::ServiceExt;
    use uuid::Uuid;

    let (_tmp, app, _) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let installation_digest = auth::digest(&credential);
    let owner = auth::random();
    let owner_digest = auth::digest(&owner);
    let at = chrono::Utc::now().timestamp() - 12;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [installation_digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'csrf',unixepoch()+600)", [owner_digest])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let publish = async |path: &str, body: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {credential}")).header("content-type", "application/json")
        .body(Body::from(body.to_string())).unwrap()).await.unwrap();
    let read = async |path: &str| {
        let reply = api.clone().oneshot(Request::get(path).header("cookie", format!("sroster_session={owner}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(reply.status(), StatusCode::OK);
        serde_json::from_slice::<Value>(&to_bytes(reply.into_body(), 16000).await.unwrap()).unwrap()
    };
    let queue = async |action: &str| api.clone().oneshot(Request::post("/api/characters/1/commands")
        .header("cookie", format!("sroster_session={owner}")).header("x-csrf-token", "csrf")
        .header("content-type", "application/json").body(Body::from(json!({"request_id":Uuid::new_v4(),"action":action})
            .to_string())).unwrap()).await.unwrap();
    let arm_offline = async || {
        let note = Uuid::new_v4();
        let reply = api.clone().oneshot(Request::put(format!("/api/notes/{note}"))
            .header("cookie", format!("sroster_session={owner}")).header("x-csrf-token", "csrf")
            .header("content-type", "application/json").body(Body::from(json!({
                "revision":0,"title":"Watch game connection","characters":[1],"reminders":[
                    {"id":Uuid::new_v4(),"kind":"offline","character":1,"threshold":null}
                ]
            }).to_string())).unwrap()).await.unwrap();
        assert_eq!(reply.status(), StatusCode::CREATED);
        note.to_string()
    };
    let disconnect_count = |rows: &Value| rows.as_array().unwrap().iter()
        .filter(|row| row["kind"] == "game_disconnect").count();
    let stop_count = |rows: &Value| rows.as_array().unwrap().iter()
        .filter(|row| row["kind"] == "observed_bot_stop").count();
    let first = "a".repeat(32);
    let second = "b".repeat(32);
    let report = |offset, session: &str, guild: &str, botting| json!({"version":1,"server":"Legion","name":"Blade","level":114,
        "at":at+offset,"game_account_id":17,"game_session":session,"guild":guild,"botting":botting,
        "bot_controls":true,"disconnect_controls":true});
    let lost = |offset, session: &str| json!({"id":Uuid::new_v4(),"at":at+offset,"kind":"game_disconnect","disconnect_session":session});
    let batch = |offset, event: Value| json!({"server":"Legion","name":"Blade","at":at+offset,"events":[event]});
    let claim = json!({"server":"Legion","name":"Blade","game_session":first,"authorize_dispatch":true});

    assert_eq!(publish("/v1/report", report(0, &first, "Original guild", true)).await.status(), 204);
    let before = read("/api/party").await;
    assert_eq!(before["online"], 1);
    assert_eq!(before["members"][0]["publisher_fresh"], true);
    let first_note = arm_offline().await;
    assert_eq!(queue("disconnect").await.status(), 202);
    let claimed = publish("/v1/commands/next", claim.clone()).await;
    let receipt: Value = serde_json::from_slice(&to_bytes(claimed.into_body(), 8192).await.unwrap()).unwrap();
    let id = receipt["command"]["id"].as_str().unwrap();
    assert_eq!(publish(&format!("/v1/commands/{id}/authorize"), claim.clone()).await.status(), 204);

    let disconnect = lost(3, &first);
    let mut presence = app.changes.subscribe();
    assert_eq!(publish("/v1/events", batch(0, disconnect.clone())).await.status(), 204);
    assert!(presence.has_changed().unwrap());
    let _ = *presence.borrow_and_update();
    let offline = read("/api/party").await;
    let member = &offline["members"][0];
    assert_eq!(offline["online"], 0);
    assert_eq!(member["game_disconnected_at"], at + 3);
    assert_eq!(member["publisher_fresh"], true);
    assert_eq!(member["received_at"], before["members"][0]["received_at"]);
    assert_eq!(read("/api/characters/1").await["character"]["online"], false);
    assert_eq!(disconnect_count(&read("/api/history").await["events"]), 1);
    assert_eq!(disconnect_count(&read("/api/alerts").await["alerts"]), 1);
    let notifications = read("/api/notifications").await;
    assert_eq!(notifications["notifications"][0]["note"], first_note);
    assert_eq!(notifications["notifications"][0]["cause"], "game_disconnect");
    assert_eq!(queue("start_bot").await.status(), 409);
    assert_eq!(publish("/v1/commands/next", claim.clone()).await.status(), 409);
    assert_eq!(publish(&format!("/v1/commands/{id}/ack"), json!({
        "server":"Legion","name":"Blade","success":true})).await.status(), 204);
    assert_eq!(publish("/v1/telemetry/live", json!({"server":"Legion","name":"Blade","at":at,
        "game_session":first,"sequence":1,"teleport":0,"values":{"hp":15}})).await.status(), 409);
    assert_eq!(publish("/v1/events", batch(0, disconnect.clone())).await.status(), 204);
    assert_eq!(publish("/v1/events", batch(0, lost(3, &first))).await.status(), 204);
    assert!(!presence.has_changed().unwrap());
    assert_eq!(disconnect_count(&read("/api/history").await["events"]), 1);
    assert_eq!(disconnect_count(&read("/api/alerts").await["alerts"]), 1);

    assert_eq!(publish("/v1/report", report(2, &first, "New guild", false)).await.status(), 204);
    assert_eq!(read("/api/party").await["online"], 0);
    assert_eq!(stop_count(&read("/api/history").await["events"]), 0);
    assert_eq!(stop_count(&read("/api/alerts").await["alerts"]), 0);
    assert_eq!(publish("/v1/report", report(4, &second, "New guild", false)).await.status(), 204);
    assert_eq!(publish("/v1/events", batch(4, json!({"id":Uuid::new_v4(),"at":at+4,"kind":"game_disconnect"}))).await.status(), 204);
    let next_note = arm_offline().await;
    let mut replay = lost(15, &second);
    replay["id"] = disconnect["id"].clone();
    assert_eq!(publish("/v1/events", batch(4, replay)).await.status(), 204);
    assert_eq!(publish("/v1/events", batch(4, lost(15, &first))).await.status(), 204);
    let recovered = read("/api/party").await;
    assert_eq!(recovered["online"], 1);
    assert!(recovered["members"][0]["game_disconnected_at"].is_null());
    assert_eq!(disconnect_count(&read("/api/history").await["events"]), 2);
    assert_eq!(disconnect_count(&read("/api/alerts").await["alerts"]), 2);
    assert_eq!(read("/api/notifications").await["unread"], 1);
    assert_eq!(queue("start_bot").await.status(), 202);

    assert_eq!(publish("/v1/report", report(5, &second, "New guild", false)).await.status(), 204);
    assert_eq!(stop_count(&read("/api/alerts").await["alerts"]), 0);
    assert_eq!(publish("/v1/report", report(6, &second, "New guild", true)).await.status(), 204);
    assert_eq!(publish("/v1/report", report(7, &second, "New guild", false)).await.status(), 204);
    assert_eq!(stop_count(&read("/api/history").await["events"]), 1);
    assert_eq!(stop_count(&read("/api/alerts").await["alerts"]), 1);

    assert_eq!(publish("/v1/events", batch(7, lost(15, &second))).await.status(), 204);
    assert_eq!(disconnect_count(&read("/api/alerts").await["alerts"]), 3);
    let notifications = read("/api/notifications").await;
    assert_eq!(notifications["unread"], 2);
    assert!(notifications["notifications"].as_array().unwrap().iter()
        .any(|entry| entry["note"] == next_note && entry["cause"] == "game_disconnect"));

    app.db(|db| {
        db.execute("UPDATE sroster_character SET received_at=datetime('now','-91 seconds') WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    let stale = read("/api/party").await;
    assert_eq!(stale["online"], 0);
    assert_eq!(stale["members"][0]["publisher_fresh"], false);
}

#[tokio::test]
async fn game_recovery_receipts_follow_the_login_that_produced_them() {
    use crate::{auth, router, tests::fixture};
    use axum::{body::{Body, to_bytes}, http::Request};
    use serde_json::Value;
    use tower::ServiceExt;
    use uuid::Uuid;

    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let base = chrono::Utc::now().timestamp() - 20;
    app.db(move |db| {
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [base - 1])?;
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [hash])?;
        db.execute_batch(r#"INSERT INTO alert_preferences(player,revision,in_app,shared,kinds)
            VALUES(2,1,1,1,'["back_in_game"]');"#)?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let publish = async |path: &str, body: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(body.to_string())).unwrap()).await.unwrap().status();
    let read = async |path: &str| {
        let response = api.clone().oneshot(Request::get(path)
            .header("cookie", format!("sroster_session={friend}")).body(Body::empty()).unwrap())
            .await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 16000).await.unwrap()).unwrap()
    };
    let report = |offset, login: &str| json!({"version":1,"server":"Legion","name":"Blade","level":114,
        "at":base+offset,"game_account_id":17,"game_session":login});
    let recovered = |offset, login: &str| json!({"id":Uuid::new_v4(),"at":base+offset,
        "kind":"back_in_game","reconnect_session":login});
    let batch = |offset, events| json!({"server":"Legion","name":"Blade","at":base+offset,"events":events});
    let first = "a".repeat(32);
    let second = "b".repeat(32);
    let third = "c".repeat(32);
    let journal = "/api/history?kind=back_in_game";

    assert_eq!(publish("/v1/report", report(0, &first)).await, 204);
    let second_receipt = recovered(4, &second);
    assert_eq!(publish("/v1/events", batch(0, vec![second_receipt.clone()])).await, 204);
    assert_eq!(read(journal).await["events"], json!([]));
    assert_eq!(publish("/v1/events", batch(0, vec![recovered(4, "missing login")])).await, 400);
    let mut wrong_kind = recovered(4, &first);
    wrong_kind["kind"] = json!("game_disconnect");
    assert_eq!(publish("/v1/events", batch(0, vec![wrong_kind])).await, 400);
    let disconnected = json!({"id":Uuid::new_v4(),"at":base+2,"kind":"game_disconnect",
        "disconnect_session":first});
    assert_eq!(publish("/v1/events", batch(0, vec![disconnected])).await, 204);
    assert_eq!(publish("/v1/events", batch(0, vec![recovered(1, &first)])).await, 204);
    assert_eq!(read(journal).await["events"], json!([]));

    assert_eq!(publish("/v1/report", report(3, &second)).await, 204);
    assert_eq!(publish("/v1/events", batch(3, vec![recovered(4, &first), second_receipt.clone(),
        second_receipt, recovered(4, &second)])).await, 204);
    assert_eq!(read(journal).await["events"].as_array().unwrap().len(), 1);
    assert_eq!(read("/api/alerts").await["alerts"][0]["kind"], "back_in_game");
    assert_eq!(publish("/v1/report", report(7, &third)).await, 204);
    assert_eq!(publish("/v1/events", batch(7, vec![recovered(8, &second), recovered(8, &third)])).await, 204);
    let history = read(journal).await;
    let rows = history["events"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["at"], base + 8);
    assert_eq!(rows[1]["at"], base + 4);
    assert!(!history.to_string().contains(third.as_str()));
    assert_eq!(read("/api/alerts").await["alerts"].as_array().unwrap().len(), 2);

    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read(journal).await["events"], json!([]));
    assert_eq!(read("/api/alerts").await["alerts"], json!([]));
}

#[tokio::test]
async fn login_queue_receipts_require_a_current_login_and_an_observed_minute() {
    use crate::{auth, router, tests::fixture};
    use axum::{body::{Body, to_bytes}, http::Request};
    use serde_json::Value;
    use tower::ServiceExt;
    use uuid::Uuid;

    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let base = chrono::Utc::now().timestamp() - 30;
    app.db(move |db| {
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [base - 1])?;
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [hash])?;
        db.execute_batch(r#"INSERT INTO alert_preferences(player,revision,in_app,shared,kinds)
            VALUES(2,1,1,1,'["login_queue"]');"#)?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let publish = async |path: &str, body: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(body.to_string())).unwrap()).await.unwrap().status();
    let read = async |path: &str| {
        let response = api.clone().oneshot(Request::get(path)
            .header("cookie", format!("sroster_session={friend}")).body(Body::empty()).unwrap())
            .await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 16_000).await.unwrap()).unwrap()
    };
    let report = |offset: i64, session: &str| json!({"version":1,"server":"Legion","name":"Blade",
        "level":114,"at":base+offset,"game_account_id":17,"game_session":session});
    let completed = |offset: i64, session: &str, seconds: i64| json!({
        "id":Uuid::new_v4(),"at":base+offset,"kind":"login_queue","reconnect_session":session,"amount":seconds});
    let batch = |offset: i64, events: Vec<Value>| json!({
        "server":"Legion","name":"Blade","at":base+offset,"events":events});
    let first = "a".repeat(32);
    let second = "b".repeat(32);
    let third = "c".repeat(32);
    let journal = "/api/history?kind=login_queue";

    assert_eq!(publish("/v1/report", report(0, &first)).await, 204);
    let mut unbound = completed(1, &first, 60);
    unbound.as_object_mut().unwrap().remove("reconnect_session");
    let mut missing_duration = completed(1, &first, 60);
    missing_duration.as_object_mut().unwrap().remove("amount");
    for invalid in [unbound, missing_duration, completed(1, &first, -1)] {
        assert_eq!(publish("/v1/events", batch(0, vec![invalid])).await, 400);
    }
    assert_eq!(publish("/v1/events", batch(0, vec![
        completed(1, &first, 59), completed(1, &second, 60),
    ])).await, 204);
    let disconnected = json!({"id":Uuid::new_v4(),"at":base+2,"kind":"game_disconnect",
        "disconnect_session":first});
    assert_eq!(publish("/v1/events", batch(0, vec![disconnected])).await, 204);
    assert_eq!(publish("/v1/events", batch(0, vec![completed(1, &first, 60)])).await, 204);
    assert_eq!(read(journal).await["events"], json!([]));
    assert_eq!(read("/api/alerts").await["alerts"], json!([]));

    assert_eq!(publish("/v1/report", report(3, &second)).await, 204);
    let completion = completed(4, &second, 60);
    assert_eq!(publish("/v1/events", batch(3, vec![
        completion.clone(), completion, completed(5, &second, 180),
    ])).await, 204);
    assert_eq!(publish("/v1/report", report(6, &third)).await, 204);
    assert_eq!(publish("/v1/events", batch(6, vec![
        completed(7, &third, 85), completed(7, &first, 250),
    ])).await, 204);

    let history = read(journal).await;
    let rows = history["events"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["amount"], 85);
    assert_eq!(rows[1]["amount"], 60);
    assert!(!history.to_string().contains(third.as_str()));
    let connection = read("/api/history?kind=connection").await;
    assert_eq!(connection["events"].as_array().unwrap().iter()
        .filter(|event| event["kind"] == "login_queue").count(), 2);
    let inbox = read("/api/alerts").await;
    let alerts = inbox["alerts"].as_array().unwrap();
    assert_eq!(alerts.len(), 2);
    assert_eq!(alerts[0]["kind"], "login_queue");
    assert_eq!(alerts[0]["amount"], 85);
    assert_eq!(alerts[1]["amount"], 60);

    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read(journal).await["events"], json!([]));
    assert_eq!(read("/api/alerts").await["alerts"], json!([]));
}

#[tokio::test]
async fn disconnect_retries_use_the_exact_last_report_without_refreshing_presence() {
    use crate::{auth, live::Change, router, tests::fixture};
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
    let mut changes = app.view_changes.subscribe();
    assert_eq!(send(last, "game_disconnect", None).await, 204);
    assert!(matches!(changes.try_recv(), Ok(Change::HistoryEvents(1))));
    assert!(matches!(changes.try_recv(), Ok(Change::AlertInbox(None))));
    assert_eq!(send(last, "game_disconnect", None).await, 204);
    assert!(matches!(changes.try_recv(), Err(tokio::sync::broadcast::error::TryRecvError::Empty)));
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

#[tokio::test]
async fn native_drop_categories_preserve_models_unknowns_and_grant_boundaries() {
    use crate::{auth, router};
    use axum::{body::Body, http::Request};
    use serde_json::Value;
    use tower::ServiceExt;
    let (_temp, app, friend) = crate::tests::fixture().await;
    let api = router(app.clone());
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let now = chrono::Utc::now().timestamp();
    app.db(move |db| {
        db.execute(
            "UPDATE sroster_installation SET credential_digest=?1 WHERE id=1",
            [hash],
        )?;
        db.execute("UPDATE sroster_character SET reported_at=?1", [now])?;
        Ok(())
    })
    .await
    .unwrap();
    let send = async |events: Value| {
        let frame = json!({"server":"Legion","name":"Blade","at":now,"events":events});
        api.clone()
            .oneshot(
                Request::post("/v1/events")
                    .header("authorization", format!("Bearer {token}"))
                    .header("content-type", "application/json")
                    .body(Body::from(frame.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap()
            .status()
    };
    let get = async |query: &str| {
        let response = api
            .clone()
            .oneshot(
                Request::get(format!("/api/history?{query}"))
                    .header("cookie", format!("sroster_session={friend}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        let data: Value = serde_json::from_slice(
            &axum::body::to_bytes(response.into_body(), 65_536)
                .await
                .unwrap(),
        )
        .unwrap();
        (status, data)
    };
    let item = |name: &str, model: i64, tid2: u8| {
        json!({"id":uuid::Uuid::new_v4(),"at":now,"kind":"drop",
        "label":name,"amount":model,"drop_item":{"source":"equipment","tid1":1,"tid2":tid2}})
    };
    let mut bow = item("Ébène bow", 1234, 6);
    bow["kind"] = json!("rare_drop");
    bow["drop_item"]["facts"] = json!({"level":72,"max_stack":0,"cash_item":false,"rare":false,"ignored":"private",
        "base_stats":{"physical_attack":[15,18],"attack_distance":[-1,0.6]}});
    let mut legacy = item("Legacy", 24, 6);
    legacy.as_object_mut().unwrap().remove("drop_item");
    let events = json!([
        bow,
        item("Shield", 20, 4),
        item("Vest", 21, 3),
        item("Ring", 22, 5),
        item("Avatar", 23, 13),
        item("Unknown", 25, 200),
        legacy
    ]);
    assert_eq!(send(events.clone()).await, 204);
    assert_eq!(send(events.clone()).await, 204);
    assert_eq!(
        get("kind=drops").await.1["events"]
            .as_array()
            .unwrap()
            .len(),
        7
    );
    assert_eq!(
        get("kind=equipment_drops").await.1["events"]
            .as_array()
            .unwrap()
            .len(),
        6
    );
    for (category, expected) in [
        ("weapons", "Ébène bow"),
        ("shields", "Shield"),
        ("armor", "Vest"),
        ("accessories", "Ring"),
        ("other", "Avatar"),
    ] {
        let response = get(&format!("kind=drops&item_type={category}")).await.1;
        let matches = response["events"].as_array().unwrap();
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0]["label"], expected);
        assert_eq!(matches[0]["drop_item"]["category"], category);
    }
    assert_eq!(
        get("kind=rare_drop&item=%C3%89B").await.1["events"][0]["amount"],
        1234
    );
    let bow = get("kind=rare_drop&item=%C3%89B").await.1;
    assert_eq!(bow["events"][0]["drop_item"]["facts"], json!({"level":72,"cash_item":false,"rare":false,
        "base_stats":{"physical_attack":[15.0,18.0]}}));
    assert!(get("kind=drops&item=Shield").await.1["events"][0]["drop_item"].get("facts").is_none());
    assert_eq!(
        get("kind=drops&item=1234").await.1["events"][0]["label"],
        "Ébène bow"
    );
    assert_eq!(get("kind=drops&item=Blade").await.1["events"], json!([]));
    assert!(get("kind=drops&item=Unknown").await.1["events"][0]["drop_item"]["category"].is_null());
    assert!(get("kind=drops&item=Legacy").await.1["events"][0]["drop_item"].is_null());
    assert_eq!(get("kind=levels&item=bow").await.0, 400);
    assert_eq!(get("kind=drops&item_type=invalid").await.0, 400);
    let mut bad = events[0].clone();
    bad["kind"] = json!("death");
    assert_eq!(send(json!([bad])).await, 400);

    let name = "𐐀".repeat(120);
    let many = (0..128).map(|_| {
        let mut event = item(&name, 1234, 6);
        event["drop_item"]["facts"] = json!({"level":255,"max_stack":u32::MAX,"cash_item":false});
        event
    }).collect::<Vec<_>>();
    let batch = json!(many);
    assert!(batch.to_string().len() > 65_536);
    assert_eq!(send(batch).await, 204);
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(get("kind=drops&item=1234").await.1["events"], json!([]));
}
