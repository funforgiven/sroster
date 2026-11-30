use super::*;
use crate::{router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::Request};
use tower::ServiceExt;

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
    let report = |at, revision: Option<&str>| json!({
        "server":"Legion","name":"Blade","at":at,"version":1,"level":114,"quest_catalog_revision":revision,
        "profile":"Hunt","bot_controls":true,"quest_rules_revision":revision.map(|_| rule_rev.as_str()),"quest_rules_edit":true,
        "activity":{"quests":[
            {"id":44,"name":"Fixture","code":"Q_ALPHA","npcs":[],"completed":false},
            {"id":71,"name":"Fixture","code":"Q_OTHER","npcs":[],"completed":false}
        ]}
    });
    let quests = json!([
        {"id":0,"code":"Q_GACHA","name":"Zulu fixture","level":0,"npcs":[],"monsters":[]},
        {"id":44,"code":"Q_ALPHA","name":"Alpha fixture","level":120,
            "npcs":[{"code":"NPC_TEST","name":"Quest Manager"}],
            "monsters":[{"code":"MOB_TEST","name":"Test Shade"}]},
        {"id":71,"code":"Q_LOCAL","name":"Third fixture","level":115,"npcs":[],"monsters":[]}
    ]);
    let frame = |at, revision: &str, quests: Value| json!({
        "server":"Legion","name":"Blade","at":at,"revision":revision,"quests":quests,
    });
    assert_eq!(read("").await.1["status"], "unavailable");
    assert_eq!(publish("/v1/quest-catalog", frame(now, &rev, quests.clone())).await, 409);
    assert_eq!(publish("/v1/report", report(now, Some(&rev))).await, 204);
    assert_eq!(read("").await.1["status"], "waiting");
    assert_eq!(publish("/v1/quest-catalog", frame(now, &"b".repeat(64), quests.clone())).await, 409);
    assert_eq!(publish("/v1/quest-catalog", frame(now, &rev, quests.clone())).await, 204);
    assert_eq!(publish("/v1/quest-catalog", frame(now, &rev, quests.clone())).await, 204);
    assert_eq!(publish("/v1/quest-catalog", frame(now, &rev, json!([]))).await, 409);
    let first = read("?sort=level&direction=desc&limit=1").await.1;
    assert_eq!(first["rows"][0]["id"], 44);
    assert_eq!(first["next_offset"], 1);
    assert_eq!(read("?limit=2").await.1["rows"][0]["id"], 0);
    assert_eq!(read("?q=quest%20manager").await.1["total"], 1);
    assert_eq!(read("?q=TEST%20SHADE").await.1["total"], 1);
    assert_eq!(read("?active=true").await.1["rows"], json!([quests[1]]));
    assert_eq!(read("?limit=0").await.0, 400);
    let rules = json!([
        {"id":0,"code":"Q_GACHA","enabled":false,"return_scroll":false,"has_script":true},
        {"id":44,"code":"Q_ALPHA","enabled":true,"return_scroll":false,"has_script":null},
        {"id":71,"code":"Q_WRONG","enabled":false,"return_scroll":true,"has_script":false}
    ]);
    let rule_frame = |rows| json!({"server":"Legion","name":"Blade","at":now,"revision":rule_rev,"rows":rows});
    let mut private = rules.clone();
    private[0]["script"] = json!("local-only-fixture");
    assert_eq!(publish("/v1/quest-rules", rule_frame(private)).await, 422);
    assert_eq!(publish("/v1/quest-rules", rule_frame(rules.clone())).await, 204);
    assert_eq!(publish("/v1/quest-rules", rule_frame(json!([]))).await, 409);
    let script_id = "d".repeat(64);
    let choices = json!([{ "id":script_id,"label":"Turn in quest" }]);
    let mut script_frame = rule_frame(rules.clone());
    script_frame["script_catalog"] = json!({"profile":"Other","choices":choices});
    assert_eq!(publish("/v1/quest-rules", script_frame.clone()).await, 409);
    script_frame["script_catalog"]["profile"] = json!("Hunt");
    assert_eq!(publish("/v1/quest-rules", script_frame.clone()).await, 204);
    let saved = read("?sort=enabled&direction=desc").await.1;
    assert_eq!(saved["rows"][0]["id"], 44);
    assert_eq!(saved["rows"][1]["automation"]["has_script"], true);
    assert!(saved["rows"][2]["automation"].is_null());
    assert!(saved["edit_profile"].is_null());
    assert!(saved["script_choices"].is_null());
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
    assert_eq!(read("").await.1["edit_profile"], "Hunt");
    assert_eq!(read("").await.1["script_choices"], choices);
    assert_eq!(queue(json!([{"id":71,"code":"Q_LOCAL"}])).await, 409);
    assert_eq!(queue(json!([{"id":0,"code":"Q_GACHA"},{"id":0,"code":"Q_GACHA"}])).await, 400);
    assert_eq!(queue(targets.clone()).await, 202);
    let claimed = api.clone().oneshot(Request::post("/v1/commands/next")
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(json!({"server":"Legion","name":"Blade"}).to_string())).unwrap()).await.unwrap();
    assert_eq!(claimed.status(), 200);
    let claimed: Value = serde_json::from_slice(&to_bytes(claimed.into_body(), 32768).await.unwrap()).unwrap();
    assert_eq!(claimed["command"]["action"], "edit_quest_rules");
    assert_eq!(claimed["command"]["parameters"]["quests"], targets);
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
    let expired_choice = api.clone().oneshot(Request::post("/v1/commands/next")
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(json!({"server":"Legion","name":"Blade"}).to_string())).unwrap()).await.unwrap();
    let body: Value = serde_json::from_slice(&to_bytes(expired_choice.into_body(), 32768).await.unwrap()).unwrap();
    assert!(body["command"].is_null());
    assert_eq!(queue_script(local).await, 409);
    assert_eq!(queue_script(json!({"kind":"clear"})).await, 202);
    assert_eq!(publish("/v1/report", report(now + 1, None)).await, 204);
    assert_eq!(read("").await.1["status"], "unavailable");
    assert_eq!(publish("/v1/quest-catalog", frame(now, &rev, quests)).await, 409);
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read("").await.0, 404);
}
