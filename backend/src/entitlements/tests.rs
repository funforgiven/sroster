use super::DAY;
use crate::{router, telemetry, tests::fixture};
use axum::{body::{Body, to_bytes}, http::Request};
use serde_json::{Value, json};
use tower::ServiceExt;

#[tokio::test]
async fn vip_and_premium_keep_independent_thresholds_and_current_account_visibility() {
    let (_tmp, app, friend) = fixture().await;
    let now = chrono::Utc::now().timestamp();
    let ends = now + 3600;
    let issued = ends - 3 * DAY - 100;
    let first = "a".repeat(32);
    let second = "b".repeat(32);
    let vip = |session: &str, at, expiry| json!({
        "game_session":session,"observed_at":at,"period_ends_at":expiry,"source":"isro_login_unix"
    });
    app.db(move |db| {
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [issued - 1])?;
        db.execute_batch("INSERT INTO alert_preferences(player,revision,in_app,shared,kinds)
            VALUES(2,1,1,1,'[\"entitlement_ending\"]');
            INSERT INTO discord_alert_settings(player,revision,enabled,webhook) VALUES(2,1,1,X'01');
            INSERT INTO push_devices(id,player,endpoint_digest,browser_digest,session,subscription,vapid_public,name,created)
              VALUES('vip-device',2,'endpoint','browser','session',X'01','vapid','Fixture device',unixepoch());")?;
        let mut publish = |at, account, session: &str, vip: Value, premium: Value| {
            let report = json!({"version":1,"server":"Legion","name":"Blade","at":at,"level":114,
                "game_account_id":account,"game_session":session,"vip":vip,"premium":premium});
            telemetry::save(db, "test".into(), serde_json::from_value(report).unwrap(), at)
        };
        let premium = |session: &str, observed| json!({"game_session":session,"observed_at":observed,
            "model":7381,"name":"Native premium","period_seconds":ends - observed,
            "quota_seconds":3600,"paused":false});
        let initial = vip(&first, issued, Some(ends));
        assert!(publish(issued, 17, &first, initial.clone(), premium(&first, issued))?);
        assert!(publish(ends - 3*DAY, 17, &first, initial.clone(), premium(&first, issued))?);
        assert!(publish(ends - 3*DAY + 1, 17, &first, initial.clone(), premium(&first, issued))?);
        let relog = ends - 2*DAY;
        assert!(publish(relog, 17, &second, initial, premium(&second, relog))?);
        let observed = vip(&second, relog + 1, Some(ends));
        assert!(publish(relog + 1, 17, &second, observed.clone(), premium(&second, relog))?);
        assert!(publish(ends - DAY, 17, &second, observed.clone(), premium(&second, relog))?);
        assert!(publish(ends - DAY + 1, 17, &second, observed, premium(&second, relog))?);
        assert!(publish(now - 2, 17, &second, vip(&second, now - 2, None), premium(&second, relog))?);
        let renewed = now + 2*DAY;
        assert!(publish(now - 1, 17, &second, vip(&second, now - 1, Some(renewed)), premium(&second, relog))?);

        let events = db.prepare("SELECT label,amount FROM character_events WHERE kind='entitlement_ending' ORDER BY id")?
            .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        assert_eq!(events, [("Native premium", 3), ("VIP", 3), ("Native premium", 1), ("VIP", 1), ("VIP", 3)]
            .map(|(label, days)| (label.to_owned(), days)));
        assert_eq!(db.query_row("SELECT count(*) FROM gameplay_alerts WHERE kind='entitlement_ending'",
            [], |r| r.get::<_, u32>(0))?, 5);
        for table in ["discord_alert_deliveries", "push_alert_deliveries"] {
            let queued = db.prepare(&format!("SELECT occurred_at FROM {table} WHERE kind='entitlement_ending'"))?
                .query_map([], |row| row.get::<_, i64>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
            assert_eq!(queued, [now - 1]);
        }
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let get = async |path: &str| {
        let reply = api.clone().oneshot(Request::get(path)
            .header("cookie", format!("sroster_session={friend}")).body(Body::empty()).unwrap()).await.unwrap();
        let status = reply.status();
        let body = serde_json::from_slice::<Value>(&to_bytes(reply.into_body(), 40_000).await.unwrap()).unwrap();
        (status, body)
    };
    let (_, detail) = get("/api/characters/1").await;
    assert_eq!(detail["character"]["vip"], json!({"observed_at":now-1,
        "period_ends_at":now+2*DAY,"source":"isro_login_unix"}));
    assert_eq!(detail["character"]["premium"]["period_ends_at"], ends);
    assert_eq!(get("/api/alerts").await.1["unread"], 5);
    app.db(move |db| {
        db.execute("UPDATE sroster_character SET received_at=datetime(?1,'unixepoch') WHERE id=1", [now-91])?;
        Ok(())
    }).await.unwrap();
    let (status, roster) = get("/api/party").await;
    assert_eq!(status, 200);
    assert!(roster["now"].as_i64().unwrap() >= now);
    let member = roster["members"].as_array().unwrap().iter().find(|member| member["id"] == 1).unwrap();
    assert_eq!(member["online"], false);
    assert_eq!(member["vip"], detail["character"]["vip"]);
    assert_eq!(member["premium"], detail["character"]["premium"]);
    let (_, stale_detail) = get("/api/characters/1").await;
    assert_eq!(stale_detail["character"]["online"], false);
    assert_eq!(stale_detail["character"]["vip"], member["vip"]);
    assert_eq!(stale_detail["character"]["premium"], member["premium"]);

    app.db(move |db| {
        let third = "c".repeat(32);
        let report = json!({"version":1,"server":"Legion","name":"Blade","at":now,"level":114,
            "game_account_id":18,"game_session":third,"vip":vip(&third,now,None)});
        assert!(telemetry::save(db, "test".into(), serde_json::from_value(report).unwrap(), now)?);
        Ok(())
    }).await.unwrap();
    let (_, detail) = get("/api/characters/1").await;
    assert_eq!(detail["character"]["vip"]["period_ends_at"], Value::Null);
    assert!(detail["character"].get("premium").is_none());
    assert_eq!(get("/api/alerts").await.1["unread"], 0);
}

#[test]
fn vip_requires_a_qualified_date_field_and_matching_session() {
    let session = "a".repeat(32);
    let at = 1_800_000_000;
    let mut report: telemetry::Report = serde_json::from_value(json!({"version":1,"server":"Test",
        "name":"Blade","at":at,"level":1,"vip":{"game_session":session,"observed_at":at,
            "source":"isro_login_unix","period_ends_at":null}})).unwrap();
    assert!(super::read_vip(&report, None, Some(&session)).is_none());
    assert!(super::read_vip(&report, Some(17), None).is_none());
    assert_eq!(super::read_vip(&report, Some(17), Some(&session)).unwrap().view()["period_ends_at"], Value::Null);
    for date in [json!(0), json!(123456), json!(u32::MAX), json!(u64::MAX)] {
        report.measurements["vip"]["period_ends_at"] = date;
        assert!(super::read_vip(&report, Some(17), Some(&session)).is_none());
    }
    report.measurements["vip"].as_object_mut().unwrap().remove("period_ends_at");
    assert!(super::read_vip(&report, Some(17), Some(&session)).is_none());
}
