use super::*;
use axum::{body::{Body, to_bytes}, http::Request};
use tower::ServiceExt;

#[test]
fn overnight_quiet_hours_apply_to_both_dst_occurrences_and_honor_exceptions() {
    let policy = Settings {
        enabled: true,
        timezone: "America/New_York".into(),
        starts: 23 * 60 + 15,
        ends: 2 * 60 + 30,
        exceptions: vec!["death".into()],
        ..Settings::default()
    };
    let utc = |s: &str| DateTime::parse_from_rfc3339(s).unwrap().timestamp();
    assert!(policy.permits("unique", [utc("2026-10-31T23:14:59-04:00")]).unwrap());
    assert!(!policy.permits("unique", [utc("2026-10-31T23:15:00-04:00")]).unwrap());
    assert!(!policy.permits("unique", [utc("2026-11-01T01:15:00-04:00")]).unwrap());
    assert!(!policy.permits("unique", [utc("2026-11-01T01:15:00-05:00")]).unwrap());
    assert!(policy.permits("death", [utc("2026-11-01T01:15:00-05:00")]).unwrap());
    assert!(policy.permits("unique", [utc("2026-11-01T02:30:00-05:00")]).unwrap());
    assert!(!policy.permits("unique", [
        utc("2026-10-31T23:14:00-04:00"),
        utc("2026-10-31T23:16:00-04:00"),
        utc("2026-11-01T02:31:00-05:00"),
    ]).unwrap());

    let daytime = Settings { starts: 10 * 60, ends: 15 * 60, ..policy };
    assert!(!daytime.permits("unique", [utc("2026-11-02T12:00:00-05:00")]).unwrap());
    assert!(daytime.permits("unique", [utc("2026-11-02T15:00:00-05:00")]).unwrap());
    let disabled = Settings { enabled:false, ..daytime };
    assert!(disabled.permits("unique", [utc("2026-11-02T12:00:00-05:00")]).unwrap());
}

#[tokio::test]
async fn quiet_hours_api_validates_rules_and_rejects_stale_updates() {
    let (_temp, app, token) = crate::tests::fixture().await;
    let service = crate::router(app);
    let api = async |input: Option<Value>, csrf: &str| {
        let req = if input.is_some() {
            Request::put("/api/alerts/quiet-hours")
        } else {
            Request::get("/api/alerts/quiet-hours")
        };
        let response = service.clone().oneshot(
            req.header("cookie",format!("sroster_session={token}"))
                .header("x-csrf-token",csrf)
                .header("content-type","application/json")
                .body(input.map_or_else(Body::empty,|v| Body::from(v.to_string()))).unwrap()
        ).await.unwrap();
        let status = response.status();
        let body: Value = serde_json::from_slice(&to_bytes(response.into_body(),5000).await.unwrap()).unwrap();
        (status,body)
    };
    let (status, initial) = api(None, "").await;
    assert_eq!(status,200);
    assert_eq!(initial["settings"]["enabled"],false);
    let edit = json!({"revision":0,"enabled":true,"timezone":"Europe/Istanbul",
        "starts":1320,"ends":420,"exceptions":["death"]});
    assert_eq!(api(Some(edit.clone()), "invalid").await.0,403);
    let (status,saved) = api(Some(edit.clone()), "fixture-csrf").await;
    assert_eq!(status,200);
    assert_eq!(saved["settings"]["revision"],1);
    assert_eq!(api(Some(edit), "fixture-csrf").await.0,409);
    let mut invalid = saved["settings"].clone();
    invalid["exceptions"] = json!(["death","death"]);
    assert_eq!(api(Some(invalid), "fixture-csrf").await.0,400);
    assert_eq!(api(None, "").await.1["settings"],saved["settings"]);
}

#[tokio::test]
async fn changing_quiet_hours_preserves_muted_events_and_reminders_in_each_queue() {
    let (_temp, app, token) = crate::tests::fixture().await;
    let transports = [
        ("discord_alert_deliveries", "recipient,revision", "2,1", "recipient=2"),
        ("push_alert_deliveries", "device", "'phone'", "device='phone'"),
        ("telegram_alert_deliveries", "recipient,revision", "2,1", "recipient=2"),
    ];
    app.db(move |db| {
        db.execute_batch(
            "INSERT INTO alert_quiet_hours VALUES(2,1,1,'UTC',1380,420,'[\"death\"]');
             INSERT INTO discord_alert_settings(player,revision,enabled,webhook)
                VALUES(1,1,1,X'01'),(2,1,1,X'02');
             INSERT INTO push_devices(id,player,endpoint_digest,browser_digest,session,subscription,vapid_public,name,created)
                VALUES('phone',2,'endpoint','browser','session',X'01','vapid','Phone',unixepoch());
             INSERT INTO telegram_alert_settings(player,revision,bot_id,destination_key,destination,kinds)
                VALUES(2,1,10,X'01',X'02','[\"unique\",\"death\",\"reminder\"]');
             INSERT INTO notes VALUES('note',2,'Private note','Body',0,'[]',1,1);
             INSERT INTO note_reminders(note,id,kind,threshold) VALUES('note','reminder','time',1);",
        )?;
        let utc = |s: &str| DateTime::parse_from_rfc3339(s).unwrap().timestamp();
        let before = utc("2026-12-01T22:58:00Z");
        let inside = utc("2026-12-01T23:02:00Z");
        let near_end = utc("2026-12-02T06:58:00Z");
        let after = utc("2026-12-02T07:01:00Z");
        let events = [(1, "unique", before, inside), (2, "unique", near_end, after),
            (3, "death", inside, inside), (4, "unique", after, after)];
        for (id, kind, occurred, _) in events {
            db.execute("INSERT INTO character_events(id,character,event_key,at,kind)
                VALUES(?1,1,?2,?3,?4)", params![id, id.to_string(), occurred, kind])?;
        }
        db.execute("INSERT INTO gameplay_alerts(recipient,event,kind,at) VALUES(2,1,'unique',?1)", [before])?;
        db.execute("INSERT INTO discord_alert_deliveries(recipient,revision,event,kind,occurred_at,created,due)
            VALUES(1,1,1,'unique',?1,?2,?2)", params![before, inside])?;
        for (table, target, values, _) in transports {
            let mut enqueue = db.prepare(&format!("INSERT INTO {table}({target},event,kind,occurred_at,created,due)
                VALUES({values},?1,?2,?3,?4,?4)"))?;
            for (id, kind, occurred, created) in events {
                enqueue.execute(params![id, kind, occurred, created])?;
            }
            enqueue.execute(params![Option::<i64>::None, "test", inside, inside])?;
            db.execute(&format!("INSERT INTO {table}({target},note,reminder,kind,occurred_at,created,due)
                VALUES({values},'note','reminder','reminder',?1,?1,?1)"), [inside])?;
        }
        Ok(())
    }).await.unwrap();

    let service = crate::router(app.clone());
    let save = async |revision| {
        service.clone().oneshot(Request::put("/api/alerts/quiet-hours")
            .header("cookie", format!("sroster_session={token}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(json!({"revision":revision,"enabled":false,"timezone":"UTC",
                "starts":1380,"ends":420,"exceptions":[]}).to_string())).unwrap()).await.unwrap().status()
    };
    assert_eq!(save(0).await, 409);
    assert_eq!(save(1).await, 200);
    assert_eq!(save(2).await, 200);

    app.db(move |db| {
        for (table, _, _, recipient) in transports {
            let states = db.prepare(&format!("SELECT state FROM {table} WHERE {recipient} ORDER BY id"))?
                .query_map([], |row| row.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            let expected = ["muted", "muted", "queued", "queued", "queued", "muted"].map(str::to_owned);
            assert_eq!(states.as_slice(), &expected, "{table}");
        }
        assert_eq!(db.query_row("SELECT state FROM discord_alert_deliveries WHERE recipient=1",
            [], |row| row.get::<_, String>(0))?, "queued");
        assert_eq!(crate::alerts::inbox_snapshot(db, 2)?["unread"], 1);
        Ok(())
    }).await.unwrap();
}
