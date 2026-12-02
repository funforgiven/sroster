use super::*;
use crate::{router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use tower::ServiceExt;

#[tokio::test]
async fn confirmed_exchange_gold_enters_private_history_once_in_its_native_account() {
    let (_tmp, app, friend) = fixture().await;
    let credential = format!("sroster_{}", crate::auth::random());
    let digest = crate::auth::digest(&credential);
    let at = Utc::now().timestamp() - 10;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at-1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app);
    let login = "a".repeat(32);
    let other_login = "b".repeat(32);
    let publish = async |offset: i64, account: i64, session: &str, locale: i64, events: Value| {
        let report = json!({"version":1,"at":at+offset,"server":"Legion","name":"Blade","level":114,
            "game_account_id":account,"game_session":session,"game_locale":locale,"gold":3000,
            "gold_exchange_events":events});
        let response = api.clone().oneshot(Request::post("/v1/report")
            .header("authorization", format!("Bearer {credential}")).header("content-type", "application/json")
            .body(Body::from(report.to_string())).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
    };
    let read = async |cookie: Option<&str>| {
        let request = Request::get("/api/history?kind=exchange_gold");
        let request = if let Some(cookie) = cookie { request.header("cookie", format!("sroster_session={cookie}")) } else { request };
        api.clone().oneshot(request.body(Body::empty()).unwrap()).await.unwrap()
    };
    let history = async || {
        let response = read(Some(&friend)).await;
        assert_eq!(response.status(), StatusCode::OK);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap()["events"].clone()
    };
    let event = |id, amount: i64, offset: i64, session: &str| json!({"id":id,"at":at+offset,
        "session":session,"amount":amount,"from_at":at});
    let outgoing = Uuid::new_v4();
    publish(0, 17, &login, 22, json!([])).await;
    publish(4, 17, &login, 22, json!([
        event(outgoing, -120, 2, &login),
        event(Uuid::new_v4(), 500, 3, &login),
        event(Uuid::new_v4(), 110, 1, &other_login),
        event(Uuid::new_v4(), 0, 2, &login),
        event(Uuid::new_v4(), 1_i64<<53, 2, &login),
        event(Uuid::new_v4(), 20, 8, &login),
    ])).await;
    publish(5, 17, &login, 22, json!([event(outgoing, -900, 2, &login)])).await;
    publish(6, 17, &login, 18, json!([event(Uuid::new_v4(), 200, 5, &login)])).await;
    let rows = history().await;
    assert_eq!(rows.as_array().unwrap().iter().map(|row| row["amount"].as_i64().unwrap()).collect::<Vec<_>>(), [500,-120]);
    assert!(rows[0]["label"].is_null());
    assert_eq!(read(None).await.status(), StatusCode::UNAUTHORIZED);
    publish(7, 18, &other_login, 22, json!([event(Uuid::new_v4(), -20, 6, &login)])).await;
    assert_eq!(history().await, json!([]));
}

#[tokio::test]
async fn distributions_attribute_each_wallet_and_correct_late_merchant_estimates() {
    use crate::telemetry::save;

    let (_tmp, app, _) = fixture().await;
    app.db(|db| {
        let now: DateTime<Utc> = "2026-12-02T12:00:00Z".parse().unwrap();
        let calendar = Calendar::new(now, chrono_tz::UTC, NaiveTime::MIN, 7)?;
        let start = calendar.bounds[7];
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [start-2])?;
        db.execute("INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES(2,'Wizard','Legion',1,1,CURRENT_TIMESTAMP,?1,'{}','[]'),
                  (3,'Scout','Legion',1,1,CURRENT_TIMESTAMP,?1,'{}','[]')", [start-2])?;
        let session = "a".repeat(32);
        let merchant = "b".repeat(32);
        let event = |offset: i64, amount: i64| json!({"id":Uuid::new_v4(),"at":start+offset,
            "session":session,"amount":amount,"from_at":start-1});
        let blade_first = event(-1, -100);
        let blade_second = event(2, -250);
        let wizard = event(1, 100);
        let scout = event(2, 250);
        let mut publish = |name: &str, account: i64, offset: i64, wallet: i64, events: Value| -> Result<()> {
            let at = start + offset;
            let mut payload = json!({"version":1,"server":"Legion","name":name,"level":114,"at":at,
                "game_account_id":account,"game_session":session,"game_locale":22,"gold":wallet,
                "gold_merchant":merchant,"stall_sale_observation":name=="Blade","gold_exchange_events":events});
            if name == "Blade" && offset == 10 {
                payload["stall_sale_events"] = json!([{"id":Uuid::new_v4(),"at":start+4,
                    "sale_session":session,"balance_from_at":start-1,"stall_sale":{
                        "slot":2,"buyer":"Native buyer","listing":{"model":731,"quantity":1,"total_gold":40}
                    }}]);
            }
            assert!(save(db, "test".into(), serde_json::from_value(payload).unwrap(), at)?);
            Ok(())
        };
        for (name, account) in [("Blade",17),("Wizard",18),("Scout",19)] {
            publish(name, account, -1, 1000, json!([]))?;
        }
        publish("Blade", 17, 10, 690, json!([]))?;
        publish("Wizard", 18, 10, 1100, json!([wizard]))?;
        publish("Scout", 19, 10, 1000, json!([]))?;
        publish("Blade", 17, 20, 690, json!([blade_first.clone(), blade_second]))?;
        publish("Scout", 19, 20, 1000, json!([scout]))?;
        publish("Blade", 17, 30, 690, json!([blade_first]))?;

        let today = |db: &Connection, viewer, character| for_day(db, viewer, calendar.dates[7], chrono_tz::UTC,
            (start, now.timestamp()+1), now.timestamp(), character);
        let fleet = today(db, 1, None)?;
        assert_eq!(fleet["change"], -210);
        assert_eq!(fleet["components"], json!({"picked_up":0,"stall_sales":40,"exchange":0,
            "town_sales":0,"town_spend":-250,"other":0}));
        for (id, exchange, town_spend, total) in [(1,-350,0,-310),(2,100,0,100),(3,250,-250,0)] {
            let item = today(db, 1, Some(id))?;
            assert_eq!(item["change"], total);
            assert_eq!(item["components"]["exchange"], exchange);
            assert_eq!(item["components"]["town_spend"], town_spend);
            let scope = Scope { character: Some(id), ..Scope::default() };
            assert_eq!(summarize(db,1,scope,&calendar,now.timestamp(),Basis::Selected)?["days"][6]["components"], item["components"]);
        }
        assert_eq!(today(db, 2, None)?["components"]["exchange"], -350);
        db.execute("INSERT INTO gold_preferences(player,revision,aggregation,excluded,components)
            VALUES(1,1,'summed','[]','{\"exchange\":false}')", [])?;
        assert_eq!(today(db, 1, Some(1))?["change"], 40);
        assert_eq!(today(db, 1, Some(2))?["change"], 0);
        assert_eq!(today(db, 1, Some(3))?["change"], -250);
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2 AND character_id=1", [])?;
        assert_eq!(today(db, 2, None)?["components"], Value::Null);
        Ok(())
    }).await.unwrap();
}

#[test]
fn shifted_days_follow_dst_gaps_and_the_first_repeated_hour() {
    let zone: Tz = "America/New_York".parse().unwrap();
    let time = NaiveTime::from_hms_opt(2, 30, 0).unwrap();
    let now = "2026-03-08T07:00:00Z".parse().unwrap();
    let cal = Calendar::new(now, zone, time, 7).unwrap();
    assert_eq!(cal.bounds[7], now.timestamp());
    assert_eq!(cal.dates[7].to_string(), "2026-03-08");
    let now = "2026-11-01T06:10:00Z".parse().unwrap();
    let cal = Calendar::new(now, zone, NaiveTime::from_hms_opt(1, 30, 0).unwrap(), 7).unwrap();
    assert_eq!(cal.dates[7].to_string(), "2026-11-01");
    assert_eq!(now.timestamp() - cal.bounds[7], 40 * 60);
}

#[tokio::test]
async fn open_gold_views_track_reports_and_private_scope_changes() {
    use crate::auth;
    use chrono::Timelike;
    use futures_util::{SinkExt, StreamExt};
    use std::time::Duration;
    use tokio::net::{TcpListener, TcpStream};
    use tokio_tungstenite::{
        MaybeTlsStream, WebSocketStream, connect_async,
        tungstenite::{Message, client::IntoClientRequest},
    };

    type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
    async fn frames(socket: &mut Socket, count: usize) -> Vec<Value> {
        tokio::time::timeout(Duration::from_secs(3), async {
            let mut found = Vec::new();
            while found.len() < count {
                let message = socket.next().await.expect("Gold views socket closed").unwrap();
                if let Message::Text(text) = message {
                    let frame: Value = serde_json::from_str(text.as_str()).unwrap();
                    if frame["type"] == "view" {
                        assert!(matches!(frame["view"]["topic"].as_str(), Some("gold_history" | "gold_today" | "gold_preferences")));
                        found.push(frame);
                    }
                }
            }
            found
        }).await.unwrap()
    }

    fn projection<'a>(frames: &'a [Value], view: &Value) -> &'a Value {
        &frames.iter().find(|frame| &frame["view"] == view).expect("scoped gold frame")["data"]
    }

    let (_tmp, app, friend) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let now = Utc::now();
    let at = now.timestamp() - 10;
    let start = (now - chrono::Duration::hours(4)).format("%H:%M").to_string();
    let timezone = if matches!(now.hour(), 0 | 23) { "America/Los_Angeles" } else { "UTC" };
    let group = Uuid::new_v4();
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        db.execute("INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
                    VALUES(2,'Private','Legion',1,1,CURRENT_TIMESTAMP,?1,'{}','[]')", [at])?;
        db.execute("INSERT INTO roster_organization VALUES(2,1,?1)", [json!({
            "revision": 1, "order": [], "groups": [{"id": group, "name": "Party", "members": [1], "collapsed": false}]
        }).to_string()])?;
        sample(db, 1, None, at - 86400, 1000)?;
        sample(db, 2, None, at - 86400, 8000)?;
        sample(db, 2, None, at, 9000)?;
        Ok(())
    }).await.unwrap();

    let api = router(app.clone());
    let publish = async |at: i64, balance: i64| {
        let report = json!({"version":1,"at":at,"server":"Legion","name":"Blade","level":114,"gold":balance});
        let reply = api.clone().oneshot(Request::post("/v1/report")
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(report.to_string())).unwrap()).await.unwrap();
        assert_eq!(reply.status(), 204);
    };
    let read = async |path: String| {
        let response = api.clone().oneshot(Request::get(path)
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 100_000).await.unwrap()).unwrap()
    };
    let history = |scope: &str| format!("/api/history/gold?timezone=UTC&days=7&basis=selected&start={start}{scope}");
    let today = |scope: &str| format!("/api/history/gold/today?timezone={timezone}{scope}");
    let save = async |path: &str, settings: Value| {
        let response = api.clone().oneshot(Request::put(path)
            .header("origin", &*app.origin)
            .header("cookie", format!("sroster_session={friend}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(settings.to_string())).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
    };
    publish(at, 1000).await;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
    request.headers_mut().insert("origin", app.origin.parse().unwrap());
    request.headers_mut().insert("cookie", format!("sroster_session={friend}").parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    let roster: Value = serde_json::from_str(socket.next().await.unwrap().unwrap().to_text().unwrap()).unwrap();
    assert!(roster["view_topics"].as_array().unwrap().contains(&json!("gold_history")));
    assert!(roster["view_topics"].as_array().unwrap().contains(&json!("gold_today")));
    assert!(roster["view_topics"].as_array().unwrap().contains(&json!("gold_preferences")));

    let scope = |character: Option<i64>, group: Option<Uuid>| json!({"topic":"gold_history","filter":{
        "timezone":"UTC","days":7,"start":start,"basis":"selected","character":character,"group":group,
    }});
    let fleet = scope(None, None);
    let blade = scope(Some(1), None);
    let party = scope(None, Some(group));
    let private = scope(Some(2), None);
    let today_view = |character: Option<i64>| json!({"topic":"gold_today","character":character,"timezone":timezone});
    let fleet_today = today_view(None);
    let blade_today = today_view(Some(1));
    let private_today = today_view(Some(2));
    let settings = json!({"topic":"gold_preferences"});
    socket.send(Message::Text(json!({"type":"subscribe","views":[
        fleet,blade,party,private,fleet_today,blade_today,private_today,settings
    ]}).to_string().into())).await.unwrap();
    let initial = frames(&mut socket, 8).await;
    assert_eq!(projection(&initial, &fleet), &read(history("")).await);
    assert_eq!(projection(&initial, &fleet)["summary"]["today"], 0);
    assert_eq!(projection(&initial, &fleet)["characters"].as_array().unwrap().len(), 1);
    assert!(projection(&initial, &private).is_null());
    assert_eq!(projection(&initial, &fleet_today), &read(today("")).await);
    assert_eq!(projection(&initial, &blade_today)["change"], 0);
    assert!(projection(&initial, &private_today).is_null());
    assert_eq!(projection(&initial, &settings), &read("/api/preferences/gold".into()).await);

    publish(at + 1, 1075).await;
    let changed = frames(&mut socket, 5).await;
    assert_eq!(projection(&changed, &fleet)["summary"]["today"], 75);
    assert_eq!(projection(&changed, &blade), &read(history("&character=1")).await);
    assert_eq!(projection(&changed, &party), &read(history(&format!("&group={group}"))).await);
    assert_eq!(projection(&changed, &blade_today), &read(today("&character=1")).await);
    assert_eq!(projection(&changed, &fleet_today)["change"], 75);

    save("/api/preferences/gold", json!({"revision":0,"aggregation":"summed","excluded":[1]})).await;
    let excluded = frames(&mut socket, 4).await;
    assert_eq!(projection(&excluded, &fleet)["characters"], json!([]));
    assert_eq!(projection(&excluded, &party)["characters"], json!([]));
    assert!(projection(&excluded, &fleet_today)["change"].is_null());
    assert_eq!(projection(&excluded, &settings)["excluded"], json!([1]));
    assert_eq!(read(history("&character=1")).await["summary"]["today"], 75);
    assert_eq!(read(today("&character=1")).await["change"], 75);
    save("/api/roster/organization", json!({"revision":1,"order":[],"groups":[]})).await;
    assert!(projection(&frames(&mut socket, 1).await, &party).is_null());

    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    let revoked = frames(&mut socket, 8).await;
    assert!(projection(&revoked, &blade).is_null());
    assert_eq!(projection(&revoked, &fleet)["characters"], json!([]));
    assert!(projection(&revoked, &blade_today).is_null());
    assert_eq!(projection(&revoked, &settings)["characters"], json!([]));
    assert_eq!(projection(&revoked, &settings)["excluded"], json!([]));
    server.abort();
}

#[tokio::test]
async fn bucketed_balances_have_scoped_day_totals_and_distinguish_missing_days() {
    let (_tmp, app, friend) = fixture().await;
    let group = Uuid::new_v4();
    app.db(move |db| {
        let now: DateTime<Utc> = "2026-11-30T12:00:00Z".parse().unwrap();
        let cal = Calendar::new(now, chrono_tz::UTC, NaiveTime::MIN, 7)?;
        let at = cal.bounds[7];
        for (offset, balance) in [
            (-31 * 86400, 300),
            (-3 * 86400, 100),
            (-3 * 86400 + 30, 999),
            (-3 * 86400 + 300, 90),
            (-86400, 75),
            (-86400 + 300, 85),
            (0, 80),
            (300, 85),
        ] {
            sample(db, 1, None, at + offset, balance)?;
        }
        let day = summarize(db, 2, Scope::default(), &cal, now.timestamp(), Basis::Carried)?;
        let row = &day["characters"][0];
        assert_eq!(row["days"][3]["change"], -10); // opening observed inside day
        assert_eq!(row["days"][3]["samples"], 2);
        assert_eq!(row["days"][4]["change"], Value::Null);
        assert_eq!(row["summary"]["yesterday"], 10);
        assert_eq!(row["summary"]["today"], 0);
        assert_eq!(day["summary"]["average_per_day"], 0.0);
        assert_eq!(row["days"][5]["partial_baseline"], true);
        assert_eq!(row["days"][6]["partial_baseline"], false);
        assert_eq!(row["summary"]["total"], 0);
        prune(db, now.timestamp())?;
        assert_eq!(
            db.query_row("SELECT count(*) FROM gold_samples", [], |r| r
                .get::<_, i64>(0))?,
            6
        );
        let org = json!({"groups":[{"id":group,"members":[1]}]});
        db.execute(
            "INSERT INTO roster_organization VALUES(2,1,?1)",
            [org.to_string()],
        )?;
        assert_eq!(
            summarize(db, 2, Scope { group: Some(group), character: None }, &cal, now.timestamp(), Basis::Carried)?["characters"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert!(summarize(db, 1, Scope { group: Some(group), character: None }, &cal, now.timestamp(), Basis::Carried).is_err());
        db.execute_batch(
            "INSERT INTO sroster_gameaccount(id,server,number,owner_id) VALUES(3,'Legion',7,1);
                          UPDATE sroster_character SET account_id=3 WHERE id=1;",
        )?;
        let reassigned = summarize(db, 2, Scope::default(), &cal, now.timestamp(), Basis::Carried)?;
        assert_eq!(reassigned["characters"][0]["summary"]["today"], Value::Null);
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        assert!(
            summarize(db, 2, Scope { group: Some(group), character: None }, &cal, now.timestamp(), Basis::Carried)?["characters"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        Ok(())
    })
    .await
    .unwrap();
    let api = router(app);
    for (url, signed, status) in [
        ("/api/history/gold?timezone=UTC", false, 401),
        ("/api/history/gold?timezone=UTC&days=2", true, 400),
        ("/api/history/gold?timezone=UTC&start=24:00", true, 400),
        ("/api/history/gold?timezone=Bad", true, 400),
        (
            "/api/history/gold?timezone=UTC&days=14&start=09:15",
            true,
            200,
        ),
    ] {
        let mut req = Request::get(url);
        if signed {
            req = req.header("cookie", format!("sroster_session={friend}"));
        }
        let reply = api
            .clone()
            .oneshot(req.body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(reply.status(), status);
        if status == 200 {
            let body: Value =
                serde_json::from_slice(&to_bytes(reply.into_body(), 20000).await.unwrap()).unwrap();
            assert_eq!(body["days"].as_array().unwrap().len(), 14);
        }
    }
}

#[tokio::test]
async fn upgrades_sample_only_known_balances_and_survive_repeated_imports() {
    let (_tmp, app, _) = fixture().await;
    app.db(|db| {
        db.execute_batch(
            "INSERT INTO character_events(character,event_key,at,kind,amount) VALUES
            (1,'a',1200,'gold',100),(1,'b',1250,'gold',90),(1,'c',1580,'gold',105);
            INSERT INTO progress_intervals(character,at,level,gold_change) VALUES
            (1,1320,2,0),(1,1500,2,0),(1,1800,2,0),(1,2100,2,NULL);",
        )?;
        for _ in 0..2 {
            backfill(db, 2200)?;
        }
        let actual = db
            .prepare("SELECT at,balance FROM gold_samples ORDER BY at")?
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        assert_eq!(actual, vec![(1200, 100), (1500, 90), (1800, 105)]);
        Ok(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn confirmed_deposits_correct_only_wallet_changes_between_the_actual_samples() {
    use crate::telemetry::Previous;
    let (_tmp, app, _) = fixture().await;
    app.db(|db| {
        let now: DateTime<Utc> = "2026-11-30T12:00:00Z".parse().unwrap();
        let calendar = Calendar::new(now, chrono_tz::UTC, NaiveTime::MIN, 7)?;
        let midnight = calendar.bounds[7];
        db.execute_batch("INSERT INTO sroster_gameaccount(id,server,number,owner_id) VALUES(3,'Legion',7,1);
            UPDATE sroster_character SET account_id=3 WHERE id=1;")?;
        let old=Previous{at:midnight-20,account:Some(3),gold:Some(700),bank_gold:Some(500),..Default::default()};
        let values=json!({"gold":580,"bank_gold":600});
        let amount=json!({"from_at":old.at,"amount":100});
        sample(db,1,old.account,old.at,700)?;
        for wrong in [json!({"from_at":old.at,"amount":120}),json!({"from_at":old.at-1,"amount":100})] {
            confirm_deposit(db,1,midnight,&old,&values,&wrong)?;
        }
        for bad in [json!({"gold":700,"bank_gold":600}),json!({"gold":580}),json!({"gold":580,"bank_gold":599})] {
            confirm_deposit(db,1,midnight,&old,&bad,&amount)?;
        }
        confirm_deposit(db,1,midnight+100,&old,&values,&amount)?;
        let count=||db.query_row("SELECT count(*) FROM character_events WHERE kind='storage_deposit'",[],|r|r.get::<_,i64>(0));
        assert_eq!(count()?,0);
        for _ in 0..2 {confirm_deposit(db,1,midnight,&old,&values,&amount)?;}
        assert_eq!(count()?,1);
        sample(db,1,old.account,midnight,580)?;
        // A later deposit falls beyond the last sampled closing balance.
        db.execute("INSERT INTO character_events(character,account,at,kind,amount,event_key) VALUES(1,3,?1,'storage_deposit',250,'later')",[midnight+20])?;
        for (basis, expected) in [(Basis::Carried,-120),(Basis::Adjusted,-20)] {
            let result=summarize(db,2,Scope::default(),&calendar,now.timestamp(),basis)?;
            assert_eq!(result["summary"]["today"],expected);
            assert_eq!(result["characters"][0]["days"][6]["confirmed_deposits"],100);
        }
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn storage_acknowledgements_adjust_both_directions_and_preserve_other_wallet_changes() {
    let (_tmp, app, _) = fixture().await;
    app.db(|db| {
        let now: DateTime<Utc> = "2026-11-30T12:00:00Z".parse().unwrap();
        let calendar = Calendar::new(now, chrono_tz::UTC, NaiveTime::MIN, 7)?;
        let midnight = calendar.bounds[7];
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [midnight - 12])?;
        let session = "a".repeat(32);
        let merchant = "b".repeat(32);
        let mut publish = |offset, wallet, bank, guild: &str, game: &str, evidence| {
            let at = midnight + offset;
            let mut report = json!({"version":1,"server":"Legion","name":"Blade","at":at,"level":100,
                "game_session":game,"game_account_id":17,"gold":wallet,"bank_gold":bank,"guild":guild,"gold_merchant":merchant});
            if let Some(evidence) = evidence {
                report["storage_movement"] = evidence;
            }
            if offset == 55 {
                report["storage_deposit"] = json!({"from_at":midnight - 10,"amount":100});
            }
            crate::telemetry::save(db, "test".into(), serde_json::from_value(report).unwrap(), at)
        };
        let candidate = |from, kind: &str, guild_change: Option<i64>| {
            json!({"from_at":midnight + from,"kinds":[kind],"guild_change":guild_change})
        };
        let guild = "Same guild";
        assert!(publish(-10, 1000, 500, guild, &session, None)?);
        assert!(publish(55, 870, 600, guild, &session, Some(candidate(-10, "storage_deposit", None)))?);
        assert!(publish(120, 980, 550, guild, &session, Some(candidate(55, "storage_withdrawal", None)))?);
        assert!(publish(185, 910, 550, guild, &session, Some(candidate(120, "guild_storage_deposit", Some(70))))?);
        assert!(publish(250, 935, 550, guild, &session, Some(candidate(185, "guild_storage_withdrawal", Some(-25))))?);
        assert!(publish(315, 960, 550, guild, &session, Some(candidate(250, "guild_storage_deposit", Some(40))))?);
        assert!(!publish(315, 960, 550, guild, &session, Some(candidate(250, "guild_storage_deposit", Some(40))))?);

        for (basis, expected) in [(Basis::Carried, -40), (Basis::Adjusted, 55), (Basis::Selected, 55)] {
            let result = summarize(db, 2, Scope::default(), &calendar, now.timestamp(), basis)?;
            assert_eq!(result["summary"]["today"], expected);
            let day = &result["characters"][0]["days"][6];
            assert_eq!(day["confirmed_deposits"], 100);
            assert_eq!(day["storage_adjustment"], 95);
            if matches!(basis, Basis::Selected) {
                assert_eq!(day["components"], json!({"picked_up":0,"stall_sales":0,"exchange":0,"town_sales":60,"town_spend":-30,"other":25}));
            }
        }

        let before = Previous{at:midnight+315,account:Some(1),gold:Some(960),bank_gold:Some(550),guild:Some(guild.into()),..Default::default()};
        let after = json!({"gold":1000,"bank_gold":550,"guild":"Different guild"});
        assert!(!confirm_storage_movement(db, 1, midnight+380, &before, &after, &candidate(315,"guild_storage_withdrawal",Some(-40)))?);
        let multiple = json!({"from_at":midnight+315,"kinds":["storage_deposit","storage_withdrawal"]});
        assert!(!confirm_storage_movement(db, 1, midnight+380, &before, &after, &multiple)?);
        let receipts = db.prepare("SELECT kind,amount FROM character_events WHERE kind LIKE '%storage%' ORDER BY at")?
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        assert_eq!(receipts, vec![("storage_deposit".to_owned(),100),("storage_withdrawal".to_owned(),50),
            ("guild_storage_deposit".to_owned(),70),("guild_storage_withdrawal".to_owned(),25)]);
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn exact_storage_transfers_reconcile_several_moves_and_deduplicate_the_phbot_log() {
    let (_tmp, app, _) = fixture().await;
    app.db(|db| {
        let now: DateTime<Utc> = "2026-12-02T12:00:00Z".parse().unwrap();
        let calendar = Calendar::new(now, chrono_tz::UTC, NaiveTime::MIN, 7)?;
        let start = calendar.bounds[7];
        let session = "a".repeat(32);
        let retired = "b".repeat(32);
        let merchant = "c".repeat(32);
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [start-11])?;
        let transfer = |from: i64, offset: i64, movement: &str, amount: i64, session: &str| json!({
            "id":Uuid::new_v4(),"at":start+offset,"session":session,"from_at":start+from,
            "movement":movement,"amount":amount
        });
        let mut publish = |offset: i64, wallet: i64, bank: i64, guild: &str, transfers: Value| {
            let at = start + offset;
            let mut report = json!({"version":1,"server":"Legion","name":"Blade","at":at,"level":114,
                "game_session":session,"game_account_id":17,"game_locale":22,"gold":wallet,"bank_gold":bank,
                "guild":guild,"gold_merchant":merchant});
            if !transfers.is_null() {
                report["storage_transfer_events"] = transfers;
            }
            if offset == 55 {
                report["storage_deposit"] = json!({"from_at":start-10,"amount":100});
                report["storage_movement"] = json!({"from_at":start-10,"kinds":["storage_deposit",
                    "storage_withdrawal","guild_storage_deposit","guild_storage_withdrawal"],"guild_change":900});
            }
            crate::telemetry::save(db, "test".into(), serde_json::from_value(report).unwrap(), at)
        };
        assert!(publish(-10,1000,500,"Same guild",Value::Null)?);
        let first = transfer(-10, 10, "storage_deposit", 100, &session);
        let operations = json!([
            first.clone(), first.clone(),
            transfer(10, 12, "storage_withdrawal", 35, &session),
            transfer(10, 16, "guild_storage_deposit", 80, &session),
            transfer(10, 30, "guild_storage_withdrawal", 20, &session),
            transfer(-10, 8, "guild_storage_deposit", 500, &retired),
        ]);
        assert!(publish(55,930,565,"Same guild",operations.clone())?);
        assert!(!publish(55,930,565,"Same guild",operations)?);
        assert!(publish(70,930,565,"Same guild",json!([first]))?);
        assert!(publish(75,930,565,"Same guild",json!([transfer(70,72,"storage_deposit",500,&session)]))?);
        assert!(publish(80,930,565,"New guild",json!([transfer(75,77,"guild_storage_withdrawal",90,&session)]))?);

        let items = db.prepare("SELECT kind,amount,at,wallet_since FROM character_events
            WHERE kind IN ('storage_deposit','storage_withdrawal','guild_storage_deposit','guild_storage_withdrawal') ORDER BY id")?
            .query_map([], |row| Ok((row.get::<_,String>(0)?,row.get::<_,i64>(1)?,row.get::<_,i64>(2)?,row.get::<_,i64>(3)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        assert_eq!(items,[("storage_deposit".to_owned(),100,start+55,start-10),
            ("storage_withdrawal".to_owned(),35,start+55,start-10),("guild_storage_deposit".to_owned(),80,start+55,start-10),
            ("guild_storage_withdrawal".to_owned(),20,start+55,start-10)]);
        assert_eq!(summarize(db,2,Scope::default(),&calendar,now.timestamp(),Basis::Carried)?["summary"]["today"], -70);
        let selected = summarize(db,2,Scope::default(),&calendar,now.timestamp(),Basis::Selected)?;
        assert_eq!(selected["summary"]["today"], 55);
        assert_eq!(selected["characters"][0]["days"][6]["storage_adjustment"], 125);
        assert_eq!(selected["days"][6]["components"]["town_sales"], 55);
        assert_eq!(selected["days"][6]["components"]["other"], 0);
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn mixed_storage_evidence_keeps_qualified_receipts_without_inventing_merchant_activity() {
    let (_tmp, app, _) = fixture().await;
    app.db(|db| {
        let now: DateTime<Utc> = "2026-12-02T12:00:00Z".parse().unwrap();
        let calendar = Calendar::new(now, chrono_tz::UTC, NaiveTime::MIN, 7)?;
        let start = calendar.bounds[7];
        let session = "a".repeat(32);
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [start - 11])?;
        let movement = |from: i64, name: &str, amount: i64| json!({
            "id":Uuid::new_v4(),"at":start+from+1,"session":session,"from_at":start+from,
            "movement":name,"amount":amount
        });
        let publish = |db: &mut rusqlite::Connection, offset: i64, wallet: i64, bank: i64, guild: &str, evidence: Value| {
            let at = start + offset;
            let mut report = json!({"version":1,"server":"Legion","name":"Blade","at":at,"level":114,
                "game_session":session,"game_account_id":17,"game_locale":22,"gold":wallet,"bank_gold":bank,
                "guild":guild,"gold_merchant":"c".repeat(32)});
            report.as_object_mut().unwrap().extend(evidence.as_object().unwrap().clone());
            crate::telemetry::save(db, "test".into(), serde_json::from_value(report).unwrap(), at)
        };
        assert!(publish(db, -10, 1000, 500, "Old guild", json!({}))?);

        // The personal bank corroborates the deposit despite a changed guild.
        // Neither the legacy log nor its direction marker may count it again.
        let first = json!({"storage_transfer_events":[movement(-10,"storage_deposit",100),
            movement(-10,"guild_storage_withdrawal",70)],
            "storage_deposit":{"from_at":start-10,"amount":100},
            "storage_movement":{"from_at":start-10,"kinds":["storage_deposit"]}});
        assert!(publish(db, 55, 970, 600, "New guild", first.clone())?);
        assert!(!publish(db, 55, 970, 600, "New guild", first)?);

        // The guild deposit has its own exact amount. The bank delta cannot
        // corroborate the reported personal withdrawal in the same interval.
        assert!(publish(db, 115, 910, 580, "New guild", json!({"storage_transfer_events":[
            movement(55,"storage_withdrawal",70),movement(55,"guild_storage_deposit",80)]}))?);

        // An otherwise unaccounted-for bank change leaves the interval open
        // even when the only reported move is a verified guild withdrawal.
        assert!(publish(db, 175, 950, 600, "New guild", json!({"storage_transfer_events":[
            movement(115,"guild_storage_withdrawal",20)]}))?);

        let events = db.prepare("SELECT kind,amount,at FROM character_events WHERE character=1
            AND kind IN ('storage_deposit','storage_withdrawal','guild_storage_deposit','guild_storage_withdrawal')
            ORDER BY at,id")?.query_map([], |row| Ok((row.get::<_,String>(0)?,row.get::<_,i64>(1)?,row.get::<_,i64>(2)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        assert_eq!(events, [("storage_deposit".to_owned(),100,start+55),
            ("guild_storage_deposit".to_owned(),80,start+115),("guild_storage_withdrawal".to_owned(),20,start+175)]);
        assert!(!db.prepare("SELECT 1 FROM gold_town_estimates WHERE character=1")?.exists([])?);
        let selected = summarize(db, 2, Scope::default(), &calendar, now.timestamp(), Basis::Selected)?;
        assert_eq!(selected["summary"]["today"], 110);
        assert_eq!(selected["characters"][0]["days"][6]["storage_adjustment"], 160);
        assert_eq!(selected["days"][6]["components"]["other"], 110);
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn late_storage_receipts_correct_the_original_wallet_and_merchant_interval() {
    let (_tmp, app, _) = fixture().await;
    app.db(|db| {
        let now: DateTime<Utc> = "2026-12-02T12:00:00Z".parse().unwrap();
        let calendar = Calendar::new(now, chrono_tz::UTC, NaiveTime::MIN, 7)?;
        let start = calendar.bounds[7];
        let session = "a".repeat(32);
        let next_session = "b".repeat(32);
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [start - 11])?;
        let publish = |db: &mut rusqlite::Connection, offset: i64, wallet: i64, bank: i64, login: &str, evidence: Value| {
            let at = start + offset;
            let mut report = json!({"version":1,"server":"Legion","name":"Blade","at":at,"level":114,
                "game_session":login,"game_account_id":17,"game_locale":22,"gold":wallet,"bank_gold":bank,
                "guild":"Native guild","gold_merchant":"c".repeat(32),"stall_sale_observation":true});
            report.as_object_mut().unwrap().extend(evidence.as_object().unwrap().clone());
            crate::telemetry::save(db, "test".into(), serde_json::from_value(report).unwrap(), at)
        };
        let estimate = |db: &rusqlite::Connection, offset: i64| db.query_row("SELECT change FROM gold_town_estimates WHERE character=1 AND at=?1",
            [start+offset], |row| row.get::<_,i64>(0));
        let receipt = |anchor: i64, observed: i64, movement: &str, amount: i64| json!({"id":Uuid::new_v4(),"from_at":start+anchor,
            "at":start+observed,"session":session,"movement":movement,"amount":amount});

        assert!(publish(db, -10, 1000, 500, &session, json!({}))?);
        assert!(publish(db, 10, 830, 600, &session, json!({"storage_deposit":{"from_at":start-10,"amount":100}}))?);
        assert_eq!(estimate(db, 10)?, -70);

        // The bank already corroborates the log's net personal deposit. A
        // partial late batch preserves that established merchant estimate.
        let first_exact = receipt(-10,-10,"storage_deposit",60);
        assert!(publish(db, 25, 830, 600, &session, json!({"storage_transfer_events":[first_exact.clone()]}))?);
        assert_eq!(estimate(db, 10)?, -70);

        // The complete exact set replaces the legacy net and corrects the guild side.
        let evidence = json!({"storage_transfer_events":[first_exact,receipt(-10,-10,"storage_deposit",40),
            receipt(-10,10,"guild_storage_deposit",70)]});
        assert!(publish(db, 30, 845, 600, &session, evidence.clone())?);
        assert_eq!(estimate(db, 10)?, 0);
        assert_eq!(estimate(db, 30)?, 15);
        let residual: String = db.query_row("SELECT town_residual FROM gold_stall_windows WHERE character=1 AND at=?1",
            [start+10], |row| row.get(0))?;
        assert_eq!(residual, "0");
        assert!(publish(db, 50, 850, 600, &session, evidence)?);

        // A receipt from a retired login cannot add another transfer.
        assert!(publish(db, 70, 850, 600, &next_session, json!({"storage_transfer_events":[
            receipt(-10,0,"guild_storage_deposit",70)]}))?);
        let rows = db.prepare("SELECT kind,amount,at,wallet_since,event_key FROM character_events
            WHERE character=1 AND kind IN ('storage_deposit','guild_storage_deposit') ORDER BY id")?
            .query_map([], |row| Ok((row.get::<_,String>(0)?,row.get::<_,i64>(1)?,row.get::<_,i64>(2)?,
                row.get::<_,i64>(3)?,row.get::<_,String>(4)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        assert_eq!(rows.len(), 3);
        assert_eq!((&*rows[0].0, rows[0].1), ("storage_deposit", 60));
        assert_eq!((&*rows[1].0, rows[1].1), ("storage_deposit", 40));
        assert_eq!((&*rows[2].0, rows[2].1), ("guild_storage_deposit", 70));
        assert!(rows.iter().all(|(_,_,at,from,key)| (*at,*from) == (start+10,start-10) && key.starts_with("storage:")));
        let selected = summarize(db, 2, Scope::default(), &calendar, now.timestamp(), Basis::Selected)?;
        assert_eq!(selected["summary"]["today"], 20);
        assert_eq!(selected["days"][6]["components"]["town_sales"], 20);
        assert_eq!(selected["days"][6]["components"]["town_spend"], 0);
        let later = start + 50 + 86400 + crate::telemetry::REPORT_CLOCK_SKEW + 1;
        prune(db, later)?;
        assert!(!db.prepare("SELECT 1 FROM gold_storage_windows")?.exists([])?);
        assert!(db.prepare("SELECT 1 FROM character_events WHERE kind='guild_storage_deposit'")?.exists([])?);
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn personal_storage_receipts_reconcile_across_separate_report_uploads() {
    let (_tmp, app, _) = fixture().await;
    let now: DateTime<Utc> = "2026-12-02T12:00:00Z".parse().unwrap();
    let start = Calendar::new(now, chrono_tz::UTC, NaiveTime::MIN, 7).unwrap().bounds[7];
    let report = move |offset: i64, gold: i64, bank: i64, transfers: Value| {
        let mut value = json!({"version":1,"server":"Legion","name":"Blade","at":start+offset,"level":114,
            "game_session":"a".repeat(32),"game_account_id":17,"game_locale":22,"gold":gold,"bank_gold":bank,
            "guild":"Native guild","gold_merchant":"c".repeat(32)});
        if !transfers.is_null() {
            value["storage_transfer_events"] = transfers;
        }
        serde_json::from_value::<crate::telemetry::Report>(value).unwrap()
    };
    let transfer = move |from: i64, movement: &str, amount: i64| json!({
        "id":Uuid::new_v4(),"at":start+from+1,"from_at":start+from,"session":"a".repeat(32),
        "movement":movement,"amount":amount
    });
    let first = transfer(-10, "storage_deposit", 100);
    let early = first.clone();
    app.db(move |db| {
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [start - 11])?;
        assert!(crate::telemetry::save(db, "test".into(), report(-10,1000,500,Value::Null), start-10)?);
        let initial = json!([early,transfer(-10,"guild_storage_deposit",30)]);
        assert!(crate::telemetry::save(db, "test".into(), report(10,890,580,initial), start+10)?);
        let staged: i64 = db.query_row("SELECT signed_gold FROM gold_pending_personal_transfers WHERE character=1 AND window_at=?1",
            [start+10], |row| row.get(0))?;
        assert_eq!(staged, 100);
        assert!(!db.prepare("SELECT 1 FROM character_events WHERE character=1 AND kind='storage_deposit'")?.exists([])?);
        assert!(db.prepare("SELECT 1 FROM character_events WHERE character=1 AND kind='guild_storage_deposit' AND amount=30")?.exists([])?);
        assert!(!db.prepare("SELECT 1 FROM gold_town_estimates WHERE character=1 AND at=?1")?.exists([start+10])?);
        Ok(())
    }).await.unwrap();

    // A new database connection still sees the pending receipt. A conflicting
    // replay cannot change its value, store kind or wallet interval.
    app.db(move |db| {
        let mut conflicting = first;
        conflicting["amount"] = json!(800);
        conflicting["movement"] = json!("guild_storage_deposit");
        conflicting["at"] = json!(start+11);
        conflicting["from_at"] = json!(start+10);
        let later = json!([conflicting,transfer(-10,"storage_deposit",20),transfer(-10,"storage_withdrawal",40)]);
        assert!(crate::telemetry::save(db, "test".into(), report(30,905,580,later.clone()), start+30)?);
        assert!(!db.prepare("SELECT 1 FROM gold_pending_personal_transfers WHERE character=1")?.exists([])?);
        assert!(crate::telemetry::save(db, "test".into(), report(40,905,580,later), start+40)?);
        let received = db.prepare("SELECT kind,amount,at FROM character_events WHERE character=1
            AND kind IN ('storage_deposit','storage_withdrawal','guild_storage_deposit') ORDER BY kind,amount")?
            .query_map([], |row| Ok((row.get::<_,String>(0)?,row.get::<_,i64>(1)?,row.get::<_,i64>(2)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        assert_eq!(received, [("guild_storage_deposit".to_owned(),30,start+10),
            ("storage_deposit".to_owned(),20,start+10),("storage_deposit".to_owned(),100,start+10),
            ("storage_withdrawal".to_owned(),40,start+10)]);
        let calendar = Calendar::new(now, chrono_tz::UTC, NaiveTime::MIN, 7)?;
        let selected = summarize(db, 2, Scope::default(), &calendar, now.timestamp(), Basis::Selected)?;
        assert_eq!(selected["summary"]["today"], 15);
        assert_eq!(selected["days"][6]["components"]["town_sales"], 15);
        assert_eq!(selected["days"][6]["components"]["other"], 0);

        let unconfirmed = json!([transfer(40,"storage_deposit",2)]);
        assert!(crate::telemetry::save(db, "test".into(), report(60,900,585,unconfirmed), start+60)?);
        assert!(db.prepare("SELECT 1 FROM gold_pending_personal_transfers WHERE window_at=?1")?.exists([start+60])?);
        prune(db, start+60+86400+crate::telemetry::REPORT_CLOCK_SKEW+1)?;
        assert!(!db.prepare("SELECT 1 FROM gold_pending_personal_transfers")?.exists([])?);
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn priced_stall_receipts_count_once_in_the_wallet_interval_and_reconcile_town() {
    let (_tmp, app, _) = fixture().await;
    app.db(|db| {
        let now: DateTime<Utc> = "2026-12-01T12:00:00Z".parse().unwrap();
        let calendar = Calendar::new(now, chrono_tz::UTC, NaiveTime::MIN, 7)?;
        let midnight = calendar.bounds[7];
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [midnight - 5])?;
        let session = "a".repeat(32);
        let merchant = "b".repeat(32);
        let sale = |from, offset, game: &str, gold: Option<i64>| json!({
            "id":Uuid::new_v4(),"at":midnight+offset,"sale_session":game,"balance_from_at":midnight+from,
            "stall_sale":{"slot":2,"buyer":"Native buyer",
                "listing":gold.map(|total_gold| json!({"model":731,"name":"Native item","quantity":3,"total_gold":total_gold}))}
        });
        let mut publish = |offset, gold, events: Vec<Value>| {
            let at = midnight + offset;
            let report = json!({"version":1,"server":"Legion","name":"Blade","at":at,"level":114,
                "game_session":session,"game_account_id":17,"gold":gold,"bank_gold":600,
                "gold_merchant":merchant,"stall_sale_observation":true,"stall_sale_events":events});
            crate::telemetry::save(db, "test".into(), serde_json::from_value(report).unwrap(), at)
        };
        let first = sale(-4, -2, &session, Some(101));
        assert!(publish(-4, 1000, vec![])?);
        assert!(publish(15, 1071, vec![first.clone(), first.clone()])?);
        assert!(!publish(15, 1071, vec![first.clone()])?);
        assert!(publish(35, 1141, vec![first, sale(15, 19, &session, None)])?);
        // The native sample at +44 never reached the backend. Its sale still
        // falls inside the wallet reports the server accepted at +35 and +55.
        // The other delayed receipt belongs to the already closed +15 to +35 window.
        assert!(publish(55, 1331, vec![
            sale(44, 50, &session, Some(201)), sale(15, 20, &session, Some(800)),
        ])?);
        assert_eq!(db.query_row("SELECT count(*) FROM stall_sales", [], |r| r.get::<_, i64>(0))?, 4);
        let credits = db.prepare("SELECT from_at,at,amount FROM gold_stall_credits ORDER BY at")?
            .query_map([], |r| Ok((r.get::<_, i64>(0)? - midnight, r.get::<_, i64>(1)? - midnight,
                r.get::<_, String>(2)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        assert_eq!(credits, vec![(-4, 15, "101".to_owned()), (15, 35, "800".to_owned()), (35, 55, "201".to_owned())]);
        assert!(!db.prepare("SELECT 1 FROM gold_town_estimates WHERE at=?1")?.exists([midnight + 35])?);
        let history = || summarize(db, 2, Scope::default(), &calendar, now.timestamp(), Basis::Selected);
        let breakdown = json!({"picked_up":0,"stall_sales":1102,"exchange":0,"town_sales":0,"town_spend":-41,"other":-730});
        let all = history()?;
        assert_eq!(all["summary"]["today"], 331);
        assert_eq!(all["days"][6]["components"], breakdown);
        assert_eq!(all["days"][5]["components"]["stall_sales"], Value::Null);
        let today = || for_day(db, 2, calendar.dates[7], chrono_tz::UTC, (midnight, now.timestamp()), now.timestamp(), Some(1));
        assert_eq!(today()?["components"], breakdown);
        for (count, expected) in [(false, -771), (true, 331)] {
            db.execute("INSERT INTO gold_preferences(player,revision,aggregation,excluded,components)
                VALUES(2,1,'summed','[]',?1) ON CONFLICT(player) DO UPDATE SET components=excluded.components",
                [json!({"stall_sales":count}).to_string()])?;
            assert_eq!(today()?["change"], expected);
            assert_eq!(history()?["summary"]["today"], expected);
        }
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        assert_eq!(history()?["characters"], json!([]));
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn selected_gold_reconciles_exact_pickups_with_untagged_changes_and_storage() {
    let (_tmp, app, _) = fixture().await;
    app.db(|db| {
        let now: DateTime<Utc> = "2026-11-30T12:00:00Z".parse().unwrap();
        let zone = chrono_tz::UTC;
        let calendar = Calendar::new(now, zone, NaiveTime::MIN, 7)?;
        let midnight = calendar.bounds[7];
        db.execute_batch("INSERT INTO sroster_gameaccount(id,server,number,owner_id) VALUES(3,'Legion',7,1);
            UPDATE sroster_character SET account_id=3 WHERE id=1;")?;
        let prior = Previous { at: midnight+5, account: Some(3), gold: Some(1000), bank_gold: Some(800), ..Default::default() };
        let close = midnight+25;
        let values = json!({"gold":870,"bank_gold":900});
        let exact = json!({"from_at":prior.at,"amount":250});
        sample(db,1,prior.account,midnight-10,1000)?;
        sample(db,1,prior.account,prior.at,1000)?;
        for (at, report, evidence) in [
            (close, &values, json!({"from_at":prior.at-1,"amount":777})),
            (close, &values, json!({"from_at":prior.at,"amount":0})),
            (prior.at+91, &values, exact.clone()),
        ] {
            record_pickup(db,1,at,&prior,report,&evidence)?;
        }
        record_pickup(db,1,close,&prior,&json!({}),&exact)?;
        assert_eq!(db.query_row("SELECT count(*) FROM gold_pickups",[],|r|r.get::<_,i64>(0))?,0);
        record_pickup(db,1,close,&prior,&values,&exact)?;
        record_pickup(db,1,close,&prior,&values,&json!({"from_at":prior.at,"amount":999}))?;
        confirm_deposit(db,1,close,&prior,&values,&json!({"from_at":prior.at,"amount":100}))?;
        db.execute("UPDATE sroster_character SET reported_at=?1,latest=?2 WHERE id=1",
            params![close,json!({"gold":870}).to_string()])?;
        let read = |basis| summarize(db, 2, Scope::default(), &calendar, now.timestamp(), basis);
        let same_sample = read(Basis::Selected)?;
        assert_eq!(same_sample["characters"][0]["days"][6]["samples"],2);
        assert_eq!(same_sample["summary"]["today"],-30);
        db.execute("UPDATE sroster_character SET reported_at=?1,latest=?2 WHERE id=1",
            params![midnight+45,json!({"gold":900}).to_string()])?;
        let selected = read(Basis::Selected)?;
        assert_eq!(selected["summary"]["today"], 0);
        assert_eq!(selected["days"][6]["components"],json!({"picked_up":250,"stall_sales":0,"exchange":0,"town_sales":0,"town_spend":0,"other":-250}));
        assert_eq!(read(Basis::Carried)?["summary"]["today"],0);
        assert_eq!(read(Basis::Adjusted)?["characters"][0]["days"][6]["confirmed_deposits"],0);
        db.execute("INSERT INTO gold_preferences(player,revision,aggregation,excluded,components)
            VALUES(2,1,'summed','[]',?1)", [json!({"picked_up":true,"other":false}).to_string()])?;
        assert_eq!(read(Basis::Selected)?["summary"]["today"],250);
        let today = for_day(db,2,calendar.dates[7],zone,(midnight,now.timestamp()+1),now.timestamp(),Some(1))?;
        assert_eq!(today["change"],250);
        for (picked_up, other, expected) in [(false,true,-250),(false,false,0)] {
            db.execute("UPDATE gold_preferences SET components=?1 WHERE player=2",
                [json!({"picked_up":picked_up,"other":other}).to_string()])?;
            assert_eq!(read(Basis::Selected)?["summary"]["today"],expected);
        }
        db.execute("UPDATE sroster_character SET account_id=NULL WHERE id=1",[])?;
        assert_eq!(read(Basis::Selected)?["summary"]["today"],Value::Null);
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn late_stall_receipts_reconcile_the_closed_wallet_and_merchant_estimate() {
    use crate::{auth, live::Change};

    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let digest = auth::digest(&token);
    let now = Utc::now();
    let at = now.timestamp() - 30;
    let start = (now - chrono::Duration::hours(4)).format("%H:%M").to_string();
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let post = async |path: &str, data: Value| {
        let response = api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(Body::from(data.to_string())).unwrap()).await.unwrap();
        assert_eq!(response.status(), 204);
    };
    let read = async || {
        let uri = format!("/api/history/gold?timezone=UTC&basis=selected&days=7&character=1&start={start}");
        let response = api.clone().oneshot(Request::get(uri)
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        let data: Value = serde_json::from_slice(&to_bytes(response.into_body(), 100_000).await.unwrap()).unwrap();
        data["days"][6]["components"].clone()
    };
    let session = "a".repeat(32);
    let merchant = "b".repeat(32);
    let report = |time, wallet| json!({"version":1,"server":"Legion","name":"Blade","level":114,"at":time,
        "game_account_id":17,"game_session":session,"gold":wallet,"gold_merchant":merchant,"stall_sale_observation":true});
    let sale = |event_at, anchor, price: Option<i64>| json!({
        "id":Uuid::new_v4(),"at":event_at,"kind":"stall_sale",
        "sale_session":session,"balance_from_at":anchor,
        "stall_sale":{"slot":2,"buyer":"Fixture buyer","listing":price.map(|gold| {
            json!({"model":731,"name":"Fixture item","quantity":3,"total_gold":gold})
        })}
    });
    let batch = |report_at, event| json!({"server":"Legion","name":"Blade","at":report_at,"events":[event]});
    for (time, wallet) in [(at, 1000), (at + 10, 1120), (at + 20, 1100)] {
        post("/v1/report", report(time, wallet)).await;
    }
    let expected = |stall_sales, town_sales, town_spend, other| json!({
        "picked_up":0,"stall_sales":stall_sales,"exchange":0,"town_sales":town_sales,"town_spend":town_spend,"other":other
    });
    assert_eq!(read().await, expected(0, 120, -20, 0));

    let mut changes = app.view_changes.subscribe();
    let late = sale(at + 5, at, Some(100));
    post("/v1/events", batch(at + 20, late.clone())).await;
    let mut gold_wakes = 0;
    while let Ok(change) = changes.try_recv() {
        if matches!(change, Change::GoldWallet(1)) { gold_wakes += 1; }
    }
    assert_eq!(gold_wakes, 1);
    assert_eq!(read().await, expected(100, 20, -20, 0));

    let mut attached = sale(at + 6, at, Some(20));
    attached.as_object_mut().unwrap().remove("kind");
    let mut next = report(at + 21, 1100);
    next["stall_sale_events"] = json!([attached]);
    post("/v1/report", next).await;
    assert_eq!(read().await, expected(120, 0, -20, 0));

    let mut replay = late;
    replay["stall_sale"]["listing"]["total_gold"] = json!(600);
    post("/v1/events", batch(at + 21, replay)).await;
    assert!(matches!(changes.try_recv(), Err(tokio::sync::broadcast::error::TryRecvError::Empty)));
    let mut other_login = sale(at + 15, at + 10, Some(700));
    other_login["sale_session"] = json!("c".repeat(32));
    post("/v1/events", batch(at + 21, other_login)).await;
    assert_eq!(read().await, expected(120, 0, -20, 0));

    post("/v1/events", batch(at + 21, sale(at + 15, at + 10, None))).await;
    assert_eq!(read().await, expected(120, 0, 0, -20));
    app.db(move |db| {
        let credits = db.prepare("SELECT from_at,at,amount FROM gold_stall_credits")?
            .query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?, row.get::<_, String>(2)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        assert_eq!(credits, vec![(at, at + 10, String::from("120"))]);
        assert!(db.prepare("SELECT 1 FROM gold_wallet_observations WHERE character=1 AND at=?1 AND balance=1100")?
            .exists([at + 20])?);
        prune(db, at + 22 + 86400 + crate::telemetry::REPORT_CLOCK_SKEW)?;
        assert!(!db.prepare("SELECT 1 FROM gold_stall_windows")?.exists([])?);
        assert!(db.prepare("SELECT 1 FROM gold_stall_credits")?.exists([])?);
        assert!(db.prepare("SELECT 1 FROM gold_wallet_observations")?.exists([])?);
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn town_estimates_count_only_net_residual_across_the_same_merchant() {
    let (_tmp, app, _) = fixture().await;
    app.db(|db| {
        let now: DateTime<Utc> = "2026-11-30T12:00:00Z".parse().unwrap();
        let calendar = Calendar::new(now, chrono_tz::UTC, NaiveTime::MIN, 7)?;
        let start = calendar.bounds[7];
        db.execute_batch("INSERT INTO sroster_gameaccount(id,server,number,owner_id) VALUES(3,'Legion',7,1);
            UPDATE sroster_character SET account_id=3 WHERE id=1;")?;
        let prior = |offset, wallet, bank| Previous {
            at: start + offset, account: Some(3), gold: Some(wallet), bank_gold: Some(bank),
            ..Default::default()
        };
        let same = json!({"gold_merchant":"1".repeat(32)});
        let moved = json!({"gold_merchant":"2".repeat(32)});
        let observe = |offset, before: Option<&Previous>, values: Value, report: &Value| {
            town::record(db, 1, start+offset, before, &values, report.as_object().unwrap(),
                town::Evidence { storage_confirmed: false, stall_sales: Some(0) })
        };
        sample(db, 1, Some(3), start-1, 1000)?;
        observe(-1, None, json!({"gold":1000,"bank_gold":500}), &same)?;

        // phBot logged 100 picked up while the wallet rose by only 70.
        let pickup = json!({"from_at":start-1,"amount":100});
        let spend = json!({"gold":1070,"bank_gold":500});
        record_pickup(db,1,start+19,&prior(-1,1000,500),&spend,&pickup)?;
        observe(19, Some(&prior(-1,1000,500)), spend,
            &json!({"gold_merchant":"1".repeat(32),"gold_pickup":pickup}))?;

        let sales = json!({"gold":1050,"bank_gold":600});
        let deposit = json!({"from_at":start+19,"amount":100});
        confirm_deposit(db,1,start+39,&prior(19,1070,500),&sales,&deposit)?;
        observe(39, Some(&prior(19,1070,500)), sales,
            &json!({"gold_merchant":"1".repeat(32),"storage_deposit":deposit}))?;

        observe(59, Some(&prior(39,1050,600)), json!({"gold":1150,"bank_gold":500}), &same)?;
        observe(79, Some(&prior(59,1150,500)), json!({"gold":1250,"bank_gold":500}), &moved)?;
        observe(99, Some(&prior(79,1250,500)), json!({"gold":1350,"bank_gold":500}),
            &json!({"gold_merchant":"2".repeat(32),"gold_pickup":{"from_at":0,"amount":100}}))?;
        observe(199, Some(&prior(99,1350,500)), json!({"gold":1350,"bank_gold":500}), &moved)?;
        db.execute("UPDATE sroster_character SET reported_at=?1,latest=?2 WHERE id=1",
            params![start+199,json!({"gold":1350}).to_string()])?;
        let estimates = db.prepare("SELECT change FROM gold_town_estimates WHERE change!=0 ORDER BY at")?
            .query_map([],|r|r.get::<_,i64>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
        assert_eq!(estimates,vec![-30,80]);
        let query = || summarize(db, 2, Scope::default(), &calendar, now.timestamp(), Basis::Selected);
        let all = query()?;
        assert_eq!(all["summary"]["today"],450);
        assert_eq!(all["days"][6]["components"],json!({"picked_up":100,"stall_sales":0,"exchange":0,"town_sales":80,"town_spend":-30,"other":300}));
        for (sales, spend, expected) in [(true,false,80),(false,true,-30),(false,false,0)] {
            db.execute("INSERT INTO gold_preferences(player,revision,aggregation,excluded,components)
                VALUES(2,1,'summed','[]',?1) ON CONFLICT(player) DO UPDATE SET components=excluded.components",
                [json!({"picked_up":false,"town_sales":sales,"town_spend":spend,"other":false}).to_string()])?;
            assert_eq!(query()?["summary"]["today"],expected);
        }
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn personal_gold_preferences_align_the_dashboard_and_history_and_respect_revocation() {
    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let owner_hash = auth::digest(&owner);
    let date = Utc::now().date_naive();
    let midnight = date.and_time(NaiveTime::MIN).and_utc().timestamp();
    let first_group = Uuid::new_v4();
    let second_group = Uuid::new_v4();
    app.db(move |db| {
        db.execute_batch("INSERT INTO sroster_installation(id,name,credential_digest,created_at,owner_id)
            VALUES(2,'Friend PC','fixture-gold',CURRENT_TIMESTAMP,2);
            INSERT INTO sroster_character (id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES (2,'Bard','Legion',2,2,CURRENT_TIMESTAMP,unixepoch(),'{}','[]'),
                   (3,'Mage','Legion',2,2,CURRENT_TIMESTAMP,unixepoch(),'{}','[]'),
                   (4,'Tank','Legion',2,2,CURRENT_TIMESTAMP,unixepoch(),'{}','[]'),
                   (5,'Warrior','Legion',2,2,CURRENT_TIMESTAMP,unixepoch(),'{}','[]');")?;
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)",[owner_hash])?;
        db.execute("INSERT INTO roster_organization VALUES(2,1,?1)", [json!({
            "revision":1,"order":[],"groups":[
                {"id":first_group,"name":"West","members":[1,2],"collapsed":false},
                {"id":second_group,"name":"East","members":[3],"collapsed":true}]
        }).to_string()])?;
        for (id, change) in [(1, 100), (2, 20), (3, -30), (4, 40), (5, 0)] {
            sample(db,id,None,midnight-1,1000)?;
            sample(db,id,None,midnight,1000+change)?;
        }
        db.execute("INSERT INTO character_events(character,at,kind,event_key) VALUES(1,?1,'rare_drop','test-gold')",[midnight])?;
        Ok(())
    }).await.unwrap();

    let api = router(app.clone());
    let prefs = "/api/preferences/gold";
    let history = "/api/history/gold?timezone=UTC&basis=adjusted";
    let summary = format!("/api/history/summary?date={date}&timezone=UTC");
    let request = |method, url: &str, token: &str, csrf: &str, body: Value| {
        Request::builder().method(method).uri(url)
            .header("cookie", format!("sroster_session={token}"))
            .header("origin", "http://localhost:8000")
            .header("x-csrf-token", csrf)
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()
    };
    let send = |request: Request<Body>| {
        let api = api.clone();
        async move {
            let reply = api.oneshot(request).await.unwrap();
            let status = reply.status();
            let body = to_bytes(reply.into_body(), 100_000).await.unwrap();
            (status, serde_json::from_slice::<Value>(&body).unwrap())
        }
    };
    let read = |url: &str| request("GET", url, &friend, "", Value::Null);
    let initial = send(read(prefs)).await.1;
    assert_eq!(initial["aggregation"], "summed");
    assert_eq!(initial["components"], json!({"picked_up":true,"stall_sales":true,"exchange":true,"town_sales":true,"town_spend":true,"other":true}));
    assert_eq!(initial["characters"].as_array().unwrap().len(), 5);
    let initial_day = send(read(&summary)).await.1;
    assert_eq!(initial_day["gold"]["groups"], json!([]));
    assert_eq!(initial_day["gold"]["change"], 130);
    assert_eq!(send(read(history)).await.1["summary"]["today"], 130);

    for (csrf, ids, status) in [
        ("wrong", json!([1]), StatusCode::FORBIDDEN),
        ("fixture-csrf", json!([99]), StatusCode::NOT_FOUND),
        ("fixture-csrf", json!([1,1]), StatusCode::BAD_REQUEST),
        ("fixture-csrf", json!([1]), StatusCode::OK),
        ("fixture-csrf", json!([2]), StatusCode::CONFLICT),
    ] {
        let body = json!({"revision":0,"aggregation":"by_group","excluded":ids});
        assert_eq!(send(request("PUT", prefs, &friend, csrf, body)).await.0, status);
    }
    assert_eq!(send(request("GET", prefs, &owner, "", Value::Null)).await.1["revision"], 0);
    assert_eq!(send(read(prefs)).await.1["excluded"], json!([1]));
    let daily = send(read(&summary)).await.1;
    let groups = daily["gold"]["groups"].as_array().unwrap();
    assert_eq!(
        groups.iter().map(|group| group["change"].as_i64()).collect::<Vec<_>>(),
        vec![Some(20), Some(-30), Some(40), Some(0)],
    );
    assert_eq!(groups[2]["id"], 4);
    assert_eq!(daily["totals"]["rare_drops"], 1);
    assert_eq!(daily["characters"][0]["id"], 1);
    assert_eq!(daily["gold"]["change"], 30);
    let roster = send(read(history)).await.1;
    assert_eq!(roster["summary"]["today"], daily["gold"]["change"]);
    assert_eq!(roster["characters"].as_array().unwrap().len(), 4);
    let individual = format!("{history}&character=1");
    assert_eq!(send(read(&individual)).await.1["summary"]["today"], 100);
    let today = "/api/history/gold/today?timezone=UTC&character=1";
    assert_eq!(send(read(today)).await.1["change"], 100);
    let group = format!("{history}&group={first_group}");
    assert_eq!(send(read(&group)).await.1["summary"]["today"], 20);
    assert_eq!(send(read(&format!("{group}&character=1"))).await.0, StatusCode::BAD_REQUEST);

    app.db(|db| {
        db.execute_batch("DELETE FROM sroster_friendgrant; DELETE FROM roster_organization WHERE player=2;")?;
        Ok(())
    }).await.unwrap();
    assert_eq!(send(read(&individual)).await.0, StatusCode::NOT_FOUND);
    assert_eq!(send(read(today)).await.0, StatusCode::NOT_FOUND);
    let revoked = send(read(prefs)).await.1;
    assert_eq!(revoked["excluded"], json!([]));
    assert_eq!(revoked["characters"].as_array().unwrap().len(), 4);
    let regrouped = send(read(&summary)).await.1;
    assert_eq!(regrouped["gold"]["groups"][0]["id"], 2);
    assert_eq!(regrouped["gold"]["change"], 30);

    let neither = json!({"picked_up":false,"stall_sales":false,"exchange":false,"town_sales":false,"town_spend":false,"other":false});
    let change = request("PUT", prefs, &friend, "fixture-csrf", json!({
        "revision":1,"aggregation":"summed","excluded":[],"components":neither,
    }));
    assert_eq!(send(change).await.0, StatusCode::OK);
    let older_client = request("PUT", prefs, &friend, "fixture-csrf", json!({
        "revision":2,"aggregation":"by_group","excluded":[],"components":{"picked_up":false,"other":false},
    }));
    assert_eq!(send(older_client).await.1["components"], neither);
    assert_eq!(send(read(&summary)).await.1["gold"]["change"], 0);
    assert_eq!(send(read("/api/history/gold?timezone=UTC&basis=selected")).await.1["summary"]["today"], 0);
    assert_eq!(send(read(history)).await.1["summary"]["today"], 30);
}
