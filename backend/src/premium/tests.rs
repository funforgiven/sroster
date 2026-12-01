use crate::entitlements::DAY;
use crate::{router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::Request};
use serde_json::{Value, json};
use tower::ServiceExt;

#[tokio::test]
async fn premium_countdown_and_thresholds_keep_the_native_period_and_game_account() {
    let (_tmp, app, friend) = fixture().await;
    let now = chrono::Utc::now().timestamp();
    let expiry = now + 100;
    let issued = expiry - 3 * DAY - 100;
    let first = "a".repeat(32);
    let second = "b".repeat(32);
    let ticket = |session: &str, observed, period, quota| json!({"game_session":session,
        "observed_at":observed,"model":7381,"name":"Native premium","period_seconds":period,
        "quota_seconds":quota,"paused":true});
    let fresh = ticket(&first, issued, expiry - issued, 3600);
    app.db(move |db| {
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [issued - 1])?;
        db.execute("INSERT INTO alert_preferences(player,revision,in_app,shared,kinds)
            VALUES(2,1,1,1,'[\"entitlement_ending\"]')", [])?;
        let mut publish = |at, account, session: &str, premium| {
            let report = json!({"version":1,"server":"Legion","name":"Blade","at":at,"level":114,
                "game_account_id":account,"game_session":session,"premium":premium});
            crate::telemetry::save(db, "test".into(), serde_json::from_value(report).unwrap(), at)
        };
        assert!(publish(issued, 17, &first, fresh.clone())?);
        assert!(publish(expiry - 3 * DAY, 17, &first, fresh.clone())?);
        assert!(publish(expiry - 3 * DAY + 1, 17, &first, fresh.clone())?);
        assert!(publish(expiry - 3 * DAY + 20, 17, &first, fresh.clone())?);
        assert!(publish(expiry - 2 * DAY, 17, &second, fresh)?); // Previous game session's packet.
        let updated_at = expiry - 2 * DAY + 20;
        let refreshed = ticket(&second, updated_at, expiry - updated_at + 3, 3500);
        assert!(publish(updated_at, 17, &second, refreshed.clone())?);
        assert!(publish(expiry - DAY + 3, 17, &second, refreshed.clone())?);
        assert!(publish(expiry - DAY + 4, 17, &second, refreshed.clone())?);
        assert!(!publish(expiry - DAY + 4, 17, &second, refreshed)?);
        assert!(publish(now - 2, 17, &second, ticket(&second, now - 2, 0, 31))?);
        assert!(publish(now - 1, 17, &second, ticket(&second, now - 1, 2 * DAY, 7200))?);
        let issued = db.prepare("SELECT amount FROM character_events WHERE kind='entitlement_ending' ORDER BY id")?
            .query_map([], |row| row.get::<_, i64>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
        assert_eq!(issued, [3, 1, 3]);
        Ok(())
    }).await.unwrap();

    let api = router(app.clone());
    let get = async |path: &str, viewer: &str| {
        let reply = api.clone().oneshot(Request::get(path).header("cookie", format!("sroster_session={viewer}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        let status = reply.status();
        let body = to_bytes(reply.into_body(), 30_000).await.unwrap();
        (status, serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null))
    };
    let path = "/api/characters/1";
    let detail = get(path, &friend).await.1;
    let view = &detail["character"]["premium"];
    assert_eq!(view, &json!({"model":7381,"name":"Native premium","observed_at":now-1,
        "period_ends_at":now-1+2*DAY,"quota_seconds":7200,"paused":true}));
    assert_eq!(get(path, "").await.0, 401);
    assert_eq!(get("/api/alerts", &friend).await.1["unread"], 3);
    let history = get("/api/history?kind=entitlement_ending&range=7d", &friend).await.1;
    assert_eq!(history["events"][0]["label"], "Native premium");
    assert_eq!(history["events"].as_array().unwrap().len(), 3);

    app.db(move |db| {
        // A first sighting below one day uses the nearer threshold.
        let last = "c".repeat(32);
        let report = json!({"version":1,"server":"Legion","name":"Blade","at":now,"level":114,
            "game_account_id":18,"game_session":last,"premium":{"game_session":last,"observed_at":now,
            "model":7381,"name":null,"period_seconds":1800,"quota_seconds":0,"paused":false}});
        assert!(crate::telemetry::save(db, "test".into(), serde_json::from_value(report).unwrap(), now)?);
        Ok(())
    }).await.unwrap();
    let inbox = get("/api/alerts", &friend).await.1;
    assert_eq!(inbox["unread"], 1);
    assert_eq!(inbox["alerts"][0]["amount"], 1);
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(get(path, &friend).await.0, 404);
    assert_eq!(get("/api/alerts", &friend).await.1["unread"], 0);
}

#[test]
fn native_premium_requires_current_session_and_distinguishes_ended_period_from_quota() {
    let session = "a".repeat(32);
    let timer = json!({"game_session":session,"observed_at":100,"model":100,"name":null,
        "period_seconds":0,"quota_seconds":80,"paused":true});
    let mut report: crate::telemetry::Report = serde_json::from_value(json!({"version":1,"server":"Test",
        "name":"Blade","at":110,"level":1,"game_account_id":17,"premium":timer})).unwrap();
    assert!(super::read(&report, None, Some(&session)).is_none());
    assert!(super::read(&report, Some(17), None).is_none());
    let premium = super::read(&report, Some(17), Some(&session)).unwrap().view();
    assert_eq!(premium["period_ends_at"], Value::Null);
    assert_eq!(premium["quota_seconds"], 80);
    report.measurements["premium"]["observed_at"] = json!(111);
    assert!(super::read(&report, Some(17), Some(&session)).is_none());
}
