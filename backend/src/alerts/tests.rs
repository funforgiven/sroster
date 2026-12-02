use super::*;
use crate::{router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use tower::ServiceExt;

pub(super) fn seed_outbound_disconnect_group(db: &mut Connection, received: i64, at: i64) -> Result<i64> {
    let tx = db.transaction()?;
    tx.execute_batch("INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples) VALUES
        (2,'Wizard','Legion',1,1,CURRENT_TIMESTAMP,100,'{}','[]'),
        (3,'Scout','Other server',1,1,CURRENT_TIMESTAMP,100,'{}','[]');
        INSERT INTO sroster_friendgrant(access,character_id,grantee_id) VALUES('read',2,2),('read',3,2);
        INSERT INTO alert_preferences(player,revision,in_app,shared,kinds) VALUES(2,1,0,1,'[\"game_disconnect\"]');")?;
    let mut due = None;
    for (character, offset) in [(1, 0), (2, -1), (3, -2)] {
        let source_at = at + offset;
        let event_id = tx.query_row("INSERT INTO character_events(character,event_key,at,kind)
            VALUES(?1,'native disconnect',?2,'game_disconnect') RETURNING id", params![character, source_at], |row| row.get(0))?;
        disconnects::attach(&tx, event_id, character, source_at, received)?;
        event(&tx, event_id, "game_disconnect")?;
        due = disconnects::delivery_due(&tx, event_id)?;
    }
    tx.commit()?;
    Ok(due.expect("qualified disconnect deadline"))
}

#[tokio::test]
async fn native_disconnect_alerts_group_only_visible_members_at_read_time() {
    let (_tmp, app, friend) = fixture().await;
    let owner = crate::auth::random();
    let digest = crate::auth::digest(&owner);
    let token = format!("sroster_{}", crate::auth::random());
    let publisher = crate::auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 10;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [publisher])?;
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [digest])?;
        db.execute("INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples) VALUES
            (2,'Wizard','Legion',1,1,CURRENT_TIMESTAMP,?1,'{}','[]'),
            (3,'Scout','Other server',1,1,CURRENT_TIMESTAMP,?1,'{}','[]'),
            (4,'Gatherer','Legion',1,1,CURRENT_TIMESTAMP,?1,'{}','[]')", [at])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at])?;
        db.execute_batch("INSERT INTO sroster_friendgrant(access,character_id,grantee_id) VALUES('read',2,2);
            INSERT INTO alert_preferences(player,revision,in_app,shared,kinds) VALUES(2,1,1,1,'[\"game_disconnect\"]');
            INSERT INTO social_frames(character,installation,session)
            SELECT id,1,printf('%032d',id) FROM sroster_character;")?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let disconnect = async |character: i64, name: &str, server: &str, offset: i64| {
        let body = json!({"server":server,"name":name,"at":at,"events":[{
            "id":uuid::Uuid::new_v4(),"kind":"game_disconnect","at":at+offset,
            "disconnect_session":format!("{character:032}")
        }]});
        let reply = api.clone().oneshot(Request::post("/v1/events")
            .header("authorization", format!("Bearer {token}")).header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap();
        assert_eq!(reply.status(), StatusCode::NO_CONTENT);
    };
    let read = async |path: &str, viewer: &str| {
        let reply = api.clone().oneshot(Request::get(path)
            .header("cookie", format!("sroster_session={viewer}")).body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(reply.status(), StatusCode::OK);
        serde_json::from_slice::<Value>(&to_bytes(reply.into_body(), 16_384).await.unwrap()).unwrap()
    };
    let mark = async |viewer: &str, id: i64| {
        api.clone().oneshot(Request::post(format!("/api/alerts/{id}/read"))
            .header("cookie", format!("sroster_session={viewer}")).header("x-csrf-token", "fixture-csrf")
            .body(Body::empty()).unwrap()).await.unwrap().status()
    };
    let first = json!({"character":1,"name":"Blade","server":"Legion"});
    let second = json!({"character":2,"name":"Wizard","server":"Legion"});
    let third = json!({"character":3,"name":"Scout","server":"Other server"});
    disconnect(1, "Blade", "Legion", 0).await;
    let solo = read("/api/alerts", &friend).await;
    assert_eq!(solo["unread"], 1);
    assert!(solo["alerts"][0]["characters"].is_null());
    let receipt = solo["alerts"][0]["id"].as_i64().unwrap();

    disconnect(3, "Scout", "Other server", 2).await;
    assert_eq!(read("/api/alerts", &friend).await, solo);
    disconnect(2, "Wizard", "Legion", 1).await;
    disconnect(2, "Wizard", "Legion", 1).await;
    let shared = read("/api/alerts", &friend).await;
    assert_eq!(shared["unread"], 1);
    assert_eq!(shared["alerts"][0]["id"], receipt);
    assert_eq!(shared["alerts"][0]["characters"], json!([first.clone(), second.clone()]));
    let owned = read("/api/alerts", &owner).await;
    assert_eq!(owned["unread"], 1);
    assert_eq!(owned["alerts"][0]["characters"], json!([first, second, third]));
    assert_eq!(read("/api/history?kind=connection", &owner).await["events"].as_array().unwrap().len(), 3);

    let owner_receipt = owned["alerts"][0]["id"].as_i64().unwrap();
    assert_eq!(mark(&friend, owner_receipt).await, StatusCode::NOT_FOUND);

    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2 AND character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    let reduced = read("/api/alerts", &friend).await;
    assert_eq!(reduced["alerts"][0]["character"], 2);
    assert!(reduced["alerts"][0]["characters"].is_null());
    assert_eq!(reduced["unread"], 1);
    let remaining = reduced["alerts"][0]["id"].as_i64().unwrap();
    assert_ne!(receipt, remaining);
    assert_eq!(mark(&friend, receipt).await, StatusCode::NOT_FOUND);
    assert_eq!(read("/api/alerts", &friend).await, reduced);
    assert_eq!(mark(&friend, remaining).await, StatusCode::NO_CONTENT);
    assert_eq!(mark(&friend, remaining).await, StatusCode::NO_CONTENT);
    assert_eq!(read("/api/alerts", &friend).await["unread"], 0);

    app.db(|db| {
        db.execute("INSERT INTO sroster_friendgrant(access,character_id,grantee_id) VALUES('read',1,2)", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read("/api/alerts", &friend).await["unread"], 1);
    assert_eq!(read("/api/alerts", &owner).await["unread"], 1);
    assert_eq!(mark(&owner, owner_receipt).await, StatusCode::NO_CONTENT);
    assert_eq!(read("/api/alerts", &owner).await["unread"], 0);
    assert_eq!(read("/api/alerts", &friend).await["unread"], 1);

    disconnect(4, "Gatherer", "Legion", 8).await;
    assert_eq!(read("/api/alerts", &owner).await["unread"], 1);
}

#[tokio::test]
async fn disconnect_grouping_bounds_elapsed_time_and_separates_owners_and_repeat_logins() {
    let (_tmp, app, _) = fixture().await;
    app.db(|db| {
        db.execute_batch("INSERT INTO sroster_installation(id,name,credential_digest,created_at,owner_id)
            VALUES(2,'Second PC','other',CURRENT_TIMESTAMP,2);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples) VALUES
            (2,'Wizard','Legion',1,1,CURRENT_TIMESTAMP,100,'{}','[]'),
            (3,'Friend','Legion',2,2,CURRENT_TIMESTAMP,100,'{}','[]'),
            (4,'Scout','Legion',1,1,CURRENT_TIMESTAMP,100,'{}','[]'),
            (5,'Gatherer','Legion',1,1,CURRENT_TIMESTAMP,100,'{}','[]');")?;
        let attach = |character: i64, key: &str, at: i64, received: i64| -> Result<(i64, i64)> {
            let event = db.query_row(
                "INSERT INTO character_events(character,event_key,at,kind) VALUES(?1,?2,?3,'game_disconnect') RETURNING id",
                params![character,key,at], |row| row.get(0),
            )?;
            disconnects::attach(db, event, character, at, received)?;
            Ok((event, db.query_row("SELECT batch FROM alert_disconnect_events WHERE event=?1", [event], |row| row.get(0))?))
        };
        let (anchor, group) = attach(1, "initial", 100, 104)?;
        assert_eq!(group, anchor);
        assert_eq!(attach(2, "late", 98, 105)?.1, anchor);
        let (other, group) = attach(3, "different owner", 102, 105)?;
        assert_eq!(group, other);
        let (repeat, group) = attach(1, "another login", 106, 106)?;
        assert_eq!(group, repeat);
        let (late, group) = attach(4, "too late for the first receipt window", 101, 112)?;
        assert_eq!(group, repeat);
        assert_ne!(group, late);
        let (distant, group) = attach(5, "different observed time", 114, 113)?;
        assert_eq!(group, distant);
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn a_late_native_death_completes_the_same_window_for_every_channel() {
    let (_temp, app, _) = fixture().await;
    app.db(|db| {
        let tx = db.transaction()?;
        tx.execute_batch(
            "INSERT INTO sroster_gameaccount(id,server,number,owner_id) VALUES(10,'Legion',10,1),(11,'Legion',11,1);
             UPDATE sroster_character SET account_id=10 WHERE id=1;
             INSERT INTO alert_preferences(player,revision,in_app,shared,kinds)
                VALUES(2,1,1,1,'[\"repeated_deaths\"]');
             INSERT INTO discord_alert_settings(player,revision,enabled,webhook) VALUES(2,1,1,X'00');
             INSERT INTO push_devices(id,player,endpoint_digest,browser_digest,session,subscription,vapid_public,name,created)
                VALUES('phone',2,'endpoint','browser','session',X'01','vapid','Phone',unixepoch());
             INSERT INTO telegram_alert_settings(player,revision,bot_id,destination_key,destination,kinds)
                VALUES(2,1,123456,X'11',X'22','[\"repeated_deaths\"]');",
        )?;
        let newest = chrono::Utc::now().timestamp() - 10;
        let record = |key: &str, at: i64, account: i64, kind: &str| -> Result<i64> {
            let id = tx.query_row(
                "INSERT INTO character_events(character,account,event_key,at,kind)
                 VALUES(1,?1,?2,?3,?4) RETURNING id",
                params![account, key, at, kind],
                |row| row.get(0),
            )?;
            event(&tx, id, kind)?;
            Ok(id)
        };
        record("first", newest - 1800, 10, "death")?;
        record("other account", newest - 40, 11, "death")?;
        record("transport", newest - 20, 10, "transport_death")?;
        let third = record("newest", newest, 10, "death")?;
        assert_eq!(inbox_snapshot(&tx, 2)?["unread"], 0);

        let late = record("late middle", newest - 900, 10, "death")?;
        event(&tx, late, "death")?;
        record("another", newest + 1, 10, "death")?;
        let inbox = inbox_snapshot(&tx, 2)?;
        assert_eq!(inbox["unread"], 1);
        assert_eq!(inbox["alerts"][0]["at"], newest);
        for (table, recipient) in [
            ("gameplay_alerts", "recipient=2"),
            ("discord_alert_deliveries", "recipient=2"),
            ("push_alert_deliveries", "device='phone'"),
            ("telegram_alert_deliveries", "recipient=2"),
        ] {
            let events = tx.prepare(&format!("SELECT event FROM {table} WHERE {recipient} AND kind='repeated_deaths'"))?
                .query_map([], |row| row.get::<_, i64>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            assert_eq!(events, [third], "{table}");
        }
        tx.commit()?;
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn vip_delivery_requires_the_same_active_period_and_read_grant() {
    let (_temp, app, _) = fixture().await;
    app.db(|db| {
        let now = chrono::Utc::now().timestamp();
        let ends = now + 3600;
        db.execute_batch("INSERT INTO sroster_gameaccount(id,server,number,owner_id) VALUES(10,'Legion',10,1);
            INSERT INTO alert_preferences(player,revision,in_app,shared,kinds)
                VALUES(2,1,1,1,'[\"entitlement_ending\"]');")?;
        db.execute("UPDATE sroster_character SET account_id=10,
            latest=json_set(latest,'$.vip',json_object('period_ends_at',?1)) WHERE id=1", [ends])?;
        db.execute("INSERT INTO vip_periods VALUES(1,10,?1,2)", [ends])?;
        let id: i64 = db.query_row("INSERT INTO character_events(character,account,event_key,at,kind,label,amount)
            VALUES(1,10,?1,?2,'entitlement_ending','VIP',1) RETURNING id",
            params![format!("vip:10:{ends}:1"), now], |r| r.get(0))?;
        let source = delivery::Source { player:2,event:Some(id),note:None,reminder:None,
            kind:"entitlement_ending".to_owned(),occurred_at:now };
        assert!(delivery::content(db, &source)?.is_some());
        db.execute("UPDATE sroster_character SET latest=json_remove(latest,'$.vip') WHERE id=1", [])?;
        assert!(delivery::content(db, &source)?.is_none());
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.vip',json_object('period_ends_at',?1)) WHERE id=1", [ends])?;
        db.execute("UPDATE vip_periods SET expires_at=expires_at+86400", [])?;
        assert!(delivery::content(db, &source)?.is_none());
        db.execute("UPDATE vip_periods SET expires_at=?1", [ends])?;
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        assert!(delivery::content(db, &source)?.is_none());
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn drop_rules_use_typed_categories_and_private_watch_terms_on_every_channel() {
    let (_temp, app, friend) = fixture().await;
    let api = router(app.clone());
    let save = async |body: Value| {
        let response = api.clone().oneshot(Request::put("/api/alerts/settings")
            .header("cookie", format!("sroster_session={friend}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap();
        let status = response.status();
        let data: Value = serde_json::from_slice(&to_bytes(response.into_body(), 16000).await.unwrap()).unwrap();
        (status, data)
    };
    let kinds = json!(["drop_weapons", "drop_armor", "drop_shields", "drop_accessories"]);
    let request = |revision| json!({"revision":revision,"in_app":true,"shared":true,"kinds":kinds});
    let mut duplicate = request(0);
    duplicate["watch_terms"] = json!(["ÉBÈNE  BOW", "ébène bow"]);
    assert_eq!(save(duplicate).await.0, 400);
    let mut first = request(0);
    let entries = json!(["  ÉBÈNE  BOW ", "BOW"]);
    first["watch_terms"] = entries.clone();
    let (status, prefs) = save(first).await;
    assert_eq!(status, 200);
    assert_eq!(prefs["settings"]["watch_terms"], entries);
    assert!(prefs["settings"].get("watch_keys").is_none());
    assert_eq!(save(request(1)).await.1["settings"]["watch_terms"], entries);

    app.db(|db| {
        let tx = db.transaction()?;
        tx.execute_batch(r#"INSERT INTO discord_alert_settings(player,revision,enabled,webhook) VALUES(2,1,1,X'00');
          INSERT INTO push_devices(id,player,endpoint_digest,browser_digest,session,subscription,vapid_public,name,created)
          VALUES('phone',2,'endpoint','browser','session',X'01','vapid','Phone',unixepoch());
          INSERT INTO telegram_alert_settings(player,revision,bot_id,destination_key,destination,kinds)
          VALUES(2,1,5,X'03',X'02','["drop_accessories","drop_armor","drop_shields","drop_weapons","item_watch"]');"#)?;
        for (key, kind, name, category) in [
            ("first", "rare_drop", "Ébène bow", Some("weapons")),
            ("second", "drop", "Armor", Some("armor")),
            ("third", "drop", "Shield", Some("shields")),
            ("fourth", "drop", "Ring", Some("accessories")),
            ("untyped", "drop", "Ring", None),
        ] {
            let id: i64 = tx.query_row("INSERT INTO character_events(character,event_key,at,kind,label)
                VALUES(1,?1,unixepoch(),?2,?3) RETURNING id", params![key,kind,name], |r| r.get(0))?;
            if let Some(category) = category {
                tx.execute("INSERT INTO drop_items(event,source,category) VALUES(?1,'equipment',?2)", params![id,category])?;
            }
            event(&tx, id, kind)?;
            event(&tx, id, kind)?;
        }
        let kinds = |sql: &str| -> Result<Vec<String>> {
            Ok(tx.prepare(sql)?.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?)
        };
        let expected = ["drop_accessories", "drop_armor", "drop_shields", "drop_weapons", ITEM_WATCH];
        for sql in [
            "SELECT kind FROM gameplay_alerts WHERE recipient=2 ORDER BY kind",
            "SELECT kind FROM discord_alert_deliveries WHERE recipient=2 ORDER BY kind",
            "SELECT kind FROM push_alert_deliveries WHERE device='phone' ORDER BY kind",
            "SELECT kind FROM telegram_alert_deliveries WHERE recipient=2 ORDER BY kind",
        ] {
            assert_eq!(kinds(sql)?, expected.map(str::to_owned).to_vec());
        }
        assert_eq!(kinds("SELECT kind FROM gameplay_alerts WHERE recipient=1")?, vec!["rare_drop".to_owned()]);
        tx.commit()?;
        Ok(())
    }).await.unwrap();

    let mut relabel = request(2);
    relabel["watch_terms"] = json!(["Ébène Bow", "Bow"]);
    assert_eq!(save(relabel).await.0, 200);
    app.db(|db| {
        let id = db.query_row("SELECT id FROM character_events WHERE event_key='first'", [], |r| r.get(0))?;
        let source = delivery::Source { player:2,event:Some(id),note:None,reminder:None,
            kind:ITEM_WATCH.to_owned(),occurred_at:0 };
        assert!(delivery::content(db, &source)?.is_some());
        Ok(())
    }).await.unwrap();

    let mut clear = request(3);
    clear["watch_terms"] = json!([]);
    assert_eq!(save(clear).await.0, 200);
    app.db(|db| {
        let id = db.query_row("SELECT id FROM character_events WHERE event_key='first'", [], |r| r.get(0))?;
        let mut source = delivery::Source { player:2,event:Some(id),note:None,reminder:None,
            kind:ITEM_WATCH.to_owned(),occurred_at:0 };
        assert!(delivery::content(db, &source)?.is_none());
        source.kind = "drop_weapons".to_owned();
        assert!(delivery::content(db, &source)?.is_some());
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        assert!(delivery::content(db, &source)?.is_none());
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn native_watch_words_agree_at_receipt_queue_and_outbound_retry() {
    let (_temp, app, viewer) = fixture().await;
    let api = router(app.clone());
    let legacy_owner = auth::random();
    let legacy_digest = auth::digest(&legacy_owner);
    let publisher = format!("sroster_{}", auth::random());
    let digest = auth::digest(&publisher);
    let at = chrono::Utc::now().timestamp() - 5;
    let session = "a".repeat(32);
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [legacy_digest])?;
        db.execute_batch(r#"INSERT INTO alert_preferences(player,revision,in_app,shared,kinds,watch_terms)
            VALUES(1,1,1,0,'[]','["işik"]');
            INSERT INTO discord_alert_settings(player,revision,enabled,webhook) VALUES(2,1,1,X'00');
            INSERT INTO push_devices(id,player,endpoint_digest,browser_digest,session,subscription,vapid_public,name,created)
            VALUES('watch-phone',2,'endpoint','browser','session',X'01','vapid','Phone',unixepoch());
            INSERT INTO telegram_alert_settings(player,revision,bot_id,destination_key,destination,kinds)
            VALUES(2,1,5,X'03',X'02','["item_watch"]');"#)?;
        Ok(())
    }).await.unwrap();
    let save = async |browser: &str, revision, terms: Value| {
        api.clone().oneshot(Request::put("/api/alerts/settings")
            .header("cookie", format!("sroster_session={browser}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(json!({
                "revision":revision,"in_app":true,"shared":true,"kinds":[],"watch_terms":terms
            }).to_string())).unwrap()).await.unwrap().status()
    };
    let publish = async |path: &str, body: Value| {
        api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {publisher}"))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap().status()
    };
    let report = async |at, locale: Option<i64>| {
        assert_eq!(publish("/v1/report", json!({"version":1,"at":at,"server":"Legion","name":"Blade",
            "level":114,"game_locale":locale,"game_account_id":17,"game_session":session,
            "item_watch_observation":true})).await, 204);
    };
    let events = async |at, rows: Vec<Value>| {
        assert_eq!(publish("/v1/events", json!({"at":at,"server":"Legion","name":"Blade","events":rows})).await, 204);
    };
    let receipt = |at, kind: &str, label: &str, model| {
        let mut row = json!({"id":uuid::Uuid::new_v4(),"at":at,"kind":kind,"label":label,"amount":model});
        if kind != "drop" {
            row["acquisition_session"] = json!(session);
        }
        row
    };

    assert_eq!(save(&legacy_owner, 1, json!(["işik"])).await, 200);
    assert_eq!(save(&viewer, 0, json!(["IŞIK", " IŞIK "])).await, 400);
    assert_eq!(save(&viewer, 0, json!([" IŞIK ", "IŞIK İNCİ"])).await, 200);
    report(at, Some(56)).await;
    let native_name = "IŞIK I\u{0307}NCİ";
    let mut rows = ["drop", "item_pickup", "item_purchase", "item_trade"].into_iter().enumerate()
        .map(|(index, kind)| receipt(at, kind, native_name, index as i64 + 1)).collect::<Vec<_>>();
    rows.push(receipt(at, "drop", "işik eşya", 5));
    events(at, rows.clone()).await;
    events(at, rows).await;
    report(at + 1, None).await;
    events(at + 1, vec![receipt(at + 1, "drop", native_name, 6)]).await;

    async fn check_delivery(app: &App, after_edit: bool) {
        app.db(move |db| {
            for table in ["discord_alert_deliveries", "push_alert_deliveries", "telegram_alert_deliveries"] {
                let mut query = db.prepare(&format!("SELECT e.amount,q.state FROM {table} q
                    JOIN character_events e ON e.id=q.event WHERE q.kind='item_watch' ORDER BY e.amount"))?;
                let rows = query.query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)))?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                let expected = [1, 2, 3, 4, 6].map(|model|
                    (model, if after_edit && model < 6 { "cancelled" } else { "queued" }.to_owned()));
                assert_eq!(rows, expected.to_vec(), "{table}");
            }
            for model in [1, 6] {
                let id = db.query_row("SELECT id FROM character_events WHERE amount=?1 AND label IS NOT NULL",
                    [model], |row| row.get::<_, i64>(0))?;
                let source = delivery::Source { player:2,event:Some(id),note:None,reminder:None,
                    kind:ITEM_WATCH.to_owned(),occurred_at:0 };
                assert_eq!(delivery::content(db, &source)?.is_some(), !after_edit || model == 6);
            }
            let app_count: i64 = db.query_row("SELECT count(*) FROM gameplay_alerts WHERE recipient=2 AND kind='item_watch'",
                [], |row| row.get(0))?;
            assert_eq!(app_count, 5);
            let legacy_count: i64 = db.query_row("SELECT count(*) FROM gameplay_alerts WHERE recipient=1 AND kind='item_watch'",
                [], |row| row.get(0))?;
            assert_eq!(legacy_count, 6);
            Ok(())
        }).await.unwrap();
    }
    check_delivery(&app, false).await;
    assert_eq!(save(&viewer, 1, json!(["işik", "işik İNCİ"])).await, 200);
    check_delivery(&app, true).await;
    assert_eq!(save(&viewer, 2, json!(["IŞIK", "işik"])).await, 200);
    let inbox = api.oneshot(Request::get("/api/alerts")
        .header("cookie", format!("sroster_session={viewer}"))
        .body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(inbox.status(), 200);
    let inbox: Value = serde_json::from_slice(&to_bytes(inbox.into_body(), 16_000).await.unwrap()).unwrap();
    let shown = inbox["alerts"].as_array().unwrap();
    assert_eq!(shown.len(), 5);
    assert!(shown.iter().all(|alert| alert["kind"] == ITEM_WATCH && alert.get("game_locale").is_none()));
}

#[tokio::test]
async fn read_all_updates_only_currently_visible_receipts_even_beyond_the_first_page() {
    let (_temp, app, friend) = fixture().await;
    app.db(|db| {
        db.execute_batch("INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES(2,'Warrior','Legion',1,1,CURRENT_TIMESTAMP,unixepoch(),'{}','[]');
            INSERT INTO character_events(id,character,event_key,at,kind) VALUES
                (1,1,'visible',unixepoch(),'death'),(2,2,'unshared',unixepoch(),'death');
            INSERT INTO map_event_positions(event,installation,region,x,y,zone) VALUES
                (1,1,25038,125.5,-60,'Reported frontier'),(2,1,24440,15,16,'Private zone');
            INSERT INTO gameplay_alerts(recipient,event,kind,at) VALUES
                (2,1,'death',unixepoch()),(2,2,'death',unixepoch()),(1,1,'death',unixepoch());
            WITH RECURSIVE counter(n) AS (VALUES(1) UNION ALL SELECT n+1 FROM counter WHERE n<101)
            INSERT INTO gameplay_alerts(recipient,kind,at) SELECT 2,'test',unixepoch()-n FROM counter;")?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let inbox = async || {
        let response = api.clone().oneshot(Request::get("/api/alerts")
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 100000).await.unwrap()).unwrap()
    };
    let mark = async |csrf: &str| {
        api.clone().oneshot(Request::post("/api/alerts/read-all")
            .header("cookie", format!("sroster_session={friend}"))
            .header("x-csrf-token", csrf).body(Body::empty()).unwrap()).await.unwrap().status()
    };
    let before = inbox().await;
    let visible = before["alerts"].as_array().unwrap();
    assert_eq!(visible.len(), 100);
    assert_eq!(before["unread"], 102);
    let shared = visible.iter().find(|alert| alert["kind"] == "death").unwrap();
    assert_eq!(shared["position"], json!({"region":25038,"x":125.5,"y":-60.0,"zone":"Reported frontier"}));
    assert!(!before.to_string().contains("Private zone"));
    assert_eq!(mark("wrong").await, 403);
    assert_eq!(mark("fixture-csrf").await, 204);
    assert_eq!(mark("fixture-csrf").await, 204);
    assert_eq!(inbox().await["unread"], 0);
    app.db(|db| {
        let mut query = db.prepare("SELECT recipient,event FROM gameplay_alerts WHERE read_at IS NULL ORDER BY recipient")?;
        let rows = query.query_map([], |row| Ok((row.get::<_, i64>(0)?,row.get::<_, i64>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        assert_eq!(rows, vec![(1,1),(2,2)]);
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn event_alerts_require_enabled_rules_and_current_access() {
    let (_temp, app, friend) = fixture().await;
    let owner = auth::random();
    let hash = auth::digest(&owner);
    app.db(move |db| {
        db.execute(
            "INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)",
            [hash],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    let api = router(app.clone());
    let req = |method: &str, path: &str, session: &str, body: Value| {
        Request::builder()
            .method(method)
            .uri(path)
            .header("cookie", format!("sroster_session={session}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    };
    async fn data(r: axum::response::Response) -> Value {
        serde_json::from_slice(&to_bytes(r.into_body(), 10000).await.unwrap()).unwrap()
    }
    let ingest = |at: i64, kind: &'static str| {
        app.db(move |db| {
            let tx = db.transaction()?;
            tx.execute(
                "INSERT INTO character_events(character,event_key,at,kind) VALUES(1,?1,?2,?3)",
                params![at.to_string(), at, kind],
            )?;
            let id = tx.last_insert_rowid();
            event(&tx, id, kind)?;
            event(&tx, id, kind)?;
            tx.commit()?;
            Ok(())
        })
    };
    ingest(100, "death").await.unwrap();
    let get = |session: &str| req("GET", "/api/alerts", session, Value::Null);
    assert_eq!(
        data(api.clone().oneshot(get(&owner)).await.unwrap()).await["unread"],
        1
    );
    assert_eq!(
        data(api.clone().oneshot(get(&friend)).await.unwrap()).await["unread"],
        0
    );
    let prefs =
        json!({"revision":0,"in_app":true,"shared":true,"kinds":["death","repeated_deaths"]});
    let save = |v| req("PUT", "/api/alerts/settings", &friend, v);
    assert_eq!(
        api.clone()
            .oneshot(save(prefs.clone()))
            .await
            .unwrap()
            .status(),
        200
    );
    assert_eq!(
        api.clone().oneshot(save(prefs)).await.unwrap().status(),
        409
    );
    ingest(400, "death").await.unwrap();
    ingest(500, "alchemy").await.unwrap();
    ingest(600, "death").await.unwrap();
    ingest(800, "death").await.unwrap();
    let recent = data(api.clone().oneshot(get(&friend)).await.unwrap()).await;
    assert_eq!(recent["unread"], 4);
    assert_eq!(
        recent["alerts"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["kind"] == "repeated_deaths")
            .count(),
        1
    );
    let mark = format!("/api/alerts/{}/read", recent["alerts"][0]["id"]);
    assert_eq!(
        api.clone()
            .oneshot(req("POST", &mark, &friend, json!({})))
            .await
            .unwrap()
            .status(),
        204
    );
    assert_eq!(
        api.clone()
            .oneshot(req("POST", &mark, &owner, json!({})))
            .await
            .unwrap()
            .status(),
        404
    );
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(
        data(api.clone().oneshot(get(&friend)).await.unwrap()).await["unread"],
        0
    );
    assert_eq!(
        api.clone()
            .oneshot(req("POST", &mark, &friend, json!({})))
            .await
            .unwrap()
            .status(),
        404
    );
    assert_eq!(
        api.clone()
            .oneshot(req("POST", "/api/alerts/test", &friend, json!({})))
            .await
            .unwrap()
            .status(),
        201
    );
    let test = data(api.clone().oneshot(get(&friend)).await.unwrap()).await;
    assert_eq!(test["alerts"][0]["kind"], "test");
    assert!(test["alerts"][0]["character"].is_null());
    assert_eq!(
        api.clone()
            .oneshot(save(
                json!({"revision":1,"in_app":false,"shared":true,"kinds":[]})
            ))
            .await
            .unwrap()
            .status(),
        200
    );
    assert_eq!(
        api.oneshot(req("POST", "/api/alerts/test", &friend, json!({})))
            .await
            .unwrap()
            .status(),
        409
    );
}

#[tokio::test]
async fn a_reconnecting_report_settles_an_overdue_interval_before_rearming() {
    use crate::telemetry::{Report, save};

    let (_tmp, app, _) = fixture().await;
    app.db(|db| {
        let start: i64 = db.query_row("SELECT reported_at+1 FROM sroster_character WHERE id=1", [], |row| row.get(0))?;
        let report = |received: i64| Report {
            version: 1, at: received + 20, name: "Blade".into(), server: "Legion".into(),
            level: 114, game_account_id: Some(17), measurements: serde_json::Map::new(),
        };
        let count_timeouts = |db: &Connection| -> Result<i64> {
            Ok(db.query_row("SELECT count(*) FROM character_events WHERE kind='offline' AND character=1",
                [], |row| row.get(0))?)
        };
        assert!(save(db, "test".into(), report(start), start)?);
        db.execute_batch(r#"INSERT INTO alert_preferences(player,revision,in_app,shared,kinds)
             VALUES(2,1,1,1,'["offline"]');
            INSERT INTO notes(id,owner,title,body,done,todos,revision,updated) VALUES
                ('owner',1,'Owner reminder','',0,'[]',1,unixepoch()),
                ('friend',2,'Shared reminder','',0,'[]',1,unixepoch());
            INSERT INTO note_characters(note,character) VALUES('owner',1),('friend',1);"#)?;
        db.execute("INSERT INTO note_reminders(note,id,kind,character,threshold,armed,armed_after) VALUES
            ('owner','offline','offline',1,NULL,1,?1),('friend','offline','offline',1,NULL,1,?1),
            ('owner','clock','time',NULL,?1,0,NULL)", [start + 20])?;

        let reconnected = start + 91;
        assert!(!save(db, "test".into(), report(start), reconnected)?);
        assert_eq!(save(db, "test".into(), report(start - 1), reconnected).unwrap_err().0, StatusCode::CONFLICT);
        assert_eq!(count_timeouts(db)?, 0);
        assert!(save(db, "test".into(), report(reconnected), reconnected)?);
        let (at, account): (i64, i64) = db.query_row(
            "SELECT e.at,a.number FROM character_events e JOIN sroster_gameaccount a ON a.id=e.account
             WHERE e.character=1 AND e.kind='offline'", [], |row| Ok((row.get(0)?, row.get(1)?)))?;
        assert_eq!((at, account), (reconnected, 17));
        for player in [1, 2] {
            let inbox = inbox_snapshot(db, player)?;
            assert_eq!(inbox["alerts"][0]["kind"], "offline");
            assert_eq!(inbox["alerts"][0]["at"], reconnected);
            let reminders = crate::reminders::inbox_snapshot(db, player)?;
            assert_eq!(reminders["notifications"].as_array().unwrap().len(), 1);
            assert_eq!(reminders["notifications"][0]["cause"], "report_timeout");
        }
        assert!(!presence::tick(db, reconnected + 1)?);
        assert_eq!(crate::reminders::tick(db, reconnected + 1)?, 1); // The separate clock reminder.
        assert_eq!(count_timeouts(db)?, 1);

        let on_time = reconnected + 90;
        assert!(save(db, "test".into(), report(on_time), on_time)?);
        assert_eq!(count_timeouts(db)?, 1);
        let next_timeout = on_time + 91;
        assert!(presence::tick(db, next_timeout)?);
        assert!(save(db, "test".into(), report(next_timeout), next_timeout)?);
        assert_eq!(count_timeouts(db)?, 2);

        db.execute("INSERT INTO note_reminders(note,id,kind,character,armed,armed_after)
            VALUES('owner','replacement','offline',1,1,?1)", [next_timeout + 20])?;
        db.execute_batch("UPDATE sroster_installation SET revoked_at=CURRENT_TIMESTAMP WHERE id=1;
            INSERT INTO sroster_installation(id,name,credential_digest,owner_id,created_at)
                VALUES(2,'Replacement','other-digest',1,CURRENT_TIMESTAMP);")?;
        let replacement = next_timeout + 91;
        assert!(save(db, "other-digest".into(), report(replacement), replacement)?);
        assert_eq!(count_timeouts(db)?, 2);
        assert!(db.query_row("SELECT fired IS NULL FROM note_reminders WHERE note='owner' AND id='replacement'",
            [], |row| row.get::<_, bool>(0))?);
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn presence_alerts_rearm_on_reports_and_exclude_sroster_stops_and_revoked_installations() {
    let (_tmp, app, _) = fixture().await;
    app.db(|db|{
        let stop = |prior_received, observed_at| presence::Stop {
            character: 1, installation: 1, account: None, session: None,
            observed_at, prior_received, received_at: observed_at,
        };
        presence::report(db, 1, 120)?;
        assert!(stop(100, 120).full_report(db)?);
        presence::tick(db,210)?;
        let count=|db:&Connection,kind:&str|db.query_row("SELECT count(*) FROM gameplay_alerts WHERE kind=?1",[kind],|r|r.get::<_,i64>(0));
        assert_eq!(count(db,"observed_bot_stop")?,1); assert_eq!(count(db,"offline")?,0);
        presence::tick(db,211)?;presence::tick(db,212)?;
        assert_eq!(count(db,"offline")?,1);
        db.execute("INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,completed,expires)
            VALUES ('x','y',1,1,1,'stop_bot','done',290,300,350)",[])?;
        presence::report(db, 1, 310)?;
        assert!(!stop(290, 310).full_report(db)?);
        assert_eq!(count(db,"observed_bot_stop")?,1);
        presence::tick(db,401)?;assert_eq!(count(db,"offline")?,2);
        presence::report(db, 1, 445)?;
        assert_eq!(count(db,"observed_bot_stop")?,1);
        db.execute("UPDATE sroster_installation SET revoked_at=CURRENT_TIMESTAMP",[])?;
        presence::tick(db,536)?;assert_eq!(count(db,"offline")?,2);
        Ok(())
    }).await.unwrap();
}
