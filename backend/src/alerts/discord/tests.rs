use super::*;
use crate::{router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::{Method, Request},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{Timelike, Utc};
use serde_json::{Value, json};
use tower::ServiceExt;

const FIXTURE_ENDPOINT: &str = "https://discord.com/api/webhooks/123456789/fixture_token_use_only";

#[test]
fn only_discord_webhooks_open_and_ciphertext_is_bound_to_the_player() {
    let verified = endpoint(FIXTURE_ENDPOINT).unwrap();
    assert_eq!(verified.path(),"/api/v10/webhooks/123456789/fixture_token_use_only");
    for bad in [
        "https://discord.com.evil.example/api/webhooks/1/fixture_token_use_only",
        "https://discord.com@other.example/api/webhooks/1/fixture_token_use_only",
        "https://user@discord.com/api/webhooks/1/fixture_token_use_only",
        "https://discord.com:444/api/webhooks/1/fixture_token_use_only",
        "http://discord.com/api/webhooks/1/fixture_token_use_only",
        "https://discord.com/api/webhooks/1/fixture_token_use_only?param=x",
        "https://discord.com/api/webhooks/1/fixture_token_use_only/extra",
    ] {
        assert!(endpoint(bad).is_err());
    }
    let vault = Vault::from_env(&URL_SAFE_NO_PAD.encode([23;32])).unwrap();
    let first = vault.seal(41,&verified).unwrap();
    assert_ne!(first,vault.seal(41,&verified).unwrap());
    assert!(!first.windows(verified.as_str().len()).any(|p|p==verified.as_str().as_bytes()));
    assert_eq!(vault.open(41,&first).unwrap(),verified);
    assert!(vault.open(42,&first).is_err());
    let mut damaged = first;
    damaged[13] ^= 1;
    assert!(vault.open(41,&damaged).is_err());
}

#[tokio::test]
async fn webhook_lifecycle_uses_private_revisioned_settings_and_an_explicit_test() {
    let (_temp, mut app, token) = fixture().await;
    app.discord = Some(Arc::new(Discord::new(&URL_SAFE_NO_PAD.encode([99;32])).unwrap()));
    let service = router(app.clone());
    let call = async |method: Method, path: &str, data: Option<Value>, csrf: &str| {
        let response = service.clone().oneshot(Request::builder().method(method).uri(path)
            .header("cookie",format!("sroster_session={token}"))
            .header("x-csrf-token",csrf)
            .header("content-type","application/json")
            .body(data.map_or_else(Body::empty,|v| Body::from(v.to_string()))).unwrap()
        ).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(),10000).await.unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("fixture_token_use_only"));
        (status,serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null))
    };
    let path = "/api/alerts/discord";
    let save = json!({"revision":0,"enabled":false,"webhook":FIXTURE_ENDPOINT});
    assert_eq!(call(Method::PUT,path,Some(save.clone()),"wrong").await.0,403);
    let observed = call(Method::PUT,path,Some(save),"fixture-csrf").await;
    assert_eq!(observed.0,200);
    assert_eq!(observed.1["configured"],true);
    assert_eq!(observed.1["enabled"],false);
    assert!(observed.1["last_test"].is_null());
    let test = "/api/alerts/discord/test";
    assert_eq!(call(Method::POST,test,None,"fixture-csrf").await.0,409);
    let enabled = json!({"revision":1,"enabled":true});
    assert_eq!(call(Method::PUT,path,Some(enabled.clone()),"fixture-csrf").await.0,200);
    assert_eq!(call(Method::PUT,path,Some(enabled),"fixture-csrf").await.0,409);
    let queued = call(Method::POST,test,None,"fixture-csrf").await;
    assert_eq!(queued.0,202);
    assert_eq!(queued.1["last_test"]["state"],"queued");
    assert_eq!(call(Method::POST,test,None,"fixture-csrf").await.0,429);
    assert_eq!(call(Method::DELETE,"/api/alerts/discord?revision=1",None,"fixture-csrf").await.0,409);
    let removed = call(Method::DELETE,"/api/alerts/discord?revision=2",None,"fixture-csrf").await;
    assert_eq!(removed.0,200);
    assert_eq!(removed.1["configured"],false);
    assert_eq!(removed.1["enabled"],false);
    app.db(|db| {
        assert_eq!(db.query_row("SELECT state FROM discord_alert_deliveries",[],|r|r.get::<_,String>(0))?,"cancelled");
        assert!(queue::claim(db,Utc::now().timestamp())?.is_none());
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn grouped_disconnect_retry_rechecks_each_member_and_shares_one_provider_attempt() {
    let (_tmp, app, _) = fixture().await;
    app.db(|db| {
        let now = Utc::now().timestamp();
        db.execute("INSERT INTO discord_alert_settings(player,revision,enabled,webhook) VALUES(2,1,1,X'00')", [])?;
        let due = super::super::tests::seed_outbound_disconnect_group(db, now, now)?;
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2 AND character_id=3", [])?;
        assert!(queue::claim(db, due-1)?.is_none());
        let claimed = queue::claim(db, due)?.expect("one grouped webhook send");
        assert_eq!(claimed.ids.len(), 2);
        assert!(queue::claim(db, due)?.is_none());
        let payload = worker::payload(&claimed.content, "https://sroster.example", claimed.locale);
        assert_eq!(payload["content"], "Characters disconnected from Legion\nBlade\nWizard\n<https://sroster.example/alerts>");
        assert_eq!(payload["allowed_mentions"]["parse"], json!([]));

        let tx = db.transaction()?;
        tx.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2 AND character_id=1", [])?;
        super::super::delivery::cancel_without_grant(&tx, 1, 2)?;
        tx.commit()?;
        queue::finish(db,&claimed,queue::Outcome::Throttled { seconds:4,global:false },due)?;
        assert!(queue::claim(db, due+3)?.is_none());
        let retry = queue::claim(db, due+4)?.expect("one remaining character");
        assert_eq!(retry.ids.as_slice(), &claimed.ids[1..]);
        let payload = worker::payload(&retry.content, "https://sroster.example", retry.locale);
        assert_eq!(payload["content"], "Disconnected from the game · Wizard · Legion\n<https://sroster.example/characters/2>");
        queue::finish(db,&retry,queue::Outcome::Sent { pause:0 },due+4)?;
        assert!(queue::claim(db, due+4)?.is_none());
        assert_eq!(db.query_row("SELECT count(*) FROM discord_alert_deliveries WHERE state='sent'", [], |r| r.get::<_, i64>(0))?, 1);
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn dispatch_preserves_in_app_preferences_and_rechecks_quiet_hours_and_sharing() {
    let (_temp, app, _) = fixture().await;
    app.db(|db| {
        let when = Utc::now();
        let now = when.timestamp();
        let minute = when.hour()*60 + when.minute();
        db.execute("INSERT INTO alert_preferences(player,revision,in_app,shared,kinds) VALUES(2,1,0,1,'[\"death\"]')",[])?;
        db.execute("INSERT INTO appearance_preferences(player,revision,character_page,locale) VALUES(2,1,'full','de')",[])?;
        db.execute("INSERT INTO discord_alert_settings(player,revision,enabled,webhook) VALUES(2,1,1,X'00')",[])?;
        db.execute(
            "INSERT INTO alert_quiet_hours VALUES(2,1,1,'UTC',?1,?2,'[]')",
            params![(minute+1430)%1440,(minute+10)%1440],
        )?;
        let create_death = |db: &Connection, key: &str| -> Result<()> {
            db.execute(
                "INSERT INTO character_events(character,event_key,at,kind,label) VALUES(1,?1,?2,'death','private-source')",
                params![key,now],
            )?;
            crate::alerts::event(db,db.last_insert_rowid(),"death").map(|_| ())
        };
        create_death(db,"one")?;
        assert!(queue::claim(db,now+1)?.is_none());
        assert_eq!(db.query_row("SELECT state FROM discord_alert_deliveries WHERE id=1",[],|r|r.get::<_,String>(0))?,"muted");
        assert!(!db.prepare("SELECT 1 FROM gameplay_alerts WHERE recipient=2")?.exists([])?);
        db.execute("UPDATE alert_quiet_hours SET exceptions='[\"death\"]' WHERE player=2",[])?;
        create_death(db,"two")?;
        let job = queue::claim(db,now+1)?.expect("allowed death");
        let payload = worker::payload(&job.content,"https://sroster.example",job.locale);
        assert_eq!(payload["allowed_mentions"]["parse"],json!([]));
        let summary = payload["content"].as_str().unwrap();
        assert!(summary.contains("Gestorben · Blade · Legion"));
        assert!(!summary.contains("private-source"));
        queue::finish(db,&job,queue::Outcome::Throttled { seconds:4,global:false },now+1)?;
        db.execute("UPDATE appearance_preferences SET locale='es' WHERE player=2",[])?;
        assert!(queue::claim(db,now+4)?.is_none());
        let retry = queue::claim(db,now+5)?.expect("eligible retry");
        assert_eq!(job.ids,retry.ids);
        assert_eq!(retry.locale, crate::locale::Locale::Es);
        queue::finish(db,&retry,queue::Outcome::Sent { pause:0 },now+5)?;
        create_death(db,"three")?;
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2",[])?;
        assert!(queue::claim(db,now+6)?.is_none());
        assert_eq!(db.query_row("SELECT state FROM discord_alert_deliveries WHERE id=3",[],|r|r.get::<_,String>(0))?,"cancelled");

        db.execute_batch("INSERT INTO notes VALUES('note',2,'Private note','Secret body',0,'[]',1,1);
            INSERT INTO note_reminders(note,id,kind,threshold) VALUES('note','reminder','time',1);
            UPDATE alert_quiet_hours SET exceptions='[\"reminder\"]' WHERE player=2;")?;
        db.execute("UPDATE note_reminders SET fired=?1 WHERE note='note'",[now])?;
        let reminder = queue::claim(db,now+6)?.expect("allowed reminder");
        assert!(matches!(&reminder.content,super::super::delivery::Content::Reminder));
        let payload = worker::payload(&reminder.content,"https://sroster.example",reminder.locale);
        assert_eq!(payload["content"],"Hay un recordatorio de Sroster pendiente. <https://sroster.example/notifications>");
        Ok(())
    }).await.unwrap();
}
