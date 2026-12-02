use super::super::delivery::{self, Content, Source};
use crate::{
    auth,
    db::Result,
    router,
    telemetry::{self, Report},
    tests::fixture,
};
use axum::{body::{Body, to_bytes}, http::Request};
use chrono::Utc;
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use tower::ServiceExt;

fn measurements() -> Value {
    json!({
        "botting":true, "dead":false, "tracing":false,
        "xp":50, "sp":300, "gold":50000, "kill_count":100,
        "game_session":"b6f0e79a3c2f48d781491be2032ddb5d",
    })
}

fn sample(db: &mut Connection, at: i64, received: i64, values: &Value) -> Result<bool> {
    telemetry::save(
        db,
        "test".to_string(),
        Report {
            version: 1, at, server: "Legion".into(), name: "Blade".into(), level: 114,
            game_account_id: None, measurements: values.as_object().unwrap().clone(),
        },
        received,
    )
}

fn start_fixture(db: &Connection, at: i64) -> Result<()> {
    db.execute(
        "UPDATE sroster_character SET reported_at=?1,received_at=datetime(?1,'unixepoch') WHERE id=1",
        [at - 20],
    )?;
    Ok(())
}

#[tokio::test]
async fn short_waits_fire_at_one_and_five_minutes_for_independent_recipients() {
    let (_tmp, app, _) = fixture().await;
    app.db(|db| {
        let base = Utc::now().timestamp() - 301;
        start_fixture(db, base)?;
        db.execute_batch(r#"INSERT INTO alert_preferences(player,revision,in_app,shared,kinds,no_progress_minutes)
            VALUES(1,1,1,0,'["no_progress"]',5),(2,1,1,1,'["no_progress"]',1);"#)?;
        let values = measurements();
        let deliveries = |db: &Connection| -> Result<Vec<(i64, i64, i64)>> {
            let mut query = db.prepare("SELECT a.recipient,e.amount,e.at FROM gameplay_alerts a
                JOIN character_events e ON e.id=a.event WHERE a.kind='no_progress' ORDER BY e.at")?;
            let rows = query.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
                .collect::<rusqlite::Result<_>>()?;
            Ok(rows)
        };

        for delay in [0, 59] {
            assert!(sample(db, base + delay, base + delay, &values)?);
        }
        assert!(deliveries(db)?.is_empty());
        for delay in [60, 61, 120, 180, 240, 299] {
            assert!(sample(db, base + delay, base + delay, &values)?);
        }
        assert_eq!(deliveries(db)?, [(2, 1, base + 60)]);
        for delay in [300, 301] {
            assert!(sample(db, base + delay, base + delay, &values)?);
        }
        assert_eq!(deliveries(db)?, [(2, 1, base + 60), (1, 5, base + 300)]);
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn each_recipient_gets_their_threshold_once_and_queued_delivery_rechecks_scope() {
    let (_tmp, app, _) = fixture().await;
    app.db(|db| {
        let now = Utc::now().timestamp();
        let base = now - 3600;
        start_fixture(db, base)?;
        db.execute_batch(r#"
            INSERT INTO sroster_player VALUES
                (3,'issuer','f3','Friend 3','3333'),(4,'issuer','f4','Friend 4','4444'),
                (5,'issuer','f5','Friend 5','5555'),(6,'issuer','f6','Unrelated','6666');
            INSERT INTO sroster_friendgrant(access,character_id,grantee_id)
                VALUES ('read',1,3),('play',1,4),('read',1,5);
            INSERT INTO alert_preferences(player,revision,in_app,shared,kinds,no_progress_minutes)
                VALUES(1,1,1,0,'["no_progress"]',10),(2,1,1,1,'["no_progress"]',15),
                (3,1,1,1,'["no_progress"]',20),(4,1,1,1,'["no_progress"]',30),
                (5,1,1,1,'["no_progress"]',60),(6,1,1,1,'["no_progress"]',10);
            INSERT INTO discord_alert_settings(player,revision,enabled,webhook) VALUES(5,1,1,X'01');
            INSERT INTO push_devices(id,player,endpoint_digest,browser_digest,session,subscription,vapid_public,name,created)
                VALUES('fixture',5,'target','browser','session',X'02','vapid','Fixture',unixepoch());
        "#)?;
        let values = measurements();
        let active = |db: &Connection| -> Result<Vec<(i64, i64, i64)>> {
            let mut query = db.prepare("SELECT a.recipient,e.amount,e.at FROM gameplay_alerts a
                JOIN character_events e ON e.id=a.event WHERE a.kind='no_progress' ORDER BY a.recipient")?;
            let results = query.query_map([], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(results)
        };
        for delay in (0..=3600).step_by(60) {
            let at = base + delay;
            assert!(sample(db, at, at, &values)?);
            if delay == 540 {
                assert!(active(db)?.is_empty());
            }
            if delay == 600 {
                assert_eq!(active(db)?, [(1, 10, at)]);
                db.execute("UPDATE alert_preferences SET no_progress_minutes=30 WHERE player=1", [])?;
            }
        }
        assert!(!sample(db, now, now, &values)?);
        assert_eq!(active(db)?, [
            (1, 10, base + 600), (2, 15, base + 900), (3, 20, base + 1200),
            (4, 30, base + 1800), (5, 60, now),
        ]);
        assert_eq!(db.query_row("SELECT count(*) FROM discord_alert_deliveries WHERE recipient=5 AND kind='no_progress'", [], |r| r.get::<_, i64>(0))?, 1);
        assert_eq!(db.query_row("SELECT count(*) FROM push_alert_deliveries WHERE device='fixture' AND kind='no_progress'", [], |r| r.get::<_, i64>(0))?, 1);
        assert_eq!(db.query_row("SELECT json_type(latest,'$.game_session') FROM sroster_character WHERE id=1",
            [], |r| r.get::<_, Option<String>>(0))?, None);
        let event = db.query_row("SELECT event FROM alert_no_progress_notices WHERE recipient=5", [], |r| r.get(0))?;
        let pending = Source { player:5, event:Some(event), note:None, reminder:None,
            kind:"no_progress".into(), occurred_at:now };
        assert!(matches!(delivery::content(db, &pending)?, Some(Content::Event { amount:Some(60), .. })));
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=5", [])?;
        assert!(delivery::content(db, &pending)?.is_none());
        db.execute("INSERT INTO sroster_friendgrant(access,character_id,grantee_id) VALUES('read',1,5)", [])?;
        let mut gained = values;
        gained["kill_count"] = json!(101);
        sample(db, now+20, now+20, &gained)?;
        assert!(delivery::content(db, &pending)?.is_none());
        assert_eq!(active(db)?.len(), 5);
        assert!(!db.prepare("SELECT 1 FROM alert_no_progress_notices")?.exists([])?);
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn missing_state_trace_death_gain_and_reconnect_restart_the_observation() {
    let (_tmp, app, _) = fixture().await;
    app.db(|db| {
        let base = Utc::now().timestamp() - 10_000;
        start_fixture(db, base)?;
        db.execute("INSERT INTO alert_preferences(player,revision,in_app,shared,kinds,no_progress_minutes)
            VALUES(1,1,1,0,'[\"no_progress\"]',10)", [])?;
        let values = measurements();
        let mut at = base;
        for (key, changed) in [
            ("tracing",json!(true)), ("tracing",Value::Null), ("dead",json!(true)),
            ("botting",json!(false)), ("game_session",Value::Null), ("kill_count",Value::Null),
            ("game_session",json!("1181012760774113a59af25428b930d9")), ("xp",json!(51)),
            ("sp",json!(301)), ("gold",json!(50001)), ("kill_count",json!(101)),
        ] {
            for _ in 0..10 {
                sample(db, at, at, &values)?;
                at += 60;
            }
            let mut changed_sample = values.clone();
            changed_sample[key] = changed;
            sample(db, at, at, &changed_sample)?;
            at += 60;
            // Restore normal measurements after changing the observed native state.
            // SP and gold decreases can reflect spending, so start the next case after a gap.
            at += 91;
        }
        assert!(!db.prepare("SELECT 1 FROM gameplay_alerts WHERE kind='no_progress'")?.exists([])?);
        for delay in (0..=600).step_by(60) {
            sample(db, at+delay, at+delay, &values)?;
        }
        let old = |db: &Connection| db.query_row("SELECT count(*) FROM gameplay_alerts WHERE kind='no_progress'", [], |r| r.get::<_, i64>(0));
        assert_eq!(old(db)?, 1);
        let mut changed = values.clone();
        changed["xp"] = json!(51);
        for delay in (620..=1220).step_by(60) {
            sample(db, at+delay, at+delay, &changed)?;
        }
        assert_eq!(old(db)?, 2);
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn live_recovery_cancels_pending_delivery_and_rearms_on_the_next_full_report() {
    let (_tmp, app, _) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let anchor = Utc::now().timestamp() + 1;
    let event = app.db(move |db| {
        let base = anchor - 600;
        start_fixture(db, base)?;
        db.execute("INSERT INTO alert_preferences(player,revision,in_app,shared,kinds,no_progress_minutes)
            VALUES(1,1,1,0,'[\"no_progress\"]',10)", [])?;
        let values = measurements();
        for delay in (0..=600).step_by(60) {
            sample(db, base + delay, base + delay, &values)?;
        }
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        Ok(db.query_row("SELECT event FROM alert_no_progress_notices WHERE recipient=1", [], |r| r.get::<_, i64>(0))?)
    }).await.unwrap();

    let api = router(app.clone());
    let login = measurements()["game_session"].as_str().unwrap().to_owned();
    let publish = async |path: &str, body: Value| {
        api.clone().oneshot(Request::post(path).header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json").body(Body::from(body.to_string())).unwrap())
            .await.unwrap().status().as_u16()
    };
    let observe = async |session: &str, sequence, at, values: Value| {
        publish("/v1/telemetry/live", json!({"server":"Legion","name":"Blade","at":anchor,
            "game_session":session,"sequence":sequence,"observed_at":at,"teleport":0,"values":values})).await
    };
    let deliverable = async || {
        app.db(move |db| {
            let source = Source { player:1, event:Some(event), note:None, reminder:None,
                kind:"no_progress".into(), occurred_at:anchor };
            Ok(delivery::content(db, &source)?.is_some())
        }).await.unwrap()
    };
    assert!(deliverable().await);
    assert_eq!(observe(&login, 1, anchor, json!({"xp":51})).await, 204);
    assert_eq!(observe(&login, 2, anchor + 2, json!({"gold":49900,"sp":299,"kill_count":100})).await, 204);
    assert_eq!(observe(&"a".repeat(32), 3, anchor + 2, json!({"kill_count":101})).await, 409);
    assert_eq!(observe(&login, 2, anchor + 2, json!({"kill_count":101})).await, 204);
    assert_eq!(observe(&login, 3, anchor + 1, json!({"tracing":true})).await, 204);
    assert!(deliverable().await);

    assert_eq!(observe(&login, 4, anchor + 2, json!({"kill_count":101})).await, 204);
    assert!(!deliverable().await);
    let next = anchor + 3;
    let mut report = measurements();
    report.as_object_mut().unwrap().extend(json!({"version":1,"server":"Legion","name":"Blade",
        "at":next,"level":114}).as_object().unwrap().clone());
    assert_eq!(publish("/v1/report", report).await, 204);
    app.db(move |db| {
        assert_eq!(db.query_row("SELECT started FROM alert_no_progress_episodes WHERE character=1",
            [], |r| r.get::<_, i64>(0))?, next);
        assert_eq!(db.query_row("SELECT count(*) FROM gameplay_alerts WHERE kind='no_progress'",
            [], |r| r.get::<_, i64>(0))?, 1);
        assert!(!db.prepare("SELECT 1 FROM alert_no_progress_notices")?.exists([])?);
        Ok(())
    }).await.unwrap();

    assert_eq!(publish("/v1/telemetry/live", json!({"server":"Legion","name":"Blade","at":next,
        "game_session":login,"sequence":5,"observed_at":next+1,"teleport":0,"values":{"tracing":true}})).await, 204);
    app.db(|db| {
        assert!(!db.prepare("SELECT 1 FROM alert_no_progress_episodes WHERE character=1")?.exists([])?);
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn alert_settings_validate_threshold_and_preserve_it_for_older_clients() {
    let (_tmp, app, session) = fixture().await;
    let service = router(app);
    let send = async |prefs: Value| {
        service.clone().oneshot(Request::put("/api/alerts/settings")
            .header("cookie", format!("sroster_session={session}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(prefs.to_string())).unwrap()).await.unwrap()
    };
    let mut prefs = json!({"revision":0,"in_app":true,"shared":true,
        "kinds":["no_progress"],"no_progress_minutes":12});
    assert_eq!(send(prefs.clone()).await.status(), 400);
    prefs["no_progress_minutes"] = json!(1);
    assert_eq!(send(prefs.clone()).await.status(), 200);
    assert_eq!(send(prefs.clone()).await.status(), 409);
    prefs["revision"] = json!(1);
    prefs.as_object_mut().unwrap().remove("no_progress_minutes");
    let response = send(prefs).await;
    assert_eq!(response.status(), 200);
    let data: Value = serde_json::from_slice(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap();
    assert_eq!(data["settings"]["no_progress_minutes"], 1);
    assert_eq!(data["no_progress_options"], json!([1,5,10,15,20,30,60]));
    let response = send(json!({
        "revision":2,"in_app":true,"shared":true,"kinds":["no_progress"],"no_progress_minutes":5
    })).await;
    assert_eq!(response.status(), 200);
    let data: Value = serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap();
    assert_eq!(data["settings"]["no_progress_minutes"], 5);
}
