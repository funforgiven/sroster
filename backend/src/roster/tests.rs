use super::snapshot;
use crate::{auth, router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::Request};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{Message, client::IntoClientRequest},
};
use tower::ServiceExt;

#[tokio::test]
async fn town_returns_use_current_bindings_and_confirmed_arrivals() {
    let (_tmp, app, friend) = fixture().await;
    let now = chrono::Utc::now().timestamp();
    app.db(move |db| {
        db.execute_batch("INSERT INTO sroster_installation(id,name,credential_digest,created_at,owner_id)
            VALUES(2,'Old PC','old',CURRENT_TIMESTAMP,1);
            INSERT INTO native_console_log(character,owner,installation,at,category,kind) VALUES
              (1,1,1,unixepoch()-360,'town','return_to_town_plugin'),
              (1,1,1,unixepoch()-10,'other','town_loaded'),
              (1,1,2,unixepoch()-5,'town','return_to_town_plugin');
            INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires,completed,arrival_observed) VALUES
              ('old','old',1,1,1,'return_to_town','done',unixepoch()-121,unixepoch()+10,unixepoch()-120,1),
              ('unconfirmed','unconfirmed',1,1,1,'return_to_town','done',unixepoch()-3,unixepoch()+10,unixepoch()-2,0);")?;
        super::returns::backfill(db)?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let read = async || {
        let reply = api.clone().oneshot(Request::get("/api/party/town-returns")
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(reply.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(reply.into_body(), 8192).await.unwrap()).unwrap()
    };
    let current = read().await;
    assert_eq!(current["returns"]["1"]["reason"], "dashboard");
    assert!((now - 122..=now - 117).contains(&current["returns"]["1"]["at"].as_i64().unwrap()));
    app.db(|db| { db.execute("DELETE FROM gameplay_commands", [])?; Ok(()) }).await.unwrap();
    assert_eq!(read().await["returns"]["1"]["reason"], "dashboard");
    app.db(move |db| {
        crate::console::native_log::record(db, 1, 1, 1, None, now,
            Some(&json!([{"kind":"return_to_town_plugin","label":"party_repair"}])))?;
        db.execute("DELETE FROM native_console_log", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read().await["returns"]["1"], json!({"at":now,"reason":"party_repair"}));
    app.db(|db| { db.execute("DELETE FROM sroster_friendgrant", [])?; Ok(()) }).await.unwrap();
    assert_eq!(read().await, json!({"returns":{},"drops":{},"drop_counts":{},"drop_mode":"rare","drop_period":"run","expires_at":null}));
}

#[tokio::test]
async fn summary_retains_old_returns_clamps_the_running_clock_and_scopes_drop_counts() {
    let (_tmp, app, _) = fixture().await;
    app.db(|db| {
        let now = chrono::Utc::now().timestamp();
        db.execute_batch(r#"UPDATE sroster_character SET latest=json_object('level',114,'botting',json('true'),
            'botting_since',unixepoch()-1000,'botting_seconds',1000);
            INSERT INTO character_events(character,event_key,at,kind,amount,label,game_locale) VALUES
                (1,'new',unixepoch()-2,'drop',11,'Potion',22),(1,'same',unixepoch()-1,'rare_drop',11,'Potion',22),
                (1,'other',unixepoch()-3,'item_pickup',12,'Silk',22),(1,'witness',unixepoch()-1,'party_loot',12,'Silk',22),
                (1,'expired',unixepoch()-86500,'drop',11,'Potion',22);
            INSERT INTO roster_summary_preferences(player,settings) VALUES(2,
                '{"revision":1,"view":"summary","visible":[],"drop_items":[{"server":"Legion","locale":22,"model":11,"label":"Potion"}]}');"#)?;
        super::returns::save(db,1,1,1,None,now-3*86400,"plugin",None)?;
        assert_eq!(super::returns::snapshot(db,2,&Default::default())?["returns"]["1"]["at"], now-3*86400);
        super::returns::save(db,1,1,1,None,now-15,"party_supplies",None)?;
        super::returns::save(db,1,1,1,None,now-100,"plugin",None)?;
        let state = super::returns::snapshot(db,2,&Default::default())?;
        assert_eq!(state["returns"]["1"]["reason"],"party_supplies");
        assert_eq!(state["drop_counts"]["1"],2);
        assert_eq!(state["drops"]["1"].as_array().unwrap().len(),2);
        assert_eq!(super::returns::snapshot(db,1,&Default::default())?["drop_counts"]["1"],1);
        assert!((0..=16).contains(&snapshot(db,&Default::default(),2,now)?["members"][0]["botting_seconds"].as_i64().unwrap()));
        db.execute_batch("INSERT INTO sroster_installation(id,name,credential_digest,created_at,owner_id)
            VALUES(2,'new','new',CURRENT_TIMESTAMP,1); UPDATE sroster_character SET installation_id=2;")?;
        assert!(super::returns::snapshot(db,2,&Default::default())?["returns"]["1"].is_null());
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn pickup_presets_apply_rarity_source_visibility_and_uninterrupted_period() {
    let (_tmp, app, _) = fixture().await;
    app.db(|db| {
        let now = chrono::Utc::now().timestamp();
        db.execute_batch(r#"UPDATE sroster_character SET latest=json_object('botting',json('true'),
            'botting_since',unixepoch()-100000,'pick_rules_source','personal','pick_rules_revision','revision','game_locale',22);
            INSERT INTO pick_rule_frames(character,installation,at,revision,rules) VALUES(1,1,unixepoch(),'revision',
                '[{"id":1,"pick":true,"pet_pick":false},{"id":2,"pick":false,"pet_pick":true},{"id":3,"pick":false,"pet_pick":false},{"id":4,"pick":null,"pet_pick":false}]');
            INSERT INTO character_events(character,event_key,at,kind,amount,game_locale) VALUES
                (1,'old',unixepoch()-110000,'rare_drop',1,22),(1,'before-day',unixepoch()-95000,'rare_drop',2,22),
                (1,'ordinary',unixepoch()-20,'drop',1,22),(1,'promoted',unixepoch()-19,'drop',1,22),
                (1,'pet',unixepoch()-10,'rare_drop',2,22),(1,'unpicked',unixepoch()-9,'rare_drop',3,22),
                (1,'different-locale',unixepoch()-1,'rare_drop',1,56);
            INSERT INTO drop_items(event,source,facts) SELECT id,'equipment','{"rare":true}' FROM character_events WHERE event_key='promoted';
            INSERT INTO roster_summary_preferences(player,settings) VALUES (2,'{"revision":1,"view":"summary","visible":[],"drop_items":null}');"#)?;
        crate::pick_rules::index_pickups(db,Some(1))?;
        let live = Default::default();
        let read = |viewer| super::returns::snapshot(db, viewer, &live);
        let mode = |viewer: i64, mode: &str, period: &str| db.execute("INSERT INTO roster_summary_preferences(player,settings)
            VALUES(?1,json_object('revision',1,'view','summary','visible',json('[]'),'drop_items',NULL,'drop_mode',?2,'drop_period',?3))
            ON CONFLICT(player) DO UPDATE SET settings=excluded.settings", rusqlite::params![viewer,mode,period]);
        let initial = read(1)?;
        assert_eq!(initial["drop_mode"], "rare");
        assert_eq!(initial["drop_period"], "run");
        assert_eq!(initial["drop_counts"]["1"], 5);
        assert_eq!(initial["drops"]["1"].as_array().unwrap().iter().map(|i|i["count"].as_i64().unwrap()).sum::<i64>(), 5);
        let legacy = read(2)?;
        assert_eq!(legacy["drop_mode"], "all");
        assert_eq!(legacy["drop_period"], "24h");
        assert_eq!(legacy["drop_counts"]["1"], 5);
        mode(2, "pick_filter_rare", "24h")?;
        assert_eq!(read(2)?["drop_counts"]["1"], 2);
        mode(2, "pick_filter", "run")?;
        assert_eq!(read(2)?["drop_counts"]["1"], 4);
        super::returns::save(db,1,1,1,None,now-15,"plugin",None)?;
        assert_eq!(read(2)?["drop_counts"]["1"], 1);
        db.execute("INSERT INTO character_events(character,event_key,at,kind,amount,game_locale)
            VALUES(1,'unknown',unixepoch(),'item_pickup',4,22)", [])?;
        assert!(read(2)?["drop_counts"]["1"].is_null());
        mode(2, "pick_filter_rare", "run")?;
        assert_eq!(read(2)?["drop_counts"]["1"], 1);
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.pick_rules_source','unconfirmed')", [])?;
        assert!(read(2)?["drop_counts"]["1"].is_null());
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.pick_rules_source','locale_shared')", [])?;
        db.execute("UPDATE pick_rule_frames SET source='locale_shared'", [])?;
        assert!(read(2)?["drop_counts"]["1"].is_null());
        mode(1, "pick_filter_rare", "run")?;
        assert_eq!(read(1)?["drop_counts"]["1"], 1);
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.pick_rules_revision','replacement')", [])?;
        assert!(read(1)?["drop_counts"]["1"].is_null());
        mode(1, "rare", "run")?;
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.botting_since',reported_at)", [])?;
        assert_eq!(read(1)?["drop_counts"]["1"], 0);
        db.execute("UPDATE sroster_character SET latest=json_remove(latest,'$.botting_since')", [])?;
        assert!(read(1)?["drop_counts"]["1"].is_null());
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.botting',json('false'),'$.botting_since',unixepoch()-40)", [])?;
        assert!(read(1)?["drop_counts"]["1"].is_null());
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.botting',json('true')),received_at=datetime('now','-4 minutes')", [])?;
        assert!(read(1)?["drop_counts"]["1"].is_null());
        mode(1, "rare", "24h")?;
        assert_eq!(read(1)?["drop_counts"]["1"], 4);
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn experience_rate_restarts_after_login_handoff_or_report_gap() {
    use crate::telemetry::{self, Report};
    use rusqlite::Connection;
    let (_tmp, app, _) = fixture().await;
    app.db(|db| {
        db.execute(
            "INSERT INTO sroster_installation(id,name,credential_digest,created_at,owner_id)
             VALUES(2,'Second PC','second',CURRENT_TIMESTAMP,1)",
            [],
        )?;
        let start = db.query_row("SELECT reported_at + 1 FROM sroster_character WHERE id=1", [], |row| row.get::<_, i64>(0))?;
        let login = "a".repeat(32);
        let next_login = "b".repeat(32);
        let sample = |db: &mut Connection, publisher: &str, login: &str,
                      sent: i64, received: i64, (level, xp): (i64, i64)| -> crate::db::Result<Value> {
            let report: Report = serde_json::from_value(json!({
                "version": 1, "server": "Legion", "name": "Blade", "at": start + sent,
                "level": level, "xp": xp, "max_xp": 100, "game_account_id": 17, "game_session": login,
            })).unwrap();
            assert!(telemetry::save(db, publisher.into(), report, start + received)?);
            let roster = snapshot(db, &Default::default(), 1, start + received)?;
            Ok(roster["members"][0].clone())
        };
        assert!(sample(db, "test", &login, 0, 0, (20, 80))?["xp_rate"].is_null());
        assert!(sample(db, "test", &login, 59, 59, (20, 95))?["xp_rate"].is_null());

        // Rotating the credential keeps the same installation and measurement window.
        db.execute(
            "INSERT INTO installation_rotations(installation,pending_digest,expires) VALUES(1,'rotated',?1)",
            [start + 120],
        )?;
        let rollover = sample(db, "rotated", &login, 60, 60, (21, 15))?;
        assert_eq!(rollover["xp_rate"], 35.0);

        let relog = sample(db, "rotated", &next_login, 61, 61, (21, 90))?;
        assert!(relog["xp_rate"].is_null());
        assert!(relog["level_eta_seconds"].is_null());
        assert_eq!(sample(db, "rotated", &next_login, 121, 121, (22, 50))?["xp_rate"], 60.0);

        let moved = sample(db, "second", &next_login, 122, 122, (22, 55))?;
        assert!(moved["xp_rate"].is_null());
        assert_eq!(sample(db, "second", &next_login, 212, 212, (23, 45))?["xp_rate"], 60.0);

        // Delivery timing can conceal a gap on the phBot clock.
        let after_gap = sample(db, "second", &next_login, 303, 260, (23, 64))?;
        assert!(after_gap["xp_rate"].is_null());
        assert!(after_gap["xp_per_hour"].is_null());
        Ok(())
    }).await.unwrap();
}

async fn next_roster(socket: &mut WebSocketStream<MaybeTlsStream<TcpStream>>) -> Value {
    tokio::time::timeout(Duration::from_secs(3), async {
        while let Some(message) = socket.next().await {
            let Message::Text(text) = message.unwrap() else { continue; };
            let frame: Value = serde_json::from_str(text.as_str()).unwrap();
            if frame["type"] == "roster" {
                return frame["data"].clone();
            }
        }
        panic!("Roster subscription closed");
    }).await.unwrap()
}

async fn next_view(socket: &mut WebSocketStream<MaybeTlsStream<TcpStream>>, topic: &str, seconds: u64) -> Value {
    tokio::time::timeout(Duration::from_secs(seconds), async {
        while let Some(message) = socket.next().await {
            let Message::Text(text) = message.unwrap() else { continue; };
            let frame: Value = serde_json::from_str(text.as_str()).unwrap();
            if frame["view"]["topic"] == topic {
                return frame["data"].clone();
            }
        }
        panic!("{topic} subscription closed");
    }).await.unwrap()
}

#[tokio::test]
async fn character_choices_keep_authorized_history_after_the_live_roster_window() {
    let (_tmp, app, viewer) = fixture().await;
    app.db(|db| {
        db.execute_batch(r#"
            UPDATE sroster_character SET received_at=datetime('now','-2 days'),reported_at=unixepoch()-172800 WHERE id=1;
            INSERT INTO sroster_player(id,issuer,subject,display_name,friend_code)
                VALUES(3,'issuer','other','Other','3333');
            INSERT INTO sroster_installation(id,name,credential_digest,created_at,owner_id) VALUES
                (2,'Friend PC','friend_pc',CURRENT_TIMESTAMP,2),(3,'Other PC','other_pc',CURRENT_TIMESTAMP,3);
            INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples) VALUES
                (2,'Blade','Other Realm',2,2,CURRENT_TIMESTAMP,unixepoch(),'{"level":112}','[]'),
                (3,'Blade','Legion',3,3,CURRENT_TIMESTAMP,unixepoch(),'{"level":113}','[]');
            INSERT INTO character_events(character,event_key,at,kind) VALUES
                (1,'old-death',unixepoch()-172800,'death'),(3,'private-death',unixepoch()-172800,'death');
        "#)?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let read = async |path: &str| {
        let response = api.clone().oneshot(Request::get(path)
            .header("cookie", format!("sroster_session={viewer}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 32_768).await.unwrap()).unwrap()
    };
    let choices = "/api/character-choices";
    let anonymous = api.clone().oneshot(Request::get(choices).body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(anonymous.status(), 401);
    let initial = json!({"characters":[
        {"id":1,"server":"Legion","name":"Blade"},{"id":2,"server":"Other Realm","name":"Blade"},
    ]});
    assert_eq!(read(choices).await, initial);
    assert_eq!(read("/api/notes/characters").await, initial);
    let journal = "/api/history?range=all&character=1";
    let events = read(journal).await["events"].as_array().unwrap().clone();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["character_id"], 1);
    assert_eq!(read("/api/history?range=all&character=3").await["events"], json!([]));

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
    request.headers_mut().insert("origin", app.origin.parse().unwrap());
    request.headers_mut().insert("cookie", format!("sroster_session={viewer}").parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    let roster = next_roster(&mut socket).await;
    let members = roster["members"].as_array().unwrap();
    assert_eq!(members.len(), 1);
    assert_eq!(members[0]["id"], 2);
    socket.send(Message::Text(r#"{"type":"subscribe","views":[{"topic":"character_choices"}]}"#.into())).await.unwrap();
    assert_eq!(next_view(&mut socket, "character_choices", 3).await, initial);

    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1 AND grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    let after = json!({"characters":[{"id":2,"server":"Other Realm","name":"Blade"}]});
    assert_eq!(next_view(&mut socket, "character_choices", 3).await, after);
    assert_eq!(read(choices).await, after);
    assert_eq!(read("/api/notes/characters").await, after);
    assert_eq!(read(journal).await["events"], json!([]));
    server.abort();
}

#[tokio::test]
async fn training_summary_uses_only_fresh_visible_reports_and_matches_the_live_roster() {
    let (_tmp, app, viewer) = fixture().await;
    let now = chrono::Utc::now().timestamp();
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let login = "a".repeat(32);
    let stored_login = login.clone();
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute(r#"UPDATE sroster_character SET received_at=datetime(?1,'unixepoch'), reported_at=?1,
            latest='{"level":114,"region":25000,"location_epoch":0,"zone":"Cave","camp":"West camp","xp_rate":100,"mobs":["Shade","Bat","Wolf","Owl"]}' WHERE id=1"#, [now])?;
        db.execute(r#"INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples) VALUES
            (2,'Wizard','Legion',1,1,datetime(?1,'unixepoch'),?1,'{"level":114,"camp":"Ridge","xp_rate":200,"mobs":["Owl","Wolf","Shade"]}','[]'),
            (3,'Bard','Legion',1,1,datetime(?1-91,'unixepoch'),?1-91,'{"level":114,"zone":"Stale land","mobs":["Stale mob"]}','[]'),
            (4,'Cleric','Legion',1,1,datetime(?1,'unixepoch'),?1,'{"level":114,"zone":"Disconnected land","mobs":["Disconnected mob"]}','[]'),
            (5,'Warrior','Legion',1,1,datetime(?1,'unixepoch'),?1,'{"level":114,"zone":"Hidden land","mobs":["Hidden mob"]}','[]')"#, [now])?;
        db.execute("INSERT INTO sroster_friendgrant(access,character_id,grantee_id) VALUES ('read',2,2),('read',3,2),('read',4,2)", [])?;
        db.execute("INSERT INTO social_frames(character,installation,session,game_disconnected_at) VALUES (4,1,'disconnected',?1)", [now])?;
        db.execute("INSERT INTO social_frames(character,installation,session) VALUES (1,1,?1),(5,1,?1)", [stored_login])?;
        let at_boundary = snapshot(db, &Default::default(), 2, now + 90)?;
        assert_eq!(at_boundary["online"], 2);
        let after_boundary = snapshot(db, &Default::default(), 2, now + 91)?;
        assert_eq!(after_boundary["online"], 0);
        assert!(after_boundary["mean_rate"].is_null());
        assert_eq!(after_boundary["training"], json!({"areas":[],"nearby_monsters":[]}));
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let read = async |path: &str| {
        let response = api.clone().oneshot(Request::get(path)
            .header("cookie", format!("sroster_session={viewer}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 32_768).await.unwrap()).unwrap()
    };
    let publish = async |name: &str, sequence: i64, region: u16, teleport: u32, mobs: Option<Value>, zone: Option<&str>| {
        let mut data = json!({"server":"Legion","name":name,"at":now,"game_session":login,
            "sequence":sequence,"teleport":teleport,"position":{"region":region,"x":3,"y":4,"z":0},"values":{}});
        if let Some(mobs) = mobs {
            data["values"]["mobs"] = mobs;
        }
        if let Some(zone) = zone {
            data["values"]["zone"] = json!(zone);
        }
        let response = api.clone().oneshot(Request::post("/v1/telemetry/live")
            .header("authorization", format!("Bearer {credential}")).header("content-type", "application/json")
            .body(Body::from(data.to_string())).unwrap()).await.unwrap();
        assert_eq!(response.status(), 204);
    };
    let expected = json!({"areas":["Cave","Ridge"],"nearby_monsters":["Shade","Wolf","Owl"]});
    let first = read("/api/party").await;
    assert_eq!(first["training"], expected);
    assert_eq!(first["online"], 2);
    assert_eq!(first["mean_rate"].as_f64(), Some(150.0));
    assert!(first["members"][0].get("location_epoch").is_none());

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
    request.headers_mut().insert("origin", app.origin.parse().unwrap());
    request.headers_mut().insert("cookie", format!("sroster_session={viewer}").parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    assert_eq!(next_roster(&mut socket).await["training"], expected);
    socket.send(Message::Text(r#"{"type":"subscribe","views":[{"topic":"training_summary"}]}"#.into())).await.unwrap();
    let summary = "/api/party/training";
    assert_eq!(next_view(&mut socket, "training_summary", 3).await, expected);
    assert_eq!(read(summary).await, expected);

    publish("Warrior", 1, 25000, 0, Some(json!(["Hidden current mob"])), Some("Hidden current zone")).await;
    assert_eq!(read(summary).await, expected);
    publish("Blade", 1, 25000, 0, Some(json!(["New mob","Wolf"])), None).await;
    let current = next_view(&mut socket, "training_summary", 3).await;
    assert_eq!(current, json!({"areas":["Cave","Ridge"],"nearby_monsters":["Wolf","New mob","Owl"]}));
    assert_eq!(read(summary).await, current);
    assert_eq!(read("/api/party").await["training"], current);
    let moved = json!({"areas":["West camp","Ridge"],"nearby_monsters":["Owl","Wolf","Shade"]});
    publish("Blade", 2, 25001, 0, None, None).await;
    assert_eq!(next_view(&mut socket, "training_summary", 3).await, moved);
    assert_eq!(read(summary).await, moved);
    publish("Blade", 3, 25000, 0, None, None).await;
    assert_eq!(next_view(&mut socket, "training_summary", 3).await, expected);
    publish("Blade", 4, 25000, 1, None, None).await;
    assert_eq!(next_view(&mut socket, "training_summary", 3).await, moved);
    assert_eq!(read("/api/party").await["training"], moved);
    publish("Blade", 5, 25000, 1, Some(Value::Null), Some("Native valley")).await;
    assert_eq!(next_view(&mut socket, "training_summary", 3).await, json!({"areas":["Native valley","Ridge"],"nearby_monsters":["Owl","Wolf","Shade"]}));
    assert_eq!(next_view(&mut socket, "training_summary", 9).await, expected);

    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_remove(json_set(latest,'$.zone','Cave'),'$.xp_rate') WHERE id=2", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    let current = next_roster(&mut socket).await;
    assert_eq!(current["training"]["areas"], json!(["Cave"]));
    assert!(current["mean_rate"].is_null());
    assert_eq!(next_view(&mut socket, "training_summary", 3).await, current["training"]);

    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE character_id=2 AND grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    let after = next_roster(&mut socket).await;
    assert_eq!(after["training"], json!({"areas":["Cave"],"nearby_monsters":["Shade","Bat","Wolf"]}));
    assert_eq!(after["training"], read("/api/party").await["training"]);
    assert_eq!(after["mean_rate"].as_f64(), Some(100.0));
    assert_eq!(next_view(&mut socket, "training_summary", 3).await, after["training"]);
    server.abort();
}
