use super::*;
use crate::{router, tests::fixture};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Method, Request},
};
use chrono::{Timelike, Utc};
use tower::ServiceExt;

const PATH: &str = "/api/alerts/telegram";
const SECRET: &str = "fixture_telegram_webhook_verification_0001";

fn bot() -> Telegram {
    Telegram::new(
        "123456:fixture_telegram_token_value",
        "fixture_sroster_bot".into(),
        SECRET.into(),
        &URL_SAFE_NO_PAD.encode([91; 32]),
    )
    .unwrap()
}

async fn call(
    router: &Router,
    method: Method,
    path: &str,
    session: Option<&str>,
    csrf: &str,
    secret: &str,
    input: Value,
) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header("x-csrf-token", csrf)
        .header("content-type", "application/json")
        .header(SECRET_HEADER, secret);
    if let Some(session) = session {
        request = request.header("cookie", format!("sroster_session={session}"));
    }
    let response = router
        .clone()
        .oneshot(request.body(Body::from(input.to_string())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 32_768).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

fn update(code: &str, kind: &str, id: i64, sender: i64) -> Value {
    json!({"update_id":21,"message":{"chat":{"id":id,"type":kind},"from":{"id":sender,"is_bot":false},
        "text":format!("/start {code}")}})
}

fn link_code(link: &Value) -> String {
    let url = Url::parse(link["url"].as_str().unwrap()).unwrap();
    assert_eq!(url.origin().ascii_serialization(), "https://t.me");
    assert_eq!(url.path(), "/fixture_sroster_bot");
    url.query_pairs()
        .find(|(key, _)| key == "start")
        .unwrap()
        .1
        .into_owned()
}

#[tokio::test]
async fn dashboard_links_private_chat_once_with_notification_choices_and_disconnect() {
    let (_temp, mut app, session) = fixture().await;
    app.telegram = Some(Arc::new(bot()));
    let api = router(app.clone());
    let link_path = format!("{PATH}/link");
    let hook = format!("{PATH}/webhook");
    let test = format!("{PATH}/test");
    let browser = async |method, path: &str, value| {
        call(
            &api,
            method,
            path,
            Some(&session),
            "fixture-csrf",
            "",
            value,
        )
        .await
    };
    let provider =
        async |secret: &str, value| call(&api, Method::POST, &hook, None, "", secret, value).await;
    assert_eq!(
        call(&api, Method::GET, PATH, None, "", "", Value::Null)
            .await
            .0,
        401
    );
    assert_eq!(
        call(
            &api,
            Method::POST,
            &link_path,
            Some(&session),
            "bad",
            "",
            Value::Null
        )
        .await
        .0,
        403
    );
    assert_eq!(browser(Method::POST, &test, Value::Null).await.0, 409);
    let (status, link) = browser(Method::POST, &link_path, Value::Null).await;
    assert_eq!(status, 201);
    let code = link_code(&link);
    let waiting = browser(Method::GET, PATH, Value::Null).await.1;
    assert_eq!(waiting["pending_until"], link["expires_at"]);
    assert!(!waiting.to_string().contains(&code));
    assert_eq!(browser(Method::POST, &link_path, Value::Null).await.0, 429);
    assert_eq!(
        provider("wrong", update(&code, "private", 321, 321))
            .await
            .0,
        403
    );
    assert_eq!(
        provider(SECRET, update(&code, "group", 321, 321)).await.0,
        204
    );
    assert_eq!(
        provider(SECRET, update(&code, "private", 321, 333)).await.0,
        204
    );
    let (status, ack) = provider(SECRET, update(&code, "private", 321, 321)).await;
    assert_eq!(status, 200);
    assert_eq!(ack["method"], "sendMessage");
    assert_eq!(ack["chat_id"], 321);
    assert_eq!(
        provider(SECRET, update(&code, "private", 333, 333)).await.0,
        204
    );
    let connected = browser(Method::GET, PATH, Value::Null).await.1;
    assert_eq!(connected["connected"], true);
    assert_eq!(connected["kinds"], json!([]));
    assert!(connected["pending_until"].is_null());
    assert!(connected.get("chat_id").is_none());
    assert!(connected.get("destination").is_none());
    assert_eq!(
        browser(
            Method::PUT,
            PATH,
            json!({"revision":1,"kinds":["death","death"]})
        )
        .await
        .0,
        400
    );
    assert_eq!(
        browser(
            Method::PUT,
            PATH,
            json!({"revision":1,"kinds":["death","reminder","item_watch"]})
        )
        .await
        .0,
        200
    );
    assert_eq!(
        browser(Method::PUT, PATH, json!({"revision":1,"kinds":["unique"]}))
            .await
            .0,
        409
    );
    assert_eq!(
        browser(Method::POST, &test, Value::Null).await.1["last_test"]["state"],
        "queued"
    );
    assert_eq!(browser(Method::POST, &test, Value::Null).await.0, 429);
    let (status, export) = browser(Method::GET, "/api/account/export", Value::Null).await;
    assert_eq!(status, 200);
    assert_eq!(
        export["telegram_delivery"],
        json!([{
            "revision":2,"kinds":["death","reminder","item_watch"],"connected":1
        }])
    );
    assert_eq!(export["telegram_receipts"][0]["state"], "queued");
    assert!(!export.to_string().contains(&code));
    assert_eq!(
        browser(Method::DELETE, &format!("{PATH}?revision=1"), Value::Null)
            .await
            .0,
        409
    );
    assert_eq!(
        browser(Method::DELETE, &format!("{PATH}?revision=2"), Value::Null)
            .await
            .0,
        204
    );
    let disconnected = browser(Method::GET, PATH, Value::Null).await.1;
    assert_eq!(disconnected["connected"], false);
    assert_eq!(disconnected["last_test"]["state"], "cancelled");
    assert!(
        app.db(|db| queue::claim(db, Utc::now().timestamp(), 123456))
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn expires_codes_rejects_reuse_of_another_destination_and_rechecks_the_originating_session() {
    let (_temp, mut app, session) = fixture().await;
    app.telegram = Some(Arc::new(bot()));
    let owner = auth::random();
    let owner_hash = auth::digest(&owner);
    app.db(move |db| {
        db.execute(
            "INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)",
            [owner_hash],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    let api = router(app.clone());
    let link_path = format!("{PATH}/link");
    let hook = format!("{PATH}/webhook");
    let new_link = async |session: &str| {
        call(
            &api,
            Method::POST,
            &link_path,
            Some(session),
            "fixture-csrf",
            "",
            Value::Null,
        )
        .await
        .1
    };
    let first = link_code(&new_link(&session).await);
    let redeem_value = async |code: &str, chat| {
        call(
            &api,
            Method::POST,
            &hook,
            None,
            "",
            SECRET,
            update(code, "private", chat, chat),
        )
        .await
        .0
    };
    let saved = app.telegram.clone().unwrap();
    app.db(move |db| {
        db.execute("UPDATE telegram_link_codes SET expires=unixepoch()-1,created=unixepoch()-400 WHERE player=2",[])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(redeem_value(&first, 1234).await, 204);
    let valid = link_code(&new_link(&session).await);
    assert_eq!(redeem_value(&first, 1234).await, 204);
    assert_eq!(redeem_value(&valid, 1234).await, 200);
    let linked_owner = link_code(&new_link(&owner).await);
    assert_eq!(redeem_value(&linked_owner, 1234).await, 204);
    app.db(|db| {
        db.execute(
            "INSERT INTO dashboard_pins(player,encoded) VALUES(1,'fixture-digest')",
            [],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(redeem_value(&linked_owner, 5432).await, 204);
    let owner_hash = auth::digest(&owner);
    app.db(move |db| {
        db.execute("DELETE FROM dashboard_pins WHERE player=1", [])?;
        db.execute("DELETE FROM web_sessions WHERE digest=?1", [owner_hash])?;
        let data: Vec<u8> = db.query_row(
            "SELECT destination FROM telegram_alert_settings WHERE player=2",
            [],
            |r| r.get(0),
        )?;
        assert!(saved.vault.open(saved.scope(1).as_bytes(), &data).is_err());
        assert_eq!(
            saved.vault.open(saved.scope(2).as_bytes(), &data)?,
            1234_i64.to_be_bytes()
        );
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(redeem_value(&linked_owner, 5432).await, 204);
}

#[tokio::test]
async fn queue_requires_the_telegram_opt_in_current_grant_and_quiet_hours() {
    let (_temp, app, _) = fixture().await;
    app.db(|db| {
        let now = Utc::now();
        let minute = now.hour()*60+now.minute();
        let now = now.timestamp();
        db.execute_batch("INSERT INTO alert_preferences(player,revision,in_app,shared,kinds) VALUES(2,1,0,1,'[\"death\",\"level_up\"]');
            INSERT INTO telegram_alert_settings(player,revision,bot_id,destination_key,destination,kinds)
                VALUES(2,1,123456,X'11',X'22','[\"death\",\"reminder\"]');
            INSERT INTO notes VALUES('note',2,'Private note','Private body',0,'[]',1,1);
            INSERT INTO note_reminders(note,id,kind,threshold) VALUES('note','reminder','time',1);")?;
        db.execute("INSERT INTO alert_quiet_hours VALUES(2,1,1,'UTC',?1,?2,'[]')",params![(minute+1430)%1440,(minute+10)%1440])?;
        let event = |db: &Connection, key: &str, kind: &str| -> Result<()> {
            db.execute("INSERT INTO character_events(character,event_key,at,kind,label) VALUES(1,?1,?2,?3,'private-source')",
                params![key,now,kind])?;
            crate::alerts::event(db,db.last_insert_rowid(),kind).map(|_| ())
        };
        event(db,"ignored","level_up")?;
        assert!(!db.prepare("SELECT 1 FROM telegram_alert_deliveries")?.exists([])?);
        event(db,"one","death")?;
        assert!(queue::claim(db,now+1,123456)?.is_none());
        assert!(db.prepare("SELECT 1 FROM telegram_alert_deliveries WHERE state='muted'")?.exists([])?);
        db.execute("UPDATE alert_quiet_hours SET exceptions='[\"death\",\"reminder\"]' WHERE player=2",[])?;
        event(db,"two","death")?;
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2",[])?;
        assert!(queue::claim(db,now+2,123456)?.is_none());
        assert!(db.prepare("SELECT 1 FROM telegram_alert_deliveries WHERE state='cancelled'")?.exists([])?);
        db.execute("UPDATE note_reminders SET fired=?1 WHERE note='note'",[now])?;
        let job = queue::claim(db,now+2,123456)?.expect("personal reminder");
        assert!(matches!(&job.content, crate::alerts::delivery::Content::Reminder));
        queue::finish(db,&job,queue::Outcome::Throttled(7),now+2)?;
        assert!(queue::claim(db,now+8,123456)?.is_none());
        let retry=queue::claim(db,now+9,123456)?.expect("explicit rate limit retry");
        assert_eq!(retry.id,job.id);
        queue::finish(db,&retry,queue::Outcome::Blocked,now+9)?;
        assert!(read(db,2,Some(123456))?["connected"]==false);
        Ok(())
    }).await.unwrap();
}
