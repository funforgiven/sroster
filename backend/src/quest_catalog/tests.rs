use super::*;
use crate::{router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::Request};
use futures_util::{SinkExt, StreamExt};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{Message, client::IntoClientRequest}};
use tower::ServiceExt;

async fn next_marker(socket: &mut WebSocketStream<MaybeTlsStream<TcpStream>>) -> Value {
    tokio::time::timeout(Duration::from_secs(3), async {
        while let Some(message) = socket.next().await {
            let Message::Text(text) = message.unwrap() else { continue; };
            let frame: Value = serde_json::from_str(text.as_str()).unwrap();
            if frame["view"]["topic"] == "quest_catalog" {
                assert_eq!(frame["view"]["character"], 1);
                return frame["data"].clone();
            }
        }
        panic!("Quest catalog subscription closed");
    }).await.unwrap()
}

#[tokio::test]
async fn filtered_catalog_returns_the_last_usable_offset_after_new_native_rows() {
    let (_tmp, app, viewer) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let now = chrono::Utc::now().timestamp() - 3;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [now - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let publish = async |path: &str, payload: Value| {
        api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(Body::from(payload.to_string())).unwrap()).await.unwrap().status()
    };
    let stage = async |at, revision: &str, count: u32| {
        let report = json!({"server":"Legion","name":"Blade","at":at,"version":1,"level":114,"quest_catalog_revision":revision});
        assert_eq!(publish("/v1/report", report).await, StatusCode::NO_CONTENT);
        let quests: Vec<_> = (1..=count + 1).map(|id| json!({
            "id":id,"code":format!("Q_TEST_{id}"),
            "name":if id <= count { format!("Match {id}") } else { "Unrelated quest".to_owned() },
            "level":null,"npcs":[],"monsters":[],
        })).collect();
        assert_eq!(publish("/v1/quest-catalog", json!({
            "server":"Legion","name":"Blade","at":at,"revision":revision,"quests":quests,
        })).await, StatusCode::NO_CONTENT);
    };
    let read = async |offset, limit| {
        let path = format!("/api/characters/1/quest-catalog?q=match&sort=id&direction=desc&offset={offset}&limit={limit}");
        let response = api.clone().oneshot(Request::get(path)
            .header("cookie", format!("sroster_session={viewer}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 65536).await.unwrap()).unwrap()
    };
    stage(now, &"a".repeat(64), 103).await;
    let initial = read(100, 50).await;
    assert_eq!(initial["total"], 103);
    assert_eq!(initial["rows"][0]["id"], 3);
    assert_eq!(initial["previous_offset"], 50);

    stage(now + 1, &"b".repeat(64), 58).await;
    let past_end = read(100, 50).await;
    assert_eq!(past_end["total"], 58);
    assert_eq!(past_end["rows"], json!([]));
    assert!(past_end["next_offset"].is_null());
    assert_eq!(past_end["previous_offset"], 50);
    let recovered = read(50, 50).await;
    let ids: Vec<_> = recovered["rows"].as_array().unwrap().iter().map(|row| row["id"].as_u64().unwrap()).collect();
    assert_eq!(ids, (1_u64..=8).rev().collect::<Vec<_>>());
    assert_eq!(read(58, 12).await["previous_offset"], 48);

    stage(now + 2, &"c".repeat(64), 0).await;
    let no_matches = read(50, 50).await;
    assert_eq!(no_matches["total"], 0);
    assert_eq!(no_matches["previous_offset"], 0);
    assert!(read(0, 50).await["previous_offset"].is_null());
}

#[tokio::test]
async fn catalog_is_revision_scoped_and_matches_active_ids_and_codes() {
    let (_tmp, app, viewer) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let now = chrono::Utc::now().timestamp() - 3;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [now - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let publish = async |path: &str, payload: Value| {
        api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(Body::from(payload.to_string())).unwrap()).await.unwrap().status()
    };
    let read = async |suffix: &str| {
        let response = api.clone().oneshot(Request::get(format!("/api/characters/1/quest-catalog{suffix}"))
            .header("cookie", format!("sroster_session={viewer}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 32768).await.unwrap();
        (status, serde_json::from_slice::<Value>(&bytes).unwrap())
    };
    let rev = "a".repeat(64);
    let rule_rev = "c".repeat(64);
    let session = "1".repeat(32);
    let report = |at, revision: Option<&str>| json!({
        "server":"Legion","name":"Blade","at":at,"version":1,"level":114,"quest_catalog_revision":revision,
        "game_session":session,"game_locale":56,
        "profile":"Hunt","bot_controls":true,"quest_rules_revision":revision.map(|_| rule_rev.as_str()),
        "quest_rules_edit":true,"quest_rules_bulk":true,
        "activity":{"quests":[
            {"id":44,"name":"Fixture","code":"Q_ALPHA","npcs":[],"completed":false},
            {"id":71,"name":"Fixture","code":"Q_OTHER","npcs":[],"completed":false},
            {"id":124,"name":"Q_NEW","code":"Q_NEW","npcs":[],"completed":false}
        ]}
    });
    let quests = json!([
        {"id":0,"code":"Q_GACHA","name":"Zulu fixture","level":0,"npcs":[],"monsters":[]},
        {"id":44,"code":"Q_ALPHA","name":"Alpha fixture İZCİ","level":120,
            "npcs":[{"code":"NPC_TEST_I","name":"Quest Manager IŞIK"}],
            "monsters":[{"code":"MOB_TEST","name":"Test Shade I\u{0307}NCİ"}],
            "notice":"◆ Objective\nFind the fixture.\n\n◆ Reward\n100 gold"},
        {"id":71,"code":"Q_LOCAL","name":"Third fixture","level":115,"npcs":[],"monsters":[]}
    ]);
    let frame = |at, revision: &str, quests: Value| json!({
        "server":"Legion","name":"Blade","at":at,"revision":revision,"quests":quests,
    });
    assert_eq!(read("").await.1["status"], "unavailable");
    assert_eq!(publish("/v1/quest-catalog", frame(now, &rev, quests.clone())).await, 409);
    assert_eq!(publish("/v1/report", report(now, Some(&rev))).await, 204);
    assert_eq!(read("").await.1["status"], "waiting");
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut connect = format!("ws://{address}/api/live").into_client_request().unwrap();
    connect.headers_mut().insert("origin", app.origin.parse().unwrap());
    connect.headers_mut().insert("cookie", format!("sroster_session={viewer}").parse().unwrap());
    let (mut socket, _) = connect_async(connect).await.unwrap();
    let first = tokio::time::timeout(Duration::from_secs(3), socket.next()).await.unwrap().unwrap().unwrap();
    let roster: Value = serde_json::from_str(first.to_text().unwrap()).unwrap();
    assert_eq!(roster["type"], "roster");
    socket.send(Message::Text(json!({"type":"subscribe","views":[{"topic":"quest_catalog","character":1}]}).to_string().into()))
        .await.unwrap();
    assert_eq!(next_marker(&mut socket).await, json!({"status":"waiting","revision":rev,"fresh":false,
        "rules_revision":null,"edit_profile":null,"bulk_selection":false,"script_version":null,"search_locale":"tr"}));

    assert_eq!(publish("/v1/quest-catalog", frame(now, &"b".repeat(64), quests.clone())).await, 409);
    assert_eq!(publish("/v1/quest-catalog", frame(now, &rev, quests.clone())).await, 204);
    let definitions = next_marker(&mut socket).await;
    assert_eq!(definitions["status"], "ready");
    assert!(definitions["rules_revision"].is_null());
    assert!(definitions.get("rows").is_none());
    assert_eq!(publish("/v1/quest-catalog", frame(now, &rev, quests.clone())).await, 204);
    assert_eq!(publish("/v1/quest-catalog", frame(now, &rev, json!([]))).await, 409);
    let first = read("?sort=level&direction=desc&limit=1").await.1;
    assert_eq!(first["rows"][0]["id"], 44);
    assert_eq!(first["next_offset"], 1);
    assert_eq!(read("?limit=2").await.1["rows"][0]["id"], 0);
    assert_eq!(read("?q=quest%20manager").await.1["total"], 1);
    assert_eq!(read("?q=TEST%20SHADE").await.1["total"], 1);
    assert_eq!(read("?q=izci").await.1["rows"][0]["name"], "Alpha fixture İZCİ");
    assert_eq!(read("?q=%C4%B1%C5%9F%C4%B1k").await.1["rows"][0]["npcs"][0]["name"], "Quest Manager IŞIK");
    assert_eq!(read("?q=i%C5%9Fik").await.1["total"], 0);
    assert_eq!(read("?q=inci").await.1["rows"][0]["monsters"][0]["name"], "Test Shade I\u{0307}NCİ");
    assert_eq!(read("?q=npc_test_i").await.1["total"], 1);
    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.game_locale',22) WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    assert!(next_marker(&mut socket).await["search_locale"].is_null());
    assert_eq!(read("?q=i%C5%9Fik").await.1["total"], 1);
    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.game_locale',56) WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    assert_eq!(next_marker(&mut socket).await["search_locale"], "tr");
    let active = read("?active=true").await.1;
    assert_eq!(active["total"], 1);
    assert_eq!(active["rows"][0]["id"], 44);
    assert!(active["rows"][0].get("notice").is_none());
    assert_eq!(read("?active=true&quest_id=44").await.1["rows"], json!([quests[1]]));
    assert_eq!(read("?active=true&quest_id=71").await.1["rows"], json!([]));
    assert_eq!(read("?active=true&quest_id=124").await.1["rows"], json!([]));
    assert_eq!(read("?quest_id=0").await.1["rows"], json!([quests[0]]));
    assert_eq!(read("?quest_id=44&selection=true").await.0, 400);
    assert_eq!(read("?limit=0").await.0, 400);
    let mut rules = vec![
        json!({"id":0,"code":"Q_GACHA","enabled":false,"return_scroll":false,"has_script":true}),
        json!({"id":44,"code":"Q_ALPHA","enabled":true,"return_scroll":false,"has_script":null}),
        json!({"id":71,"code":"Q_WRONG","enabled":false,"return_scroll":true,"has_script":false}),
    ];
    // Exercise the publisher body limit with a production-sized personal rule frame.
    rules.extend((100..848).map(|id| json!({"id":id,"code":format!("Q_NATIVE_QUEST_FIXTURE_{id}"),
        "enabled":false,"return_scroll":false,"has_script":false})));
    let rules = Value::Array(rules);
    assert!(rules.to_string().len() > 65536);
    let rule_frame = |rows| json!({"server":"Legion","name":"Blade","at":now,"revision":rule_rev,"rows":rows});
    let mut private = rules.clone();
    private[0]["script"] = json!("local-only-fixture");
    assert_eq!(publish("/v1/quest-rules", rule_frame(private)).await, 422);
    assert_eq!(publish("/v1/quest-rules", rule_frame(rules.clone())).await, 204);
    let read_only = next_marker(&mut socket).await;
    assert_eq!(read_only["rules_revision"], rule_rev);
    assert!(read_only["edit_profile"].is_null());
    assert!(read_only["script_version"].is_null());
    assert_eq!(publish("/v1/quest-rules", rule_frame(json!([]))).await, 409);
    let script_id = "d".repeat(64);
    let choices = json!([{ "id":script_id,"label":"Quest return / Çoban" }]);
    let mut script_frame = rule_frame(rules.clone());
    script_frame["script_catalog"] = json!({"profile":"Other","choices":choices});
    assert_eq!(publish("/v1/quest-rules", script_frame.clone()).await, 409);
    script_frame["script_catalog"]["profile"] = json!("Hunt");
    let mut private_choice = script_frame.clone();
    private_choice["script_catalog"]["choices"][0]["path"] = json!("C:/Local fixture/quest.txt");
    assert_eq!(publish("/v1/quest-rules", private_choice).await, 422);
    assert_eq!(publish("/v1/quest-rules", script_frame.clone()).await, 204);
    assert!(tokio::time::timeout(Duration::from_millis(125), next_marker(&mut socket)).await.is_err());
    let saved = read("?sort=enabled&direction=desc").await.1;
    assert_eq!(saved["rows"][0]["id"], 44);
    assert_eq!(saved["rows"][1]["automation"]["has_script"], true);
    assert!(saved["rows"][2]["automation"].is_null());
    assert!(saved["edit_profile"].is_null());
    assert!(saved["script_choices"].is_null());
    assert_eq!(saved["bulk_selection"], false);
    assert_eq!(read("?selection=true").await.0, 409);
    let active_read = read("?active=true&quest_id=44").await.1;
    assert_eq!(active_read["rows"][0]["automation"]["enabled"], true);
    assert!(active_read["edit_profile"].is_null());
    assert!(active_read["script_choices"].is_null());
    let queue = async |targets: Value| api.clone().oneshot(Request::post("/api/characters/1/commands")
        .header("cookie", format!("sroster_session={viewer}"))
        .header("x-csrf-token", "fixture-csrf")
        .header("content-type", "application/json")
        .body(Body::from(json!({"action":"edit_quest_rules","request_id":uuid::Uuid::new_v4(),"parameters":{
            "profile":"Hunt","catalog_revision":rev,"expected_revision":rule_rev,"quests":targets,
            "changes":{"enabled":true,"return_scroll":true},
        }}).to_string())).unwrap()).await.unwrap().status();
    let targets = json!([{"id":0,"code":"Q_GACHA"},{"id":44,"code":"Q_ALPHA"}]);
    assert_eq!(queue(targets.clone()).await, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    let editable = next_marker(&mut socket).await;
    assert_eq!(read("").await.1["edit_profile"], "Hunt");
    assert_eq!(read("").await.1["script_choices"], choices);
    let active_play = read("?active=true&quest_id=44").await.1;
    assert_eq!(active_play["edit_profile"], "Hunt");
    assert_eq!(active_play["script_choices"], choices);
    assert!(editable["script_version"].is_string());
    assert!(editable.get("script_choices").is_none());
    for key in ["status", "revision", "rules_revision", "fresh", "edit_profile", "bulk_selection", "script_version"] {
        assert_eq!(editable[key], active_play[key]);
    }
    let (status, selection) = read("?selection=true&q=fixture&limit=1&sort=id&direction=desc").await;
    assert_eq!(status, 200);
    assert_eq!(selection["bulk_selection"], true);
    assert_eq!(selection["total"], 2);
    assert!(selection["next_offset"].is_null());
    assert!(selection["previous_offset"].is_null());
    assert_eq!(selection["rows"][0]["id"], 44);
    assert_eq!(selection["rows"][1]["id"], 0);
    assert!(selection["rows"][0].get("npcs").is_none());
    assert_eq!(read("?selection=true&q=Quest%20Manager").await.1["total"], 1);
    assert_eq!(read("?selection=true&q=izci").await.1["rows"][0]["id"], 44);
    assert_eq!(queue(json!([{"id":71,"code":"Q_LOCAL"}])).await, 409);
    assert_eq!(queue(json!([{"id":0,"code":"Q_GACHA"},{"id":0,"code":"Q_GACHA"}])).await, 400);
    assert_eq!(queue(targets.clone()).await, 202);
    let claim = async || api.clone().oneshot(Request::post("/v1/commands/next")
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(json!({"server":"Legion","name":"Blade"}).to_string())).unwrap()).await.unwrap();
    let claimed = claim().await;
    assert_eq!(claimed.status(), 200);
    let claimed: Value = serde_json::from_slice(&to_bytes(claimed.into_body(), 32768).await.unwrap()).unwrap();
    assert_eq!(claimed["command"]["action"], "edit_quest_rules");
    assert_eq!(claimed["command"]["parameters"]["quests"], targets);
    let queue_ids = async |ids: Value| api.clone().oneshot(Request::post("/api/characters/1/commands")
        .header("cookie", format!("sroster_session={viewer}"))
        .header("x-csrf-token", "fixture-csrf")
        .header("content-type", "application/json")
        .body(Body::from(json!({"action":"edit_quest_rules","request_id":uuid::Uuid::new_v4(),"parameters":{
            "profile":"Hunt","catalog_revision":rev,"expected_revision":rule_rev,"quest_ids":ids,
            "changes":{"enabled":true,"return_scroll":true},
        }}).to_string())).unwrap()).await.unwrap().status();
    assert_eq!(queue_ids(json!([71])).await, 409);
    assert_eq!(queue_ids(json!([0,0])).await, 400);
    assert_eq!(queue_ids(json!([44,0])).await, 202);
    let compact = claim().await;
    let compact: Value = serde_json::from_slice(&to_bytes(compact.into_body(), 32768).await.unwrap()).unwrap();
    assert_eq!(compact["command"]["parameters"]["quest_ids"], json!([0,44]));
    assert!(compact["command"]["parameters"].get("quests").is_none());
    let queue_script = async |script: Value| api.clone().oneshot(Request::post("/api/characters/1/commands")
        .header("cookie", format!("sroster_session={viewer}"))
        .header("x-csrf-token", "fixture-csrf")
        .header("content-type", "application/json")
        .body(Body::from(json!({"action":"edit_quest_rules","request_id":uuid::Uuid::new_v4(),"parameters":{
            "profile":"Hunt","catalog_revision":rev,"expected_revision":rule_rev,"quests":[{"id":0,"code":"Q_GACHA"}],
            "script":script,
        }}).to_string())).unwrap()).await.unwrap().status();
    let local = json!({"kind":"local","id":script_id});
    assert_eq!(queue_script(json!({"kind":"local","id":"other"})).await, 400);
    assert_eq!(queue_script(json!({"kind":"local","id":"e".repeat(64)})).await, 409);
    assert_eq!(queue_script(local.clone()).await, 202);
    script_frame["script_catalog"]["choices"] = json!([]);
    assert_eq!(publish("/v1/quest-rules", script_frame).await, 204);
    let changed = next_marker(&mut socket).await;
    assert_eq!(changed["rules_revision"], editable["rules_revision"]);
    assert_ne!(changed["script_version"], editable["script_version"]);
    let expired_choice = api.clone().oneshot(Request::post("/v1/commands/next")
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(json!({"server":"Legion","name":"Blade"}).to_string())).unwrap()).await.unwrap();
    let body: Value = serde_json::from_slice(&to_bytes(expired_choice.into_body(), 32768).await.unwrap()).unwrap();
    assert!(body["command"].is_null());
    assert_eq!(queue_script(local).await, 409);
    assert_eq!(queue_script(json!({"kind":"clear"})).await, 202);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='read' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    assert_eq!(next_marker(&mut socket).await, read_only);
    let downgraded = claim().await;
    let body: Value = serde_json::from_slice(&to_bytes(downgraded.into_body(), 32768).await.unwrap()).unwrap();
    assert!(body["command"].is_null());
    assert!(read("?active=true&quest_id=44").await.1["edit_profile"].is_null());
    let observe = |sequence, rows: Value| json!({"server":"Legion","name":"Blade","at":now,
        "game_session":session,"sequence":sequence,"teleport":0,"observed_at":now+1,"quests":{"rows":rows}});
    let correct = json!([{"id":71,"code":"Q_LOCAL","name":"Native live quest","npcs":[]}]);
    assert_eq!(publish("/v1/telemetry/live", observe(1, correct)).await, 204);
    assert_eq!(read("?active=true&quest_id=71").await.1["rows"], json!([quests[2]]));
    assert_eq!(read("?active=true&quest_id=44").await.1["rows"], json!([]));
    let wrong = json!([{"id":71,"code":"Q_OTHER","name":"Different active quest","npcs":[]}]);
    assert_eq!(publish("/v1/telemetry/live", observe(2, wrong)).await, 204);
    assert_eq!(read("?active=true").await.1["rows"], json!([]));
    assert_eq!(publish("/v1/telemetry/live", observe(3, Value::Null)).await, 204);
    assert_eq!(read("?active=true").await.1["rows"], json!([]));
    assert_eq!(read("?quest_id=44").await.1["rows"][0]["id"], 44);
    assert_eq!(publish("/v1/events", json!({"server":"Legion","name":"Blade","at":now,"events":[
        {"id":uuid::Uuid::new_v4(),"at":now+1,"kind":"game_disconnect","disconnect_session":session}
    ]})).await, 204);
    let disconnected = next_marker(&mut socket).await;
    assert_eq!(disconnected["status"], "ready");
    assert_eq!(disconnected["fresh"], false);
    let cached = read("?quest_id=44").await.1;
    assert_eq!(cached["fresh"], false);
    assert_eq!(cached["rows"][0]["id"], 44);
    assert_eq!(publish("/v1/report", report(now + 1, None)).await, 204);
    assert_eq!(next_marker(&mut socket).await["status"], "unavailable");
    assert_eq!(read("").await.1["status"], "unavailable");
    assert_eq!(publish("/v1/quest-catalog", frame(now, &rev, quests)).await, 409);
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    assert!(next_marker(&mut socket).await.is_null());
    assert_eq!(read("").await.0, 404);
    assert_eq!(read("?quest_id=44").await.0, 404);
    server.abort();
}

#[test]
fn compact_targets_fit_the_publisher_response_and_require_its_capability() {
    let boundary = u32::MAX - MAX_QUESTS as u32;
    let ids: Vec<_> = (boundary + 1..=u32::MAX).rev().collect();
    let mut request = json!({
        "profile":"Hunt", "catalog_revision":"a".repeat(64), "expected_revision":"b".repeat(64),
        "quest_ids":ids, "changes":{"enabled":true},
    });
    let edit = rules::Edit::parse(request.clone()).unwrap();
    let encoded = serde_json::to_string(&json!({"command":{"parameters":edit}})).unwrap();
    assert!(encoded.len() < 96 * 1024);
    let mut report = json!({"profile":"Hunt","quest_rules_edit":true,
        "quest_catalog_revision":"a".repeat(64),"quest_rules_revision":"b".repeat(64)});
    assert!(!edit.matches(&report));
    report["quest_rules_bulk"] = json!(true);
    assert!(edit.matches(&report));
    request["quest_ids"].as_array_mut().unwrap().push(json!(boundary));
    assert!(rules::Edit::parse(request.clone()).is_err());
    request["quest_ids"] = json!([0]);
    request["quests"] = json!([]);
    assert!(rules::Edit::parse(request).is_err());
}
