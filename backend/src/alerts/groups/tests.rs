use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::{auth, db::Result, router, tests::fixture};

const PRIMARY: &str = "6eab5306-1b32-4bec-a36e-5217c0bbae65";
const SECONDARY: &str = "c46970dc-4289-48e1-94b5-43beb8f47bfe";
const ALERT_GROUPS: &str = "/api/alerts/groups";
const ROSTER: &str = "/api/roster/organization";
const CSRF: &str = "fixture-csrf";

async fn call(api: &Router, method: &str, path: &str, session: &str, csrf: &str, body: Value) -> (StatusCode, Value) {
    let reply = api.clone().oneshot(Request::builder().method(method).uri(path)
        .header("cookie", format!("sroster_session={session}"))
        .header("x-csrf-token", csrf)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string())).unwrap()).await.unwrap();
    let status = reply.status();
    let bytes = to_bytes(reply.into_body(), 65_536).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

fn group(id: &str, name: &str, members: &[i64]) -> Value {
    json!({"id":id,"name":name,"members":members,"collapsed":false})
}

fn event(db: &Connection, name: &str, kind: &str) -> Result<i64> {
    let id = db.query_row("INSERT INTO character_events(character,event_key,at,kind)
        VALUES(1,?1,unixepoch(),?2) RETURNING id", params![name, kind], |row| row.get(0))?;
    crate::alerts::event(db, id, kind)?;
    Ok(id)
}

fn receipts(db: &Connection, event: i64, in_app: bool, external: Option<&str>) -> Result<()> {
    assert_eq!(db.prepare("SELECT 1 FROM gameplay_alerts WHERE recipient=2 AND event=?1")?.exists([event])?, in_app);
    for table in ["push_alert_deliveries", "discord_alert_deliveries"] {
        let mut state = db.prepare(&format!("SELECT state FROM {table} WHERE event=?1"))?;
        match external {
            Some(expected) => assert_eq!(state.query_row([event], |row| row.get::<_, String>(0))?, expected),
            None => assert!(!state.exists([event])?),
        }
    }
    Ok(())
}

#[tokio::test]
async fn group_rules_narrow_all_channels_and_follow_current_membership() {
    let (_dir, app, friend) = fixture().await;
    let owner = auth::random();
    let hash = auth::digest(&owner);
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [hash])?;
        db.execute_batch("INSERT INTO alert_preferences(player,revision,in_app,shared,kinds)
                VALUES(2,1,1,1,'[\"death\",\"level_up\"]');
            INSERT INTO discord_alert_settings(player,revision,enabled,webhook) VALUES(2,1,1,X'01');
            INSERT INTO push_devices(id,player,endpoint_digest,browser_digest,session,subscription,vapid_public,name,created)
                VALUES('fixture',2,'endpoint','browser','session',X'01','vapid','Fixture device',unixepoch());")?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let roster = |revision, groups: Vec<Value>| json!({"revision":revision,"order":[1],"groups":groups});
    let setting = |id: &str, kind: &str| format!("{ALERT_GROUPS}/{id}/{kind}");
    let primary = setting(PRIMARY, "death");
    let secondary = setting(SECONDARY, "death");
    let mute = json!({"muted":true});
    assert_eq!(call(&api, "GET", ALERT_GROUPS, "", "", Value::Null).await.0, 401);
    assert_eq!(call(&api, "PUT", ROSTER, &friend, CSRF,
        roster(0, vec![group(PRIMARY, "Party", &[1]),group(SECONDARY, "Quiet", &[])])).await.0, 200);
    assert_eq!(call(&api, "GET", ALERT_GROUPS, &owner, "", Value::Null).await.1, json!({"groups":[]}));
    assert_eq!(call(&api, "PUT", &primary, &owner, CSRF, mute.clone()).await.0, 404);
    assert_eq!(call(&api, "PUT", &primary, &friend, "wrong", mute.clone()).await.0, 403);
    assert_eq!(call(&api, "PUT", &setting(PRIMARY, "hunter"), &friend, CSRF, mute.clone()).await.0, 409);
    assert_eq!(call(&api, "PUT", &setting(PRIMARY, "invalid"), &friend, CSRF, mute.clone()).await.0, 400);

    let queued = app.db(|db| {
        let id = event(db, "before", "death")?;
        receipts(db, id, true, Some("queued"))?;
        Ok(id)
    }).await.unwrap();
    assert_eq!(call(&api, "PUT", &primary, &friend, CSRF, mute.clone()).await.0, 204);
    assert_eq!(call(&api, "PUT", &primary, &friend, CSRF, mute.clone()).await.0, 204);
    let groups = call(&api, "GET", ALERT_GROUPS, &friend, "", Value::Null).await.1;
    assert_eq!(groups["groups"][0], json!({"id":PRIMARY,"name":"Party","muted":["death"]}));
    app.db(move |db| {
        receipts(db, queued, true, Some("cancelled"))?;
        let source = crate::alerts::delivery::Source {
            player:2,event:Some(queued),note:None,reminder:None,kind:"death".into(),occurred_at:0,
        };
        assert!(crate::alerts::delivery::content(db, &source)?.is_none());
        let muted = event(db, "muted", "death")?;
        receipts(db, muted, false, None)?;
        assert!(db.prepare("SELECT 1 FROM gameplay_alerts WHERE recipient=1 AND event=?1")?.exists([muted])?);
        let level = event(db, "level", "level_up")?;
        receipts(db, level, true, Some("queued"))
    }).await.unwrap();

    assert_eq!(call(&api, "PUT", &primary, &friend, CSRF, json!({"muted":false})).await.0, 204);
    assert_eq!(call(&api, "PUT", &secondary, &friend, CSRF, mute.clone()).await.0, 204);
    let allowed = app.db(|db| {
        let id = event(db, "allowed", "death")?;
        receipts(db, id, true, Some("queued"))?;
        Ok(id)
    }).await.unwrap();
    assert_eq!(call(&api, "PUT", ROSTER, &friend, CSRF,
        roster(1, vec![group(PRIMARY, "Party", &[]),group(SECONDARY, "Quiet", &[1])])).await.0, 200);
    app.db(move |db| {
        receipts(db, allowed, true, Some("cancelled"))?;
        let moved = event(db, "moved", "death")?;
        receipts(db, moved, false, None)
    }).await.unwrap();

    assert_eq!(call(&api, "PUT", ROSTER, &friend, CSRF,
        roster(2, vec![group(PRIMARY, "Party", &[])])).await.0, 200);
    assert_eq!(call(&api, "PUT", &secondary, &friend, CSRF, mute).await.0, 404);
    assert_eq!(call(&api, "PUT", ROSTER, &friend, CSRF,
        roster(3, vec![group(PRIMARY, "Party", &[]),group(SECONDARY, "Quiet", &[1])])).await.0, 200);
    assert_eq!(call(&api, "GET", ALERT_GROUPS, &friend, "", Value::Null).await.1["groups"][1]["muted"], json!([]));
    app.db(|db| {
        let after = event(db, "after", "death")?;
        receipts(db, after, true, Some("queued"))?;
        assert!(!db.prepare("SELECT 1 FROM alert_group_mutes")?.exists([])?);
        Ok(())
    }).await.unwrap();
}
