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
            if frame["view"]["topic"] == "pick_rule_catalog" {
                assert_eq!(frame["view"]["character"], 1);
                return frame["data"].clone();
            }
        }
        panic!("Pick Filter subscription closed");
    }).await.unwrap()
}

#[tokio::test]
async fn pick_rule_marker_tracks_committed_catalog_and_scoped_edit_eligibility() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let digest = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 6;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let publish = async |path: &str, value: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}")).header("content-type", "application/json")
        .body(Body::from(value.to_string())).unwrap()).await.unwrap().status();
    let read = async |suffix: &str| {
        let response = api.clone().oneshot(Request::get(format!("/api/characters/1/pick-rules{suffix}"))
            .header("cookie", format!("sroster_session={friend}")).body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 65_536).await.unwrap()).unwrap()
    };
    let session = "a".repeat(32);
    let personal = "b".repeat(64);
    let shared = "c".repeat(64);
    let report = |time, source: &str, revision: &str| json!({"version":1,"server":"Legion","name":"Blade","at":time,
        "level":114,"game_session":session,"game_account_id":17,"profile":"Hunt","bot_controls":true,
        "pick_rules_source":source,"pick_rules_revision":revision,"pick_rules_ez":true,"pick_rules_edit":true,
        "pick_rules_sound_edit":true});
    let frame = |time, source: &str, revision: &str, choices: Value| json!({"server":"Legion","name":"Blade","at":time,
        "source":source,"revision":revision,"rows":[{"id":17,"name":"I\u{0307}NCİ IŞIK","code":"ITEM_FIXTURE_I","ez_group":"weapons","has_sound":false,
        "pick":false,"pet_pick":false,"sell":false,"store":false,"store_guild":false}],
        "sound_catalog":{"profile":"Hunt","choices":choices}});
    assert_eq!(publish("/v1/report", report(at, "personal", &personal)).await, 204);

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut connect = format!("ws://{address}/api/live").into_client_request().unwrap();
    connect.headers_mut().insert("origin", app.origin.parse().unwrap());
    connect.headers_mut().insert("cookie", format!("sroster_session={friend}").parse().unwrap());
    let (mut socket, _) = connect_async(connect).await.unwrap();
    socket.send(Message::Text(json!({"type":"subscribe","views":[{"topic":"pick_rule_catalog","character":1}]}).to_string().into()))
        .await.unwrap();
    let waiting = next_marker(&mut socket).await;
    assert_eq!(waiting["revision"], personal);
    assert_eq!(waiting["status"], "waiting");
    assert_eq!(waiting["ez_status"], "waiting");
    assert_eq!(waiting["editable"], false);

    let sounds = json!([{"id":"d".repeat(64),"label":"Rare pickup"}]);
    assert_eq!(publish("/v1/pick-rules", frame(at, "personal", &personal, sounds.clone())).await, 204);
    let ready = next_marker(&mut socket).await;
    let page = read("?q=17").await;
    assert_eq!(page["rows"][0]["id"], 17);
    assert_eq!(page["sound_choices"], sounds);
    assert_eq!(ready["ez_status"], "ready");
    assert_eq!(ready["editable"], true);
    assert!(ready.get("rows").is_none());
    for field in ["status", "revision", "source", "fresh", "edit_profile", "selection_limit"] {
        assert_eq!(ready[field], page[field]);
    }
    let ez = read("/ez").await;
    assert_eq!(ez["status"], ready["ez_status"]);
    assert_eq!(ez["revision"], ready["revision"]);
    assert_eq!(ez["groups"][1]["matched"], 1);

    assert_eq!(publish("/v1/pick-rules", frame(at, "personal", &personal, json!([]))).await, 204);
    let changed = next_marker(&mut socket).await;
    assert_eq!(changed["revision"], ready["revision"]);
    assert!(changed["sound_version"].is_string());
    assert_ne!(changed["sound_version"], ready["sound_version"]);
    assert_eq!(read("").await["sound_choices"], json!([]));

    let mut localized_report = report(at + 1, "personal", &personal);
    localized_report["game_locale"] = json!(56);
    assert_eq!(publish("/v1/report", localized_report).await, 204);
    let localized = next_marker(&mut socket).await;
    assert_eq!(localized["revision"], ready["revision"]);
    assert_eq!(localized["search_locale"], "tr");
    let selection = read("?q=inci&selection=true").await;
    assert_eq!(selection["search_locale"], "tr");
    assert_eq!(selection["rows"][0]["name"], "I\u{0307}NCİ IŞIK");
    assert_eq!(read("?q=%C4%B1%C5%9F%C4%B1k").await["rows"][0]["id"], 17);
    assert_eq!(read("?q=i%C5%9Fik").await["rows"], json!([]));
    assert_eq!(read("?q=item_fixture_i").await["rows"][0]["id"], 17);

    assert_eq!(publish("/v1/events", json!({"server":"Legion","name":"Blade","at":at+1,"events":[
        {"id":uuid::Uuid::new_v4(),"at":at+2,"kind":"game_disconnect","disconnect_session":session}
    ]})).await, 204);
    let stale = next_marker(&mut socket).await;
    assert_eq!(stale["status"], "ready");
    assert_eq!(stale["fresh"], false);
    assert_eq!(stale["editable"], false);
    assert!(stale["sound_version"].is_null());
    assert!(read("/ez").await["edit_profile"].is_null());

    assert_eq!(publish("/v1/report", report(at + 2, "locale_shared", &shared)).await, 204);
    let hidden = next_marker(&mut socket).await;
    assert_eq!(hidden["status"], "unavailable");
    assert_eq!(hidden["ez_status"], "unavailable");
    assert!(hidden["revision"].is_null());
    assert_eq!(publish("/v1/pick-rules/shared", frame(at + 2, "locale_shared", &shared, json!([]))).await, 204);
    assert!(tokio::time::timeout(Duration::from_millis(125), next_marker(&mut socket)).await.is_err());
    assert_eq!(read("").await["rows"], json!([]));

    app.db(|db| { db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?; Ok(()) }).await.unwrap();
    app.notify();
    assert!(next_marker(&mut socket).await.is_null());
    server.abort();
}

#[tokio::test]
async fn locale_shared_rules_require_both_ownership_and_an_explicit_current_source() {
    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let owner_hash = auth::digest(&owner);
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 6;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1", [at - 1])?;
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [owner_hash])?;
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let personal = "a".repeat(64);
    let shared = "b".repeat(64);
    let report = |offset, source, revision: Option<&str>| json!({"version":1,"server":"Legion","name":"Blade","at":at+offset,
        "level":114,"profile":"Hunt","bot_controls":true,"pick_rules_edit":true,"pick_rules_ez":true,
        "pick_rules_source":source,"pick_rules_revision":revision});
    let frame = |offset, source, revision| json!({"server":"Legion","name":"Blade","at":at+offset,"source":source,"revision":revision,
        "rows":[{"id":17,"ez_group":"weapons","pick":false,"pet_pick":false,"sell":false,"store":false,"store_guild":false}]});
    let push = async |path: &str, value: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json").body(Body::from(value.to_string())).unwrap()).await.unwrap();
    let get = async |session: &str, path: &str| {
        let response = api.clone().oneshot(Request::get(path).header("cookie", format!("sroster_session={session}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        let body = to_bytes(response.into_body(), 24_000).await.unwrap();
        serde_json::from_slice::<Value>(&body).unwrap()
    };
    let write = async |session: &str, path: &str, value: Value| api.clone().oneshot(Request::post(path)
        .header("cookie", format!("sroster_session={session}")).header("x-csrf-token", "fixture-csrf")
        .header("content-type", "application/json").body(Body::from(value.to_string())).unwrap()).await.unwrap();
    let queue = |edit| json!({"action":EDIT_ACTION,"request_id":uuid::Uuid::new_v4(),"parameters":edit});
    let edit = json!({"profile":"Hunt","expected_revision":shared,"scope":"locale_shared","item_ids":[17],"changes":{"pick":true}});
    let preview = json!({"profile":"Hunt","expected_revision":shared,"scope":"locale_shared","groups":{"weapons":["pick"]}});
    let path = "/api/characters/1/pick-rules";
    let ez = "/api/characters/1/pick-rules/ez";
    let commands = "/api/characters/1/commands";
    let claim_target = json!({"server":"Legion","name":"Blade"});

    assert_eq!(push("/v1/report", report(0,"personal",Some(&personal))).await.status(), 204);
    assert_eq!(push("/v1/pick-rules", frame(0,"personal",&personal)).await.status(), 204);
    assert_eq!(get(&friend,path).await["rows"][0]["id"], 17);
    assert_eq!(push("/v1/report", report(1,"locale_shared",None)).await.status(), 204);
    let unknown = get(&owner,path).await;
    assert_eq!(unknown["source"], "locale_shared");
    assert_eq!(unknown["status"], "unavailable");
    assert_eq!(unknown["rows"], json!([]));

    assert_eq!(push("/v1/report", report(2,"locale_shared",Some(&shared))).await.status(), 204);
    assert_eq!(get(&owner,path).await["status"], "waiting");
    assert_eq!(push("/v1/pick-rules", frame(2,"personal",&shared)).await.status(), 409);
    assert_eq!(push("/v1/pick-rules", frame(2,"locale_shared",&shared)).await.status(), 400);
    assert_eq!(push("/v1/pick-rules/shared", frame(2,"locale_shared",&shared)).await.status(), 204);
    assert_eq!(get(&owner,path).await["edit_profile"], "Hunt");
    assert_eq!(get(&owner,ez).await["source"], "locale_shared");
    assert_eq!(get(&friend,path).await["rows"], json!([]));
    assert_eq!(get(&friend,ez).await["groups"], json!([]));
    assert_eq!(write(&friend,commands,queue(edit.clone())).await.status(), 409);
    assert_eq!(write(&friend,ez,preview.clone()).await.status(), 409);
    assert_eq!(write(&owner,ez,preview).await.status(), 200);

    let mut wrong_scope = edit.clone();
    wrong_scope.as_object_mut().unwrap().remove("scope");
    assert_eq!(write(&owner,commands,queue(wrong_scope)).await.status(), 409);
    let accepted = write(&owner,commands,queue(edit.clone())).await;
    assert_eq!(accepted.status(), 202);
    let receipt: Value = serde_json::from_slice(&to_bytes(accepted.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(get(&friend,commands).await["commands"], json!([]));
    let by_id = format!("/api/commands/receipts?ids={}",receipt["id"].as_str().unwrap());
    assert_eq!(get(&friend,&by_id).await["commands"], json!([]));
    let claim = push("/v1/commands/next", claim_target.clone()).await;
    let claim: Value = serde_json::from_slice(&to_bytes(claim.into_body(), 4000).await.unwrap()).unwrap();
    assert_eq!(claim["command"]["parameters"]["scope"], "locale_shared");
    assert_eq!(write(&owner,commands,queue(edit)).await.status(), 202);
    assert_eq!(push("/v1/report", report(3,"personal",Some(&shared))).await.status(), 204);
    assert_eq!(get(&friend,path).await["rows"], json!([]));
    assert_eq!(push("/v1/pick-rules", frame(3,"personal",&shared)).await.status(), 409);
    let claim = push("/v1/commands/next", claim_target).await;
    let claim: Value = serde_json::from_slice(&to_bytes(claim.into_body(), 4000).await.unwrap()).unwrap();
    assert!(claim["command"].is_null());
}

#[tokio::test]
async fn sound_choices_are_private_and_rechecked_at_claim() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let digest = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 3;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let publisher = async |path: &str, value: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}")).header("content-type", "application/json")
        .body(Body::from(value.to_string())).unwrap()).await.unwrap();
    let revision = "a".repeat(64);
    let choice = "b".repeat(64);
    let choices = json!([{"id":choice,"label":"Rare pickup"}]);
    let rows = json!([{"id":2,"has_sound":true,"drop":false},{"id":3,"has_sound":false,"drop":false},{"id":4,"drop":false}]);
    let report = |at| json!({"version":1,"server":"Legion","name":"Blade","at":at,"level":114,
        "profile":"Hunt","bot_controls":true,"pick_rules_revision":revision,"pick_rules_edit":true,"pick_rules_sound_edit":true});
    let frame = |at, profile: &str, choices: Value| json!({"server":"Legion","name":"Blade","at":at,
        "revision":revision,"rows":rows,"sound_catalog":{"profile":profile,"choices":choices}});
    let queue = async |parameters: Value| api.clone().oneshot(Request::post("/api/characters/1/commands")
        .header("cookie", format!("sroster_session={friend}")).header("x-csrf-token", "fixture-csrf")
        .header("content-type", "application/json")
        .body(Body::from(json!({"action":EDIT_ACTION,"request_id":uuid::Uuid::new_v4(),"parameters":parameters}).to_string())).unwrap())
        .await.unwrap().status();
    let read = async || {
        let response = api.clone().oneshot(Request::get("/api/characters/1/pick-rules")
            .header("cookie", format!("sroster_session={friend}")).body(Body::empty()).unwrap()).await.unwrap();
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 65536).await.unwrap()).unwrap()
    };
    let parameters = |items: Value, sound: Value| json!({"profile":"Hunt","expected_revision":revision,"item_ids":items,"sound":sound});
    let mut assign = parameters(json!([3,2]), json!({"kind":"assign","id":choice}));
    assign["changes"] = json!({"drop":true});
    assert_eq!(publisher("/v1/report", report(at)).await.status(), 204);
    assert_eq!(publisher("/v1/pick-rules", frame(at, "Other", choices.clone())).await.status(), 409);
    assert_eq!(publisher("/v1/pick-rules", frame(at, "Hunt", choices.clone())).await.status(), 204);
    assert_eq!(read().await["rows"][0]["has_sound"], true);
    assert!(read().await["sound_choices"].is_null());
    assert_eq!(queue(assign.clone()).await, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read().await["sound_choices"], choices);
    for rejected in [
        parameters(json!([2]), json!({"kind":"assign","id":"not-an-id"})),
        parameters(json!([2]), json!({"kind":"assign","id":choice,"path":"host.wav"})),
        parameters(json!([2]), json!({"kind":"clear","path":"host.wav"})),
    ] {
        assert_eq!(queue(rejected).await, 400);
    }
    for rejected in [
        parameters(json!([2]), json!({"kind":"assign","id":"c".repeat(64)})),
        parameters(json!([2,4]), json!({"kind":"clear"})),
        parameters(json!([3]), json!({"kind":"clear"})),
    ] {
        assert_eq!(queue(rejected).await, 409);
    }
    let claim = async || {
        let response = publisher("/v1/commands/next", json!({"server":"Legion","name":"Blade"})).await;
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 65536).await.unwrap()).unwrap()["command"].clone()
    };
    assert_eq!(queue(assign.clone()).await, 202);
    let delivered = claim().await;
    assign["item_ids"] = json!([2,3]);
    assert_eq!(delivered["parameters"], assign);
    assert_eq!(queue(assign.clone()).await, 202);
    assert_eq!(publisher("/v1/report", report(at + 1)).await.status(), 204);
    assert_eq!(publisher("/v1/pick-rules", frame(at + 1, "Hunt", json!([]))).await.status(), 204);
    assert_eq!(read().await["sound_choices"], json!([]));
    assert!(claim().await.is_null());
    assert_eq!(queue(assign).await, 409);
    let clear = parameters(json!([2]), json!({"kind":"clear"}));
    assert_eq!(queue(clear.clone()).await, 202);
    assert_eq!(claim().await["parameters"], clear);
}

#[tokio::test]
async fn ez_groups_preview_and_queue_the_same_revision_with_quest_storage_untouched() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let digest = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 4;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let publisher = async |path: &str, body: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}")).header("content-type", "application/json")
        .body(Body::from(body.to_string())).unwrap()).await.unwrap();
    let browser = async |path: &str, body: Option<Value>| {
        let req = if let Some(body) = body {
            Request::post(path).header("x-csrf-token", "fixture-csrf").header("content-type", "application/json")
                .body(Body::from(body.to_string()))
        } else {
            Request::get(path).body(Body::empty())
        }.unwrap();
        let (mut parts, body) = req.into_parts();
        parts.headers.insert("cookie", format!("sroster_session={friend}").parse().unwrap());
        let response = api.clone().oneshot(Request::from_parts(parts, body)).await.unwrap();
        let status = response.status();
        let raw = to_bytes(response.into_body(), 65536).await.unwrap();
        (status, serde_json::from_slice::<Value>(&raw).unwrap_or(Value::Null))
    };
    let path = "/api/characters/1/pick-rules/ez";
    let revision = "d".repeat(64);
    let mut report = json!({"version":1,"server":"Legion","name":"Blade","at":at,"level":114,"profile":"Hunt",
        "bot_controls":false,"pick_rules_revision":revision,"pick_rules_edit":true,"pick_rules_ez":true});
    let rows = json!([
        {"id":1,"ez_group":"hp","pick":false,"pet_pick":true,"sell":true,"store":true,"store_guild":false},
        {"id":2,"ez_group":"hp","pick":true,"pet_pick":false,"sell":false,"store":false,"store_guild":false},
        {"id":3,"ez_group":"quest","pick":false,"pet_pick":false,"sell":false,"store":true,"store_guild":true},
        {"id":4,"ez_group":"stones","pick":false,"pet_pick":false,"sell":false,"store_guild":false},
        {"id":5,"name":"Unknown group","pick":true}
    ]);
    let parameters = |groups: Value| json!({"profile":"Hunt","expected_revision":revision,"groups":groups});
    let staged = parameters(json!({"hp":["pick"],"quest":["pet_pick"]}));
    let enqueue = async |p: Value| browser("/api/characters/1/commands", Some(json!({
        "action":EDIT_ACTION,"request_id":uuid::Uuid::new_v4(),"parameters":p
    }))).await.0;
    assert_eq!(browser(path, None).await.1["status"], "unavailable");
    assert_eq!(publisher("/v1/report", report.clone()).await.status(), 204);
    assert_eq!(browser(path, None).await.1["status"], "waiting");
    assert_eq!(publisher("/v1/pick-rules", json!({"server":"Legion","name":"Blade","at":at,
        "revision":revision,"rows":rows})).await.status(), 204);
    let sampled = browser(path, None).await.1;
    assert!(sampled["edit_profile"].is_null());
    let summary = |key: &str| sampled["groups"].as_array().unwrap().iter()
        .find(|group| group["key"] == key).unwrap().clone();
    assert_eq!(summary("hp")["matched"], 2);
    assert_eq!(summary("quest")["flags"], json!(["pick","pet_pick","sell"]));
    assert_eq!(summary("stones")["complete"], false);
    assert_eq!(summary("weapons")["matched"], 0);
    assert_eq!(browser(path, Some(staged.clone())).await.0, 409);
    assert_eq!(enqueue(staged.clone()).await, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    let (status, preview) = browser(path, Some(staged.clone())).await;
    assert_eq!(status, 200);
    assert_eq!(preview, json!({"changed":2,"groups":[
        {"group":"hp","matched":2,"changed":1,"on":["pick"],"off":["pet_pick","sell","store","store_guild"]},
        {"group":"quest","matched":1,"changed":1,"on":["pet_pick"],"off":["pick","sell"]}
    ]}));
    assert_eq!(browser("/api/characters/1/pick-rules?ez_group=hp", None).await.1["total"], 2);
    for invalid in [json!({"quest":["store"]}),json!({"hp":["pick","pick"]}),json!({"hp":[]}),json!({"all":["pick"]})] {
        assert_eq!(enqueue(parameters(invalid)).await, 400);
    }
    for incomplete in [json!({"stones":["pick"]}),json!({"weapons":["pick"]})] {
        assert_eq!(enqueue(parameters(incomplete)).await, 409);
    }
    let claim = async || {
        let response = publisher("/v1/commands/next", json!({"server":"Legion","name":"Blade"})).await;
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 65536).await.unwrap()).unwrap()["command"].clone()
    };
    assert_eq!(enqueue(staged.clone()).await, 202);
    assert_eq!(claim().await["parameters"], staged);
    assert_eq!(enqueue(staged.clone()).await, 202);
    report["at"] = json!(at + 1);
    report["pick_rules_ez"] = json!(false);
    assert_eq!(publisher("/v1/report", report).await.status(), 204);
    assert!(claim().await.is_null());
    assert_eq!(enqueue(staged).await, 409);
    assert_eq!(browser("/api/characters/1/pick-rules?ez_group=hp", None).await.0, 409);
}

#[tokio::test]
async fn item_rules_follow_report_revision_and_current_character_access() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 3;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, body: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(body.to_string())).unwrap()).await.unwrap().status();
    let read = async |suffix: &str| {
        let result = api.clone().oneshot(Request::get(format!("/api/characters/1/pick-rules{suffix}"))
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        let status = result.status();
        let body = to_bytes(result.into_body(), 32_000).await.unwrap();
        (status, serde_json::from_slice::<Value>(&body).unwrap())
    };
    let revision = "a".repeat(64);
    let second = "b".repeat(64);
    let report = |at, revision: Option<&str>| json!({"server":"Legion","name":"Blade","at":at,
        "version":1,"level":114,"pick_rules_revision":revision});
    let frame = |at, revision: &str, rows| json!({"server":"Legion","name":"Blade","at":at,"revision":revision,"rows":rows});
    let rows = json!([
        {"id":11,"name":"Gold","code":"ITEM_GOLD_A","level":0,"tid1":3,"tid2":5,"pick":true,"pet_pick":false,
         "drop":true,"take_quantity":0,"has_sound":false,"pick_quantity":0},
        {"id":81,"name":"Étude blade","code":"ITEM_TEST_BLADE","level":30,"tid1":1,"tid2":6,"sell":false,"store":true,
         "drop":false,"take_quantity":0,"has_sound":true,"pick_quantity":4294967295u32},
        {"id":89,"code":"Test shield","level":5,"tid1":1,"tid2":4,"store":false}
    ]);
    assert_eq!(read("").await.1["status"], "unavailable");
    assert_eq!(send("/v1/report", report(at, Some(&revision))).await, 204);
    assert_eq!(read("").await.1["status"], "waiting");
    assert_eq!(send("/v1/pick-rules", frame(at - 1, &revision, rows.clone())).await, 409);
    assert_eq!(send("/v1/pick-rules", frame(at, &second, rows.clone())).await, 409);
    assert_eq!(send("/v1/pick-rules", frame(at, &revision, json!([rows[0], rows[0]]))).await, 400);
    assert_eq!(send("/v1/pick-rules", frame(at, &revision, json!([{"id":1,"sound":"native path"}]))).await, 422);
    assert_eq!(send("/v1/pick-rules", frame(at, &revision, rows.clone())).await, 204);
    assert_eq!(send("/v1/pick-rules", frame(at, &revision, rows)).await, 204);
    assert_eq!(send("/v1/pick-rules", frame(at, &revision, json!([]))).await, 409);

    let first = read("?limit=1").await.1;
    assert_eq!(first["rows"][0]["id"], 11);
    assert_eq!(first["rows"][0]["pet_pick"], false);
    assert!(first["rows"][0]["sell"].is_null());
    assert_eq!(first["next_offset"], 1);
    let rest = read("?offset=1").await.1;
    assert_eq!(rest["rows"][0]["id"], 81);
    assert!(rest["next_offset"].is_null());
    assert_eq!(read("?category=weapons&flag=store&q=%C3%89TUDE").await.1["total"], 1);
    assert_eq!(read("?category=weapons&flag=sell").await.1["total"], 0);
    assert_eq!(read("?sort=level&offset=1&limit=1").await.1["rows"][0]["id"], 89);
    assert_eq!(read("?sort=name&descending=true").await.1["rows"][1]["id"], 89);
    assert_eq!(read("?sort=drop&descending=true&offset=1&limit=1").await.1["rows"][0]["id"], 81);
    assert_eq!(read("?sort=drop&offset=2").await.1["rows"][0]["id"], 89);
    assert_eq!(read("?sort=has_sound&descending=true").await.1["rows"][0]["id"], 81);
    assert_eq!(read("?sort=pick_quantity&descending=true").await.1["rows"][0]["pick_quantity"], 4294967295u32);
    assert_eq!(read("?sort=take_quantity&descending=true").await.1["rows"][0]["id"], 11);
    assert_eq!(read("?selection=true").await.0, 409);
    assert_eq!(read("?q=ITEM_TEST").await.1["total"], 1);
    assert_eq!(read("?q=8").await.1["total"], 0);
    let shortcut = read("?q=81&limit=1").await.1;
    assert_eq!(shortcut["total"], 1);
    assert_eq!(shortcut["rows"][0]["id"], 81);
    assert_eq!(shortcut["rows"][0]["code"], "ITEM_TEST_BLADE");
    assert_eq!(shortcut["rows"][0]["sell"], false);
    assert!(shortcut["edit_profile"].is_null());
    assert_eq!(read("?limit=101").await.0, 400);
    app.db(|db| {
        db.execute("UPDATE sroster_character SET received_at=datetime('now','-91 seconds') WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    let stale = read("").await.1;
    assert_eq!(stale["status"], "ready");
    assert_eq!(stale["fresh"], false);

    assert_eq!(send("/v1/report", report(at + 1, Some(&second))).await, 204);
    assert_eq!(read("").await.1["status"], "waiting");
    assert_eq!(send("/v1/pick-rules", frame(at + 1, &second, json!([]))).await, 204);
    let empty = read("").await.1;
    assert_eq!(empty["status"], "ready");
    assert_eq!(empty["total"], 0);
    app.db(|db| {
        db.execute("UPDATE sroster_installation SET revoked_at=CURRENT_TIMESTAMP", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read("").await.1["status"], "unavailable");
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read("").await.0, 404);
    assert_eq!(api.oneshot(Request::get("/api/characters/1/pick-rules").body(Body::empty()).unwrap())
        .await.unwrap().status(), 401);
}

#[tokio::test]
async fn selected_item_edits_require_current_frame_access_and_observed_flags() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let digest = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 3;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let revision = "a".repeat(64);
    let next_revision = "b".repeat(64);
    let publisher = |path: &str, data: Value| Request::post(path)
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(data.to_string())).unwrap();
    let report = |at, revision: &str, enabled| publisher("/v1/report", json!({
        "version":1,"server":"Legion","name":"Blade","at":at,"level":114,"profile":"Hunt",
        "bot_controls":false,"pick_rules_revision":revision,"pick_rules_edit":enabled,
    }));
    let frame = publisher("/v1/pick-rules", json!({
        "server":"Legion","name":"Blade","at":at,"revision":revision,
        "rows":[
                {"id":11,"pick":true,"sell":false,"drop":false,"take_storage":false,"take_guild":true,
                 "take_quantity":0,"pick_quantity":150000,"has_sound":true},
                {"id":12,"pick":false,"sell":false,"drop":false,"take_storage":false,"take_guild":true,
                 "take_quantity":73,"pick_quantity":2,"has_sound":false},
                {"id":30,"pick":false,"store":true}]
    }));
    let read = async || {
        let req = Request::get("/api/characters/1/pick-rules").header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap();
        let res = api.clone().oneshot(req).await.unwrap();
        serde_json::from_slice::<Value>(&to_bytes(res.into_body(), 32_000).await.unwrap()).unwrap()
    };
    let queue = async |key: uuid::Uuid, params: Value| {
        let request = Request::post("/api/characters/1/commands")
            .header("cookie", format!("sroster_session={friend}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(json!({"action":EDIT_ACTION,"request_id":key,"parameters":params}).to_string()))
            .unwrap();
        api.clone().oneshot(request).await.unwrap()
    };
    let claim = async || {
        let res = api.clone().oneshot(publisher("/v1/commands/next", json!({"server":"Legion","name":"Blade"})))
            .await.unwrap();
        assert_eq!(res.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(res.into_body(), 16_000).await.unwrap()).unwrap()["command"].clone()
    };
    let parameters = |ids: Value, changes: Value| json!({
        "profile":"Hunt","expected_revision":revision,"item_ids":ids,"changes":changes
    });
    let changes = json!({"pick":false,"sell":true,"drop":true,"take_storage":true,"take_guild":false,
        "take_quantity":100000,"pick_quantity":0});
    let edit = parameters(json!([12,11]), changes.clone());
    assert_eq!(api.clone().oneshot(report(at, &revision, true)).await.unwrap().status(), 204);
    assert!(read().await["edit_profile"].is_null());
    assert_eq!(queue(uuid::Uuid::new_v4(), edit.clone()).await.status(), 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(queue(uuid::Uuid::new_v4(), edit.clone()).await.status(), 409);
    assert_eq!(api.clone().oneshot(frame).await.unwrap().status(), 204);
    let sample = read().await;
    assert_eq!(sample["edit_profile"], "Hunt");
    assert_eq!(sample["rows"][0]["pick_quantity"], 150000);
    assert_eq!(sample["rows"][0]["take_quantity"], 0);
    assert_eq!(sample["rows"][0]["take_guild"], true);
    assert_eq!(sample["rows"][0]["has_sound"], true);
    assert!(sample["rows"][2].get("take_quantity").is_none());
    for args in [
        parameters(json!([0]), json!({"sell":true})),
        parameters(json!([11,11]), json!({"sell":true})),
        parameters(json!((1..=40001).collect::<Vec<u32>>()), json!({"sell":true})),
        parameters(json!([11]), json!({"configured":true})),
        parameters(json!([11]), json!({"sell":null})),
        parameters(json!([11]), json!({"sell":1})),
        parameters(json!([11]), json!({"take_storage":1})),
        parameters(json!([11]), json!({"take_quantity":100001})),
        parameters(json!([11]), json!({"take_quantity":true})),
        parameters(json!([11]), json!({"pick_quantity":2.5})),
        parameters(json!([11]), json!({"pick_quantity":-1})),
        parameters(json!([11]), json!({"pick_quantity":150000})),
        parameters(json!([11]), json!({"has_sound":false})),
        parameters(json!([11]), json!({})),
    ] {
        assert_eq!(queue(uuid::Uuid::new_v4(), args).await.status(), 400);
    }
    for args in [
        parameters(json!([11,999]), json!({"sell":true})),
        parameters(json!([11,30]), json!({"sell":true})),
        parameters(json!([11,30]), json!({"take_storage":true,"take_quantity":50})),
        parameters(json!([11,12]), json!({"sell":false})),
        json!({"profile":"Other","expected_revision":revision,"item_ids":[11],"changes":{"sell":true}}),
    ] {
        assert_eq!(queue(uuid::Uuid::new_v4(), args).await.status(), 409);
    }
    let id = uuid::Uuid::new_v4();
    let accepted = queue(id, edit.clone()).await;
    assert_eq!(accepted.status(), 202);
    let receipt = to_bytes(accepted.into_body(), 4096).await.unwrap();
    let retry = queue(id, parameters(json!([11,12]), changes.clone())).await;
    assert_eq!(retry.status(), 202);
    assert_eq!(to_bytes(retry.into_body(), 4096).await.unwrap(), receipt);
    assert_eq!(api.clone().oneshot(report(at + 1, &next_revision, true)).await.unwrap().status(), 204);
    assert!(claim().await.is_null());
    assert!(read().await["edit_profile"].is_null());

    assert_eq!(api.clone().oneshot(report(at + 2, &revision, true)).await.unwrap().status(), 204);
    assert_eq!(queue(uuid::Uuid::new_v4(), edit.clone()).await.status(), 202);
    assert_eq!(api.clone().oneshot(report(at + 3, &revision, false)).await.unwrap().status(), 204);
    assert!(claim().await.is_null());
    assert_eq!(read().await["status"], "ready");
    assert!(read().await["edit_profile"].is_null());
    assert_eq!(queue(uuid::Uuid::new_v4(), edit.clone()).await.status(), 409);
    assert_eq!(api.clone().oneshot(report(at + 4, &revision, true)).await.unwrap().status(), 204);
    assert_eq!(queue(uuid::Uuid::new_v4(), edit.clone()).await.status(), 202);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='read' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert!(claim().await.is_null());
    assert!(read().await["edit_profile"].is_null());
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(queue(uuid::Uuid::new_v4(), edit).await.status(), 202);
    let command = claim().await;
    assert_eq!(command["action"], EDIT_ACTION);
    assert_eq!(command["parameters"], parameters(json!([11,12]), changes));

    let single = parameters(json!([11]), json!({"sell":true}));
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='read',permissions='[\"use_items\"]' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert!(read().await["edit_profile"].is_null());
    assert_eq!(queue(uuid::Uuid::new_v4(), single.clone()).await.status(), 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET permissions='[\"pick_filter\"]' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read().await["edit_profile"], "Hunt");
    assert_eq!(queue(uuid::Uuid::new_v4(), single.clone()).await.status(), 202);
    assert_eq!(claim().await["parameters"], single);
}

#[tokio::test]
async fn bulk_selection_resolves_current_filtered_ranges_and_checks_publisher_support_at_claim() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let digest = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 3;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1", [at - 1])?;
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let revision = "a".repeat(64);
    let rows = (1..=125).map(|id| json!({"id": id, "name": "Native fixture", "pick": false,
        "tid1": 1, "tid2": if id <= 120 { 6 } else { 4 }})).collect::<Vec<_>>();
    let publish = async |path: &str, value: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}")).header("content-type", "application/json")
        .body(Body::from(value.to_string())).unwrap()).await.unwrap();
    let report = |at, bulk| json!({"version":1,"server":"Legion","name":"Blade","at":at,"level":114,
        "profile":"Hunt","bot_controls":true,"pick_rules_revision":revision,"pick_rules_edit":true,"pick_rules_bulk_edit":bulk});
    let read = async |query: &str| {
        let response = api.clone().oneshot(Request::get(format!("/api/characters/1/pick-rules{query}"))
            .header("cookie", format!("sroster_session={friend}")).body(Body::empty()).unwrap()).await.unwrap();
        let status = response.status();
        let json: Value = serde_json::from_slice(&to_bytes(response.into_body(), 64_000).await.unwrap()).unwrap();
        (status, json)
    };
    let ids = (1..=120).rev().collect::<Vec<u32>>();
    let queue = async || {
        let value = json!({"action":EDIT_ACTION,"request_id":uuid::Uuid::new_v4(),"parameters":{
            "profile":"Hunt","expected_revision":revision,"item_ids":ids,"changes":{"pick":true}}});
        api.clone().oneshot(Request::post("/api/characters/1/commands")
            .header("cookie", format!("sroster_session={friend}")).header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json").body(Body::from(value.to_string())).unwrap()).await.unwrap().status()
    };
    assert_eq!(publish("/v1/report", report(at, false)).await.status(), 204);
    assert_eq!(publish("/v1/pick-rules", json!({"server":"Legion","name":"Blade","at":at,"revision":revision,"rows":rows})).await.status(), 204);
    assert_eq!(read("").await.1["selection_limit"], 100);
    assert_eq!(read("?selection=true&category=weapons").await.0, 409);
    assert_eq!(queue().await, 409);
    assert_eq!(publish("/v1/report", report(at + 1, true)).await.status(), 204);
    assert_eq!(read("").await.1["selection_limit"], 40_000);
    let (status, all) = read("?selection=true&limit=1&offset=50&category=weapons&descending=true").await;
    assert_eq!(status, 200);
    assert_eq!(all["revision"], revision);
    let selected = all["rows"].as_array().unwrap();
    assert_eq!(selected.len(), 120);
    assert_eq!(selected.iter().map(|row| row["id"].as_u64().unwrap() as u32).collect::<Vec<_>>(), ids);
    let range = read("?selection=true&category=weapons&range_start=1&range_end=51&descending=true").await.1;
    assert_eq!(range["rows"].as_array().unwrap().len(), 51);
    assert_eq!(range["rows"][0]["id"], 51);
    assert_eq!(range["rows"][50]["id"], 1);
    assert_eq!(read("?selection=true&range_start=50").await.0, 400);
    assert_eq!(read("?selection=true&category=weapons&range_start=1&range_end=121").await.0, 409);
    assert_eq!(queue().await, 202);
    assert_eq!(publish("/v1/report", report(at + 2, false)).await.status(), 204);
    let claim = publish("/v1/commands/next", json!({"server":"Legion","name":"Blade"})).await;
    assert_eq!(claim.status(), 200);
    let claim: Value = serde_json::from_slice(&to_bytes(claim.into_body(), 16_000).await.unwrap()).unwrap();
    assert!(claim["command"].is_null());
    app.db(|db| {
        db.execute("UPDATE sroster_character SET received_at=datetime('now','-91 seconds') WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read("?selection=true&category=shields").await.0, 409);
}

#[tokio::test]
async fn item_facets_use_current_native_types_and_codes_for_pages_and_selections() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let digest = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 2;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1", [at - 1])?;
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    let api = router(app);
    let revision = "a".repeat(64);
    let row = |id, code, [tid1, tid2, tid3]: [u8; 3]| json!({"id":id,"name":"Native translated label","code":code,
        "tid1":tid1,"tid2":tid2,"tid3":tid3,"level":111,"pick":true});
    let rows = [
        row(1, "ITEM_ETC_GOLD_01", [3, 5, 0]),
        row(4, "ITEM_ETC_HP_POTION_01", [3, 1, 1]),
        row(9, "ITEM_ETC_HP_SPOTION_01", [3, 1, 1]),
        row(11, "ITEM_ETC_DIFFERENT_GLOW", [3, 3, 1]),
        row(50, "ITEM_CH_BLADE_01_A", [1, 6, 3]),
        row(70, "ITEM_CH_M_HEAVY_01_HA_A", [1, 3, 1]),
        row(71, "ITEM_CH_W_HEAVY_01_HA_A", [1, 3, 1]),
        row(72, "ITEM_EU_W_HEAVY_01_HA_A", [1, 3, 1]),
        row(73, "ITEM_CH_W_HEAVY_10_HA_A", [1, 3, 1]),
        row(74, "ITEM_FORT_FORTRESS_AXE_06", [1, 6, 16]),
        row(76, "ITEM_CH_F_FRPVP_VOUCHER_A", [1, 7, 5]),
        row(77, "ITEM_CH_F_TRADE_TRADER_01", [1, 7, 1]),
        row(82, "ITEM_ETC_TRADE_CA_01", [3, 8, 1]),
        row(83, "ITEM_ETC_TRADE_CA_05", [3, 8, 2]),
        row(90, "ITEM_ETC_TELEPORT_HOLE_FLAME_71_80_LEVEL_1", [3, 12, 7]),
        row(91, "ITEM_TALISMAN_WRECK_B_SERENITY_TEARS", [3, 12, 5]),
        row(105, "ITEM_ETC_COS_HP_POTION_01", [3, 1, 4]),
        row(123900, "ITEM_ETC_GOLDENGLOW", [3, 3, 1]),
    ];
    let publish = async |path: &str, value: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}")).header("content-type", "application/json")
        .body(Body::from(value.to_string())).unwrap()).await.unwrap().status();
    let report = |at, grouped| json!({"version":1,"server":"Legion","name":"Blade","at":at,"level":114,
        "profile":"Hunt","bot_controls":true,"pick_rules_revision":revision,"pick_rules_edit":true,"pick_rules_ez":grouped});
    let read = async |query: &str| {
        let response = api.clone().oneshot(Request::get(format!("/api/characters/1/pick-rules{query}"))
            .header("cookie", format!("sroster_session={friend}")).body(Body::empty()).unwrap()).await.unwrap();
        let status = response.status();
        let body: Value = serde_json::from_slice(&to_bytes(response.into_body(), 48_000).await.unwrap()).unwrap();
        (status, body)
    };
    assert_eq!(publish("/v1/report", report(at, false)).await, 204);
    assert_eq!(publish("/v1/pick-rules", json!({"server":"Legion","name":"Blade","at":at,"revision":revision,"rows":rows})).await, 204);
    assert_eq!(read("?category=weapons").await.1["total"], 2);
    assert_eq!(read("?category=wearable").await.0, 409);
    assert_eq!(read("").await.1["facets"]["degrees"], json!([]));
    assert_eq!(publish("/v1/report", report(at + 1, true)).await, 204);
    let (status, armor) = read("?category=wearable&subcategory=ch_heavy&degree=1&gender=female&flag=pick").await;
    assert_eq!(status, 200);
    assert_eq!(armor["total"], 1);
    assert_eq!(armor["rows"][0]["id"], 71);
    assert_eq!(armor["facets"]["degrees"], json!([1, 10]));
    assert_eq!(armor["facets"]["genders"], json!(["male", "female"]));
    assert_eq!(read("?category=wearable&subcategory=blade&degree=1").await.1["rows"][0]["id"], 50);
    assert_eq!(read("?category=wearable&subcategory=blade&gender=male").await.1["total"], 0);
    let gold = read("?category=gold&selection=true&sort=id&descending=true&range_start=1&range_end=123900").await.1;
    assert_eq!(gold["rows"].as_array().unwrap().len(), 2);
    assert_eq!(gold["rows"][0]["id"], 123900);
    assert_eq!(gold["rows"][1]["id"], 1);
    assert_eq!(read("?category=potion&subcategory=hp").await.1["total"], 2);
    assert_eq!(read("?category=potion&subcategory=grains").await.1["rows"][0]["id"], 9);
    assert_eq!(read("?category=pet&subcategory=pet_potion").await.1["rows"][0]["id"], 105);
    assert_eq!(read("?category=trade").await.1["total"], 2);
    assert_eq!(read("?category=trade&subcategory=suit").await.1["rows"][0]["id"], 77);
    assert_eq!(read("?category=forgotten_world").await.1["rows"][0]["id"], 90);
    assert_eq!(read("?category=forgotten_world&subcategory=talisman").await.1["rows"][0]["id"], 91);
    for query in ["?subcategory=hp", "?category=gold&degree=1", "?category=wearable&degree=31", "?category=pet&subcategory=blade"] {
        assert_eq!(read(query).await.0, 400);
    }
}
