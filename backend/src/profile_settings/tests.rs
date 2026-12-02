use super::*;
use crate::{router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use tower::ServiceExt;

#[tokio::test]
async fn saved_settings_stream_matches_http_across_panels_and_profile_changes() {
    use futures_util::{SinkExt, StreamExt};
    use std::time::Duration;
    use tokio::net::{TcpListener, TcpStream};
    use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async,
        tungstenite::{Message, client::IntoClientRequest}};

    async fn next(socket: &mut WebSocketStream<MaybeTlsStream<TcpStream>>) -> (String, Value) {
        tokio::time::timeout(Duration::from_secs(3), async {
            while let Some(message) = socket.next().await {
                let Message::Text(text) = message.unwrap() else { continue; };
                let frame: Value = serde_json::from_str(text.as_str()).unwrap();
                if frame["view"]["topic"] == "profile_settings" {
                    return (frame["view"]["panel"].as_str().unwrap().to_owned(), frame["data"].clone());
                }
            }
            panic!("Profile settings subscription closed");
        }).await.unwrap()
    }

    let (_temp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let digest = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 5;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let publish = async |path: &str, payload: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}")).header("content-type", "application/json")
        .body(Body::from(payload.to_string())).unwrap()).await.unwrap().status();
    let read = async |panel: &str| {
        let response = api.clone().oneshot(Request::get(format!("/api/characters/1/{panel}"))
            .header("cookie", format!("sroster_session={friend}")).body(Body::empty()).unwrap()).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 262_144).await.unwrap();
        (status, serde_json::from_slice::<Value>(&bytes).unwrap())
    };
    let protection_revision = "a".repeat(64);
    let training_revision = "b".repeat(64);
    let updated_revision = "c".repeat(64);
    let report = |time, profile: &str, revision: &str| json!({"version":1,"server":"Legion","name":"Blade","at":time,
        "level":114,"profile":profile,"bot_controls":true,"protection_edit_revision":revision,"protection_edit_keys":["UseHP"],
        "training_area_edit_revision":training_revision});
    let protection = |time, profile: &str, revision: &str, enabled| json!({"server":"Legion","name":"Blade","at":time,
        "profile":profile,"revision":revision,"values":{"UseHP":enabled}});
    assert_eq!(publish("/v1/report", report(at, "Hunt", &protection_revision)).await, 204);

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut connect = format!("ws://{address}/api/live").into_client_request().unwrap();
    connect.headers_mut().insert("origin", app.origin.parse().unwrap());
    connect.headers_mut().insert("cookie", format!("sroster_session={friend}").parse().unwrap());
    let (mut socket, _) = connect_async(connect).await.unwrap();
    socket.send(Message::Text(r#"{"type":"subscribe","views":[
        {"topic":"profile_settings","character":1,"panel":"protection"},
        {"topic":"profile_settings","character":1,"panel":"training"}]}"#.into())).await.unwrap();
    for _ in 0..2 {
        let (panel, data) = next(&mut socket).await;
        assert_eq!(read(&panel).await, (StatusCode::OK, data.clone()));
        assert_eq!(data["profile"], "Hunt");
        assert!(data["values"].is_null());
    }
    assert_eq!(publish("/v1/protection", protection(at, "Hunt", &protection_revision, true)).await, 204);
    let (panel, saved) = next(&mut socket).await;
    assert_eq!(panel, "protection");
    assert_eq!(saved["values"], json!({"UseHP":true}));
    assert_eq!(read(&panel).await.1, saved);

    let training = json!({"server":"Legion","name":"Blade","at":at,"profile":"Hunt",
        "area_revision":training_revision,"areas":[{"name":"Native camp","enabled":true}],
        "standalone":{"revision":null,"rules":[{"enabled":true,"predicates":[{"kind":"not_tracing"}],"actions":["unsupported"]}]}});
    assert_eq!(publish("/v1/training", training).await, 204);
    let (panel, saved) = next(&mut socket).await;
    assert_eq!(panel, "training");
    assert_eq!(saved["areas"][0]["name"], "Native camp");
    assert_eq!(saved["standalone"]["rules"][0]["predicates"][0]["kind"], "not_tracing");
    assert_eq!(read(&panel).await.1, saved);

    assert_eq!(publish("/v1/report", report(at + 1, "Hunt", &protection_revision)).await, 204);
    assert_eq!(publish("/v1/protection", protection(at + 1, "Hunt", &protection_revision, true)).await, 204);
    assert_eq!(read("protection").await.1["at"], at + 1);
    assert!(tokio::time::timeout(Duration::from_millis(125), next(&mut socket)).await.is_err());

    assert_eq!(publish("/v1/report", report(at + 2, "Hunt", &updated_revision)).await, 204);
    let (panel, waiting) = next(&mut socket).await;
    assert_eq!(panel, "protection");
    assert!(waiting["revision"].is_null());
    assert_eq!(waiting["values"]["UseHP"], true);
    assert_eq!(publish("/v1/protection", protection(at + 2, "Hunt", &protection_revision, false)).await, 409);
    assert_eq!(publish("/v1/protection", protection(at + 2, "Hunt", &updated_revision, false)).await, 204);
    let (panel, changed) = next(&mut socket).await;
    assert_eq!(panel, "protection");
    assert_eq!(changed["revision"], updated_revision);
    assert_eq!(changed["values"]["UseHP"], false);
    assert_eq!(read(&panel).await.1, changed);

    assert_eq!(publish("/v1/report", report(at + 3, "Town", &updated_revision)).await, 204);
    for _ in 0..2 {
        let (_, data) = next(&mut socket).await;
        assert_eq!(data["profile"], "Town");
        assert!(data["values"].is_null());
        assert!(data["areas"].is_null());
    }
    app.db(|db| { db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?; Ok(()) }).await.unwrap();
    app.notify();
    for _ in 0..2 {
        let (panel, data) = next(&mut socket).await;
        assert!(data.is_null());
        assert_eq!(read(&panel).await.0, 404);
    }
    server.abort();
}

#[tokio::test]
async fn party_buff_recipients_are_private_and_edit_only_observed_skill_keys() {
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
    let send = async |path: &str, body: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}")).header("content-type", "application/json")
        .body(Body::from(body.to_string())).unwrap()).await.unwrap();
    let revision = "b".repeat(64);
    let buffs = json!({"Str":["Legacy ","Legacy "],"Healing Cycle":["Tank"],"Future native skill":[]});
    let mut report = json!({"version":1,"server":"Legion","name":"Blade","at":at,"level":114,
        "profile":"Hunt","bot_controls":true,"attack_edit_revision":revision,"attack_edit_keys":[PARTY_BUFFS],
        "activity":{"mastery":{"profile":"Hunt","skills":[
            {"id":803,"name":"Force Blessing","mastery":518,"level":52,"party_buff_key":"Str"},
            {"id":804,"name":"Force Deity ","mastery":518,"level":114,"party_buff_key":"Str"},
            {"id":779,"name":"Healing Cycle ","mastery":518,"level":120},
            {"id":780,"name":"Unrelated","mastery":518,"level":120}
        ]}}});
    assert_eq!(send("/v1/report", report.clone()).await.status(), 204);
    assert_eq!(send("/v1/attack", json!({"server":"Legion","name":"Blade","at":at,"profile":"Hunt",
        "revision":revision,"values":{(PARTY_BUFFS):buffs}})).await.status(), 204);
    let read = async || {
        let response = api.clone().oneshot(Request::get("/api/characters/1/attack")
            .header("cookie", format!("sroster_session={friend}")).body(Body::empty()).unwrap()).await.unwrap();
        let status = response.status();
        let body: Value = serde_json::from_slice(&to_bytes(response.into_body(), 65536).await.unwrap()).unwrap();
        (status, body)
    };
    let (status, saved) = read().await;
    assert_eq!(status, 200);
    assert_eq!(saved["values"][PARTY_BUFFS], buffs);
    assert_eq!(saved["party_buff_ranks"], json!({
        "Str":[{"id":803,"name":"Force Blessing","level":52},{"id":804,"name":"Force Deity ","level":114}],
        "Healing Cycle":[{"id":779,"name":"Healing Cycle ","level":120}]
    }));
    let queue = async |rows: Value| api.clone().oneshot(Request::post("/api/characters/1/commands")
        .header("cookie", format!("sroster_session={friend}")).header("x-csrf-token", "fixture-csrf")
        .header("content-type", "application/json")
        .body(Body::from(json!({"action":"set_attack","request_id":uuid::Uuid::new_v4(),
            "parameters":{"profile":"Hunt","expected_revision":revision,"changes":{(PARTY_BUFFS):rows}}}).to_string())).unwrap())
        .await.unwrap().status();
    let edits = json!({"Str":["Cleric","Legacy "],"Future native skill":["Cleric"]});
    assert_eq!(queue(edits.clone()).await, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(queue(json!({})).await, 400);
    assert_eq!(queue(json!({"Str":"Cleric"})).await, 400);
    for rejected in [
        json!({"Unknown":[]}), json!({"str":["Cleric"]}), json!({"Healing Cycle":["Tank"]}),
        json!({"Str":["Legacy ","Legacy ","Legacy "]}), json!({"Str":["Cleric","Cleric"]}),
        json!({"Str":["Cleric.*"]}),
    ] {
        assert_eq!(queue(rejected).await, 409);
    }
    let target = json!({"server":"Legion","name":"Blade"});
    let claim = async || {
        let response = send("/v1/commands/next", target.clone()).await;
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap()
    };
    assert_eq!(queue(edits.clone()).await, 202);
    assert_eq!(claim().await["command"]["parameters"]["changes"], json!({(PARTY_BUFFS):edits}));
    assert_eq!(queue(json!({"Healing Cycle":[]})).await, 202);
    report["at"] = json!(at + 1);
    report["attack_edit_revision"] = json!("c".repeat(64));
    report["activity"]["mastery"]["profile"] = json!("AnotherProfile");
    assert_eq!(send("/v1/report", report).await.status(), 204);
    assert!(read().await.1["party_buff_ranks"].is_null());
    assert!(claim().await["command"].is_null());
}

#[tokio::test]
async fn combat_skill_membership_uses_current_learned_choices_and_preserves_legacy_occurrences() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let digest = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 3;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, body: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}")).header("content-type", "application/json")
        .body(Body::from(body.to_string())).unwrap()).await.unwrap();
    let revision = "f".repeat(64);
    let values = json!({"skills.sNormal":["Old ","Old "],"skills.bNormal":[],"skills.Healing":[],"skills.Resurrect":[]});
    let keys: Vec<_> = values.as_object().unwrap().keys().collect();
    let mut report = json!({"version":1,"server":"Legion","name":"Blade","at":at,"level":114,
        "profile":"Hunt","bot_controls":true,"attack_edit_revision":revision,"attack_edit_keys":keys,
        "attack_skill_list_edit":true,"game_locale":crate::native_labels::TRSRO_LOCALE,"activity":{"mastery":{"profile":"Hunt","skills":[
            {"id":1,"name":"Normal Attack","level":0,"skill_groups":["attack"]},
            {"id":2,"name":"Guard ","mastery":200,"level":3,"skill_groups":["buff"]},
            {"id":3,"name":"Revive","mastery":200,"level":8,"skill_groups":["resurrect"]},
            {"id":4,"name":"Restore","mastery":200,"level":9,"skill_groups":["buff","healing"]}
        ]}}});
    assert_eq!(send("/v1/report", report.clone()).await.status(), 204);
    assert_eq!(send("/v1/attack", json!({"server":"Legion","name":"Blade","at":at,"profile":"Hunt",
        "revision":revision,"values":values})).await.status(), 204);
    let get = async || {
        let response = api.clone().oneshot(Request::get("/api/characters/1/attack")
            .header("cookie", format!("sroster_session={friend}")).body(Body::empty()).unwrap()).await.unwrap();
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 65536).await.unwrap()).unwrap()
    };
    let snapshot = get().await;
    assert_eq!(snapshot["skill_options_available"], true);
    assert_eq!(snapshot["skill_groups_available"], false);
    assert_eq!(snapshot["search_locale"], "tr");
    assert!(snapshot["fields"].as_array().unwrap().iter().any(|field| field["key"] == "skills.sNormal"
        && field["skill_group"] == "attack" && field["unit"] == "skill_names"));
    assert!(snapshot["skill_options"].as_array().unwrap().iter().any(|skill| skill["name"] == "Restore"
        && skill["groups"] == json!(["buff","healing"])));
    let queue = async |changes: Value| api.clone().oneshot(Request::post("/api/characters/1/commands")
        .header("cookie", format!("sroster_session={friend}")).header("x-csrf-token", "fixture-csrf")
        .header("content-type", "application/json")
        .body(Body::from(json!({"action":"set_attack","request_id":uuid::Uuid::new_v4(),
            "parameters":{"profile":"Hunt","expected_revision":revision,"changes":changes}}).to_string())).unwrap())
        .await.unwrap().status();
    assert_eq!(queue(json!({"skills.sNormal":["Guard"]})).await, 409);
    assert_eq!(queue(json!({"skills.sNormal":["Old ","Old ","Old "]})).await, 409);
    assert_eq!(queue(json!({"skills.Healing":["Normal Attack"]})).await, 409);
    assert_eq!(queue(json!({"skills.Resurrect":["Restore"]})).await, 409);
    let changes = json!({"skills.sNormal":["Old ","Normal Attack","Guard "],"skills.Healing":["Restore"],
        "skills.Resurrect":["Revive"]});
    assert_eq!(queue(changes.clone()).await, 202);
    let target = json!({"server":"Legion","name":"Blade"});
    let claim = async || {
        let response = send("/v1/commands/next", target.clone()).await;
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap()
    };
    assert_eq!(claim().await["command"]["parameters"]["changes"], changes);
    assert_eq!(queue(changes).await, 202);
    report["at"] = json!(at + 1);
    report.as_object_mut().unwrap().remove("activity");
    assert_eq!(send("/v1/report", report.clone()).await.status(), 204);
    assert!(claim().await["command"].is_null());
    let unavailable = get().await;
    assert_eq!(unavailable["skill_options"], json!([]));
    assert_eq!(unavailable["skill_options_available"], false);
    assert_eq!(unavailable["skill_groups_available"], false);
    assert_eq!(unavailable["revision"], snapshot["revision"]);
    assert_eq!(unavailable["values"], snapshot["values"]);
    assert_eq!(queue(json!({"skills.Healing":["Restore"]})).await, 409);
    assert_eq!(queue(json!({"skills.sNormal":[]})).await, 202);

    report["at"] = json!(at + 2);
    report["activity"] = json!({"mastery":{"profile":"Hunt","skills":[],"skill_groups_available":true}});
    assert_eq!(send("/v1/report", report).await.status(), 204);
    let empty = get().await;
    assert_eq!(empty["skill_options"], json!([]));
    assert_eq!(empty["skill_options_available"], true);
    assert_eq!(empty["skill_groups_available"], true);
    assert_eq!(empty["values"], snapshot["values"]);
}

#[tokio::test]
async fn attack_cast_choices_and_lure_member_edits_follow_current_publisher_capabilities() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 2;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1", [at - 1])?;
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, body: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(body.to_string())).unwrap()).await.unwrap();
    let revision = "a".repeat(64);
    let values = json!({(LURE_SKILL):"Old skill",(IMBUE_SKILL):"Old imbue",(BAD_STATUS_SKILL):"",
        (LURE_MEMBERS):["Legacy ","Legacy "],(NEARBY_BUFF_MEMBERS):[],"skills.ProtectPartyName":"PreviousTarget",
        "lure.CastSkill":false,"lure.LureWalkDelayEdge":5000,
        "skills.HealAllPartyMP":0,"revive.Resurrect Limit Count":0,"skills.DOT Count":0});
    let keys: Vec<_> = values.as_object().unwrap().keys().collect();
    let mut report = json!({"version":1,"server":"Legion","name":"Blade","at":at,"level":114,
        "profile":"Hunt","bot_controls":true,"attack_edit_revision":revision,"attack_edit_keys":keys,
        "attack_player_list_edit":true,"attack_skill_list_edit":true});
    report["activity"] = json!({"mastery":{"profile":"Hunt","skill_groups_available":true,"skills":[
        {"id":21,"name":"Native skill ","mastery":257,"level":108},
        {"id":22,"name":"Native skill ","mastery":257,"level":112,"can_cast":false},
        {"id":23,"name":"Native skill ","mastery":257,"level":110,"skill_groups":["imbue"]},
        {"id":1,"name":"Basic action","level":0}
    ],"catalog":[{"id":44,"mastery":257,"name":"Unlearned book","required_level":60}]}});
    assert_eq!(send("/v1/report", report.clone()).await.status(), 204);
    assert_eq!(send("/v1/attack", json!({"server":"Legion","name":"Blade","at":at,"profile":"Hunt",
        "values":values,"revision":revision})).await.status(), 204);
    let get = async |key: &str| {
        let response = api.clone().oneshot(Request::get("/api/characters/1/attack")
            .header("cookie", format!("sroster_session={friend}")).body(Body::empty()).unwrap()).await.unwrap();
        let data: Value = serde_json::from_slice(&to_bytes(response.into_body(), 65536).await.unwrap()).unwrap();
        data["fields"].as_array().unwrap().iter().find(|field| field["key"] == key).unwrap().clone()
    };
    assert_eq!(get(LURE_SKILL).await["choices"], json!([
        {"value":"","label":"None"},
        {"value":"Old skill","label":"Old skill (saved)","read_only":true},
        {"value":"Native skill ","label":"Native skill Lv 112","skill_level":112}
    ]));
    assert_eq!(get(IMBUE_SKILL).await["choices"], json!([
        {"value":"","label":"None"},
        {"value":"Old imbue","label":"Old imbue (saved)","read_only":true},
        {"value":"Native skill ","label":"Native skill Lv 110","skill_level":110}
    ]));
    assert_eq!(get(IMBUE_SKILL).await["choices_available"], true);
    assert_eq!(get(BAD_STATUS_SKILL).await["choices"], json!([
        {"value":"","label":"None"},
        {"value":"Native skill ","label":"Native skill Lv 112","skill_level":112}
    ]));
    assert_eq!(get(LURE_MEMBERS).await["unit"], "ordered_names");
    assert_eq!(get(NEARBY_BUFF_MEMBERS).await["unit"], "ordered_names");
    let queue = async |changes: Value| api.clone().oneshot(Request::post("/api/characters/1/commands")
        .header("cookie", format!("sroster_session={friend}"))
        .header("x-csrf-token", "fixture-csrf").header("content-type", "application/json")
        .body(Body::from(json!({"action":"set_attack","request_id":uuid::Uuid::new_v4(),
            "parameters":{"profile":"Hunt","expected_revision":revision,"changes":changes}}).to_string())).unwrap())
        .await.unwrap().status();
    for unsupported in ["Unlearned book", "Basic action", "Native skill", "Unknown"] {
        assert_eq!(queue(json!({(LURE_SKILL):unsupported})).await, 409);
        assert_eq!(queue(json!({(IMBUE_SKILL):unsupported})).await, 409);
        assert_eq!(queue(json!({(BAD_STATUS_SKILL):unsupported})).await, 409);
    }
    assert_eq!(queue(json!({(LURE_MEMBERS):["Bard","Legacy "]})).await, 409);
    assert_eq!(queue(json!({(NEARBY_BUFF_MEMBERS):["Bard"]})).await, 409);
    assert_eq!(queue(json!({"skills.ProtectPartyName":"Bard.*"})).await, 400);
    assert_eq!(queue(json!({"skills.DOT Count":101})).await, 400);
    assert_eq!(queue(json!({"lure.LureWalkDelayEdge":600001})).await, 400);
    assert_eq!(queue(json!({"skills.HealAllPartyMP":101})).await, 400);
    assert_eq!(queue(json!({"revive.Resurrect Limit Count":1001})).await, 400);
    let changes = json!({(LURE_SKILL):"Native skill ",(IMBUE_SKILL):"Native skill ",(BAD_STATUS_SKILL):"Native skill ",
        "skills.ProtectPartyName":"",
        "lure.CastSkill":true,"lure.LureWalkDelayEdge":0,
        "skills.HealAllPartyMP":100,"revive.Resurrect Limit Count":7,"skills.DOT Count":100});
    assert_eq!(queue(changes.clone()).await, 202);
    let target = json!({"server":"Legion","name":"Blade"});
    let claim = async || {
        let response = send("/v1/commands/next", target.clone()).await;
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap()
    };
    assert_eq!(claim().await["command"]["parameters"]["changes"], changes);
    assert_eq!(queue(changes).await, 202);
    report["at"] = json!(at + 1);
    report["attack_lure_member_edit"] = json!(true);
    report.as_object_mut().unwrap().remove("activity");
    assert_eq!(send("/v1/report", report.clone()).await.status(), 204);
    assert!(claim().await["command"].is_null());
    assert_eq!(get(LURE_SKILL).await["choices"].as_array().unwrap().len(), 2);
    assert_eq!(get(IMBUE_SKILL).await["choices"].as_array().unwrap().len(), 2);
    assert_eq!(get(IMBUE_SKILL).await["choices_available"], false);
    assert_eq!(get(LURE_MEMBERS).await["unit"], "player_names");
    assert_eq!(get(NEARBY_BUFF_MEMBERS).await["unit"], "ordered_names");
    assert_eq!(queue(json!({(IMBUE_SKILL):"Native skill "})).await, 409);
    assert_eq!(queue(json!({(LURE_MEMBERS):["Bard.*"]})).await, 409);
    assert_eq!(queue(json!({(LURE_MEMBERS):["Legacy ","Legacy ","Legacy "]})).await, 409);
    assert_eq!(queue(json!({(LURE_SKILL):"",(IMBUE_SKILL):"",(LURE_MEMBERS):["Bard","Legacy "]})).await, 202);
    report["at"] = json!(at + 2);
    report["attack_nearby_buff_member_edit"] = json!(true);
    report["activity"] = json!({"mastery":{"profile":"Hunt","skill_groups_available":true,"skills":[]}});
    assert_eq!(send("/v1/report", report).await.status(), 204);
    let empty = get(IMBUE_SKILL).await;
    assert_eq!(empty["choices_available"], true);
    assert_eq!(empty["choices"].as_array().unwrap().len(), 2);
    assert_eq!(get(NEARBY_BUFF_MEMBERS).await["unit"], "player_names");
    assert_eq!(queue(json!({(NEARBY_BUFF_MEMBERS):["Bard","Bard"]})).await, 409);
    assert_eq!(queue(json!({(NEARBY_BUFF_MEMBERS):["Bard"]})).await, 202);
}

#[tokio::test]
async fn guild_invitation_settings_follow_the_active_profile_and_gameplay_grant() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 1;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, body: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(body.to_string())).unwrap()).await.unwrap();
    let revision = "b".repeat(64);
    let settings = json!({"guild.Invite All":false,"guild.Invite All Level":0,"guild.Accept All":false,"guild.Decline All":true});
    let keys: Vec<_> = settings.as_object().unwrap().keys().collect();
    assert_eq!(send("/v1/report", json!({"version":1,"server":"Legion","name":"Blade","at":at,"level":114,
        "profile":"Hunt","bot_controls":true,"guild_edit_revision":revision,"guild_edit_keys":keys})).await.status(), 204);
    let frame = |values: Value| json!({"server":"Legion","name":"Blade","at":at,"profile":"Hunt","revision":revision,"values":values});
    let mut unknown = settings.clone();
    unknown["guild.Show guild invites"] = json!(true);
    assert_eq!(send("/v1/guild", frame(unknown)).await.status(), 400);
    assert_eq!(send("/v1/guild", frame(settings.clone())).await.status(), 204);
    let read = async || {
        let response = api.clone().oneshot(Request::get("/api/characters/1/guild")
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap()
    };
    assert_eq!(read().await["values"], settings);

    let queue = async |changes: Value| api.clone().oneshot(Request::post("/api/characters/1/commands")
        .header("cookie", format!("sroster_session={friend}"))
        .header("x-csrf-token", "fixture-csrf").header("content-type", "application/json")
        .body(Body::from(json!({"action":"set_guild","request_id":uuid::Uuid::new_v4(),
            "parameters":{"profile":"Hunt","expected_revision":revision,"changes":changes}}).to_string())).unwrap())
        .await.unwrap().status();
    let changes = json!({"guild.Invite All":true,"guild.Invite All Level":120,"guild.Accept All":true,"guild.Decline All":false});
    assert_eq!(queue(changes.clone()).await, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(queue(json!({"guild.Invite All Level":-1})).await, 400);
    assert_eq!(queue(json!({"guild.Invite All Level":2147483648_u64})).await, 400);
    assert_eq!(queue(json!({"guild.Invite All":0})).await, 400);
    assert_eq!(queue(changes.clone()).await, 202);
    let target = json!({"server":"Legion","name":"Blade"});
    let claimed = send("/v1/commands/next", target.clone()).await;
    let claim: Value = serde_json::from_slice(&to_bytes(claimed.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(claim["command"]["action"], "set_guild");
    assert_eq!(claim["command"]["parameters"]["changes"], changes);
    assert_eq!(queue(changes).await, 202);
    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.profile','Other') WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert!(read().await["values"].is_null());
    let rejected = send("/v1/commands/next", target).await;
    let rejected: Value = serde_json::from_slice(&to_bytes(rejected.into_body(), 4096).await.unwrap()).unwrap();
    assert!(rejected["command"].is_null());
}

#[tokio::test]
async fn academy_settings_guard_native_modes_passwords_and_join_targets() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 1;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, body: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(body.to_string())).unwrap()).await.unwrap();
    let revision = "a".repeat(64);
    let values = json!({
        "academy.accept_mode":"all", "academy.invite_mode":"listed", "academy.matching_role":"apprentice",
        "academy.Auto Graduate Level":40, "academy.Matching Require Password":false, "academy.password_status":"missing",
        "academy.list_status":"empty", "academy.Join By Name":false, "academy.Matching Player Name":"",
        "academy.Join By Title":false, "academy.Matching Join Title":"",
    });
    let keys: Vec<_> = values.as_object().unwrap().keys().collect();
    assert_eq!(send("/v1/report", json!({"version":1,"server":"Legion","name":"Blade","at":at,"level":114,
        "profile":"Hunt","bot_controls":true,"academy_edit_revision":revision,"academy_edit_keys":keys})).await.status(), 204);
    let frame = |values: Value| json!({"server":"Legion","name":"Blade","at":at,"profile":"Hunt",
        "revision":revision,"values":values});
    let mut private = values.clone();
    private["academy.Matching Password"] = json!("local-only");
    assert_eq!(send("/v1/academy", frame(private)).await.status(), 400);
    assert_eq!(send("/v1/academy", frame(values.clone())).await.status(), 204);
    let read = api.clone().oneshot(Request::get("/api/characters/1/academy")
        .header("cookie", format!("sroster_session={friend}")).body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(read.status(), 200);
    let read: Value = serde_json::from_slice(&to_bytes(read.into_body(), 12_000).await.unwrap()).unwrap();
    assert_eq!(read["values"], values);
    assert_eq!(read["revision"], revision);

    let queue = async |changes: Value| api.clone().oneshot(Request::post("/api/characters/1/commands")
        .header("cookie", format!("sroster_session={friend}"))
        .header("x-csrf-token", "fixture-csrf").header("content-type", "application/json")
        .body(Body::from(json!({"action":"set_academy","request_id":uuid::Uuid::new_v4(),
            "parameters":{"profile":"Hunt","expected_revision":revision,"changes":changes}}).to_string())).unwrap())
        .await.unwrap().status();
    let changes = json!({"academy.accept_mode":"listed","academy.matching_role":"assistant",
        "academy.Auto Graduate Level":255,
        "academy.Join By Name":true,"academy.Matching Player Name":"Scout",
        "academy.Join By Title":true,"academy.Matching Join Title":"Evening party"});
    assert_eq!(queue(changes.clone()).await, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(queue(json!({"academy.Auto Graduate Level":0})).await, 400);
    assert_eq!(queue(json!({"academy.matching_role":"conflict"})).await, 400);
    assert_eq!(queue(json!({"academy.list_status":"native"})).await, 400);
    assert_eq!(queue(json!({"academy.Matching Require Password":true})).await, 409);
    assert_eq!(queue(json!({"academy.Join By Name":true})).await, 409);
    assert_eq!(queue(json!({"academy.Join By Title":true})).await, 409);
    assert_eq!(queue(changes.clone()).await, 202);
    let target = json!({"server":"Legion","name":"Blade"});
    let claimed = send("/v1/commands/next", target.clone()).await;
    let claim: Value = serde_json::from_slice(&to_bytes(claimed.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(claim["command"]["action"], "set_academy");
    assert_eq!(claim["command"]["parameters"]["changes"], changes);
    assert_eq!(queue(changes).await, 202);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='read' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    let rejected = send("/v1/commands/next", target).await;
    let rejected: Value = serde_json::from_slice(&to_bytes(rejected.into_body(), 4096).await.unwrap()).unwrap();
    assert!(rejected["command"].is_null());
}

#[tokio::test]
async fn exchange_setting_requires_a_current_saved_boolean_and_gameplay_access() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 1;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, body: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(body.to_string())).unwrap()).await.unwrap();
    let key = "inventory.Reject Exchange Requests";
    let revision = "e".repeat(64);
    assert_eq!(send("/v1/report", json!({"version":1,"server":"Legion","name":"Blade","at":at,"level":114,
        "profile":"Hunt","bot_controls":true,"exchange_edit_revision":revision,"exchange_edit_keys":[key]})).await.status(), 204);
    let frame = |values: Value| json!({"server":"Legion","name":"Blade","at":at,"profile":"Hunt",
        "revision":revision,"values":values});
    assert_eq!(send("/v1/exchange", frame(json!({(key):0}))).await.status(), 400);
    assert_eq!(send("/v1/exchange", frame(json!({(key):false}))).await.status(), 204);
    let read = api.clone().oneshot(Request::get("/api/characters/1/exchange")
        .header("cookie", format!("sroster_session={friend}")).body(Body::empty()).unwrap()).await.unwrap();
    let read: Value = serde_json::from_slice(&to_bytes(read.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(read["values"], json!({(key):false}));
    assert_eq!(read["fields"][0]["key"], key);
    let queue = async |changes: Value| api.clone().oneshot(Request::post("/api/characters/1/commands")
        .header("cookie", format!("sroster_session={friend}"))
        .header("x-csrf-token", "fixture-csrf").header("content-type", "application/json")
        .body(Body::from(json!({"action":"set_exchange","request_id":uuid::Uuid::new_v4(),
            "parameters":{"profile":"Hunt","expected_revision":revision,"changes":changes}}).to_string())).unwrap())
        .await.unwrap().status();
    let changes = json!({(key):true});
    assert_eq!(queue(changes.clone()).await, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(queue(json!({"inventory.Show requests":true})).await, 400);
    assert_eq!(queue(json!({(key):false})).await, 409);
    assert_eq!(queue(changes.clone()).await, 202);
    let target = json!({"server":"Legion","name":"Blade"});
    let claimed = send("/v1/commands/next", target.clone()).await;
    let claim: Value = serde_json::from_slice(&to_bytes(claimed.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(claim["command"]["action"], "set_exchange");
    assert_eq!(claim["command"]["parameters"]["changes"], changes);
    assert_eq!(queue(changes).await, 202);
    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.profile','Other') WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    let claimed = send("/v1/commands/next", target).await;
    let claim: Value = serde_json::from_slice(&to_bytes(claimed.into_body(), 4096).await.unwrap()).unwrap();
    assert!(claim["command"].is_null());
}

#[tokio::test]
async fn training_coordinate_previews_resolve_outdoor_and_cave_forms_without_enqueuing() {
    let (_tmp, app, friend) = fixture().await;
    let revision = "a".repeat(64);
    let saved = json!([
        {"name":"Field","enabled":true,"radius_based":true,"region":23686,"z":-6.5},
        {"name":"Cave","enabled":false,"radius_based":true,"region":32769,"z":4.0},
        {"name":"Old","enabled":false,"radius_based":true},
        {"name":"Polygon","enabled":false,"region":23686},
    ]);
    let expected = revision.clone();
    app.db(move |db| {
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.profile','Hunt','$.training_area_edit_revision',?1)
            WHERE id=1", [&expected])?;
        db.execute("INSERT INTO training_frames(character,installation,account,profile,at,areas,area_revision)
            SELECT id,installation_id,account_id,'Hunt',reported_at,?1,?2 FROM sroster_character WHERE id=1",
            params![saved.to_string(), expected])?;
        Ok(())
    }).await.unwrap();
    let service = router(app.clone());
    let preview = async |area: &str, text: &str, revision: &str, csrf: &str| {
        let response = service.clone().oneshot(Request::post("/api/characters/1/training/coordinates")
            .header("cookie", format!("sroster_session={friend}"))
            .header("content-type", "application/json")
            .header("x-csrf-token", csrf)
            .body(Body::from(json!({"profile":"Hunt","area":area,"text":text,"expected_revision":revision}).to_string()))
            .unwrap()).await.unwrap();
        let status = response.status();
        let body: Value = serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap();
        (status, body)
    };
    let csrf = "fixture-csrf";
    assert_eq!(preview("Field", "-192,0", &revision, csrf).await.0, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(preview("Field", "-192,0", &revision, "wrong").await.0, 403);
    let (status, point) = preview("Field", " -192, 0 ", &revision, csrf).await;
    assert_eq!(status, 200);
    assert_eq!(point, json!({"region":23686,"x":-192.0,"y":0.0,"z":-6.5}));
    assert_eq!(preview("Field", "-192.01,0", &revision, csrf).await.1["region"], 23685);
    assert_eq!(preview("Cave", "-32767,21,22", &revision, csrf).await.1,
        json!({"region":32769,"x":21.0,"y":22.0,"z":4.0}));
    assert_eq!(preview("Cave", "32769,21,22,-5.75", &revision, csrf).await.1["z"], -5.75);
    assert_eq!(preview("Old", "23686,3,4", &revision, csrf).await.1["z"], 0.0);
    assert_eq!(preview("Cave", "21,22", &revision, csrf).await.0, 400);
    for text in ["0,21,22", "-32769,21,22", "65536,21,22", "NaN,22", "-100000,22", "1,2\n", "1,2,3,4,5"] {
        assert_eq!(preview("Field", text, &revision, csrf).await.0, 400);
    }
    assert_eq!(preview("Polygon", "21,22", &revision, csrf).await.0, 409);
    assert_eq!(preview("Field", "21,22", &"b".repeat(64), csrf).await.0, 409);
    app.db(|db| {
        assert!(!db.prepare("SELECT 1 FROM gameplay_commands")?.exists([])?);
        db.execute("UPDATE sroster_character SET received_at=datetime('now','-91 seconds') WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(preview("Field", "21,22", &revision, csrf).await.0, 409);
}

#[tokio::test]
async fn training_current_position_is_previewed_for_the_exact_report_and_edit_scope() {
    let (_tmp, app, friend) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let session = "c".repeat(32);
    let observed_session = session.clone();
    let revision = "a".repeat(64);
    let expected = revision.clone();
    let at = chrono::Utc::now().timestamp() - 1;
    let previous = json!({"region":23686,"x":-192.0,"y":0.0,"z":-6.5});
    let saved = json!([
        {"name":"Field","enabled":true,"radius_based":true,"region":23686,"z":-6.5},
        {"name":"Polygon","enabled":false,"region":23686},
    ]);
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?2,latest=json_set(latest,
            '$.profile','Hunt','$.training_area_edit_revision',?1,'$.region',23686,'$.x',-192.0,'$.y',0.0,'$.z',-6.5)
            WHERE id=1", params![expected, at])?;
        crate::social::bind_report(db, 1, 1, None, None, Some(&observed_session))?;
        db.execute("INSERT INTO training_frames(character,installation,account,profile,at,areas,area_revision)
            SELECT id,installation_id,account_id,'Hunt',reported_at,?1,?2 FROM sroster_character WHERE id=1",
            params![saved.to_string(), expected])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let preview = async |input: &Value| {
        let response = api.clone().oneshot(Request::post("/api/characters/1/training/coordinates")
            .header("cookie", format!("sroster_session={friend}")).header("content-type", "application/json")
            .header("x-csrf-token", "fixture-csrf")
            .body(Body::from(input.to_string())).unwrap()).await.unwrap();
        let status = response.status();
        let data: Value = serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap();
        (status, data)
    };
    let create = json!({"profile":"Hunt","expected_revision":revision,"current":true});
    assert_eq!(preview(&create).await.0, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(preview(&create).await, (StatusCode::OK, previous.clone()));
    let current = json!({"region":32769,"x":23.0,"y":-7.0,"z":0.0});
    let live = json!({"server":"Legion","name":"Blade","at":at,"game_session":session,
        "sequence":1,"teleport":1,"position":current});
    let response = api.clone().oneshot(Request::post("/v1/telemetry/live")
        .header("authorization", format!("Bearer {credential}")).header("content-type", "application/json")
        .body(Body::from(live.to_string())).unwrap()).await.unwrap();
    assert_eq!(response.status(), 204);
    assert_eq!(preview(&create).await, (StatusCode::OK, current.clone()));
    let mut edit = create.clone();
    edit["area"] = json!("Field");
    assert_eq!(preview(&edit).await, (StatusCode::OK, current));
    for area in ["field", "Polygon", "Missing"] {
        edit["area"] = json!(area);
        assert_eq!(preview(&edit).await.0, 409);
    }
    edit["area"] = json!("Field");
    edit["text"] = json!("32769,1,2,3");
    assert_eq!(preview(&edit).await.0, 400);
    let mut stale = create.clone();
    stale["expected_revision"] = json!("b".repeat(64));
    assert_eq!(preview(&stale).await.0, 409);
    app.db(move |db| {
        assert!(!db.prepare("SELECT 1 FROM gameplay_commands")?.exists([])?);
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at + 1])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(preview(&create).await, (StatusCode::OK, previous));
    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_remove(latest,'$.z') WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(preview(&create).await.0, 409);
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(preview(&create).await.0, 404);
}

#[tokio::test]
async fn standalone_builder_rechecks_local_choices_and_permission_at_claim() {
    let (_temp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let digest = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 2;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, value: Value| {
        let request = Request::post(path).header("content-type", "application/json");
        let request = if path.starts_with("/v1/") {
            request.header("authorization", format!("Bearer {token}"))
        } else {
            request.header("cookie", format!("sroster_session={friend}")).header("x-csrf-token", "fixture-csrf")
        };
        api.clone().oneshot(request.body(Body::from(value.to_string())).unwrap()).await.unwrap()
    };
    let read = async || {
        let response = api.clone().oneshot(Request::get("/api/characters/1/training")
            .header("cookie", format!("sroster_session={friend}")).body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 262_144).await.unwrap()).unwrap()["standalone"].clone()
    };
    let revision = "a".repeat(64);
    let path = "b".repeat(64);
    let function = "c".repeat(64);
    let next_function = "d".repeat(64);
    let native_if = json!([{"kind":"weekday","day":2},{"kind":"time","comparison":"at_or_after","clock":"22:10"}]);
    let rule = |id: &str| json!({"predicates":native_if,"actions":[{"kind":"script","script_id":path},
        {"kind":"disable_all"},{"kind":"local_python","function_id":id}]});
    let native_frame = |id: &str| json!({"server":"Legion","name":"Blade","at":at,"profile":"Hunt",
        "standalone":{"revision":revision,"rules":[{"enabled":false,"predicates":native_if,
            "actions":["script","disable_all","local_python"]}]},
        "standalone_builder":{"scripts":[{"id":path,"label":"Night route"}],"functions":[{"id":id,"label":"Finish route"}],
            "editable_rules":[rule(id)]}});
    let queue = async |change: Value| send("/api/characters/1/commands", json!({"action":"set_training",
        "request_id":uuid::Uuid::new_v4(),"parameters":{"profile":"Hunt","expected_revision":revision,"standalone_change":change}})).await.status();
    let claim = async || {
        let response = send("/v1/commands/next", json!({"server":"Legion","name":"Blade"})).await;
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 16384).await.unwrap()).unwrap()["command"].clone()
    };
    let report = send("/v1/report", json!({"version":1,"server":"Legion","name":"Blade","at":at,"level":114,
        "profile":"Hunt","bot_controls":true,"standalone_conditions_revision":revision})).await;
    assert_eq!(report.status(), 204);
    assert_eq!(report.headers()["x-sroster-condition-functions"], "1");
    assert_eq!(report.headers()["x-sroster-condition-job-suit"], "1");
    assert_eq!(report.headers()["x-sroster-condition-item-count"], "1");
    let mut invalid = native_frame(&function);
    invalid["standalone_builder"]["editable_rules"][0]["actions"][2]["function_id"] = json!(path);
    assert_eq!(send("/v1/training", invalid).await.status(), 400);
    assert_eq!(send("/v1/training", native_frame(&function)).await.status(), 204);
    assert!(read().await.get("builder").is_none());
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET permissions='[\"conditions\"]' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read().await["builder"], json!({"scripts":[],"editable_rules":[null]}));
    assert_eq!(queue(json!({"operation":"add","rule":rule(&function)})).await, 404);
    assert_eq!(queue(json!({"operation":"enable","index":0,"script_ids":[]})).await, 409);
    assert_eq!(queue(json!({"operation":"enable","index":0,"script_ids":[path,function]})).await, 404);
    let safe = json!({"predicates":[{"kind":"not_botting"}],"actions":[{"kind":"disable_all"}]});
    assert_eq!(queue(json!({"operation":"replace","index":0,"previous_script_ids":[],"rule":safe})).await, 409);
    assert_eq!(queue(json!({"operation":"add","rule":safe})).await, 202);
    assert_eq!(claim().await["parameters"]["standalone_change"]["rule"], safe);

    let job_suit = json!({"predicates":[{"kind":"job_suit_not_equipped"}],"actions":[{"kind":"disable_all"}]});
    assert_eq!(queue(json!({"operation":"add","rule":job_suit})).await, 409);
    let mut job_frame = native_frame(&function);
    job_frame["standalone"]["rules"][0]["predicates"] = job_suit["predicates"].clone();
    job_frame["standalone"]["rules"][0]["actions"] = json!(["disable_all"]);
    job_frame["standalone_builder"]["editable_rules"][0] = job_suit.clone();
    assert_eq!(send("/v1/training", job_frame.clone()).await.status(), 400);
    job_frame["standalone_builder"]["job_suit_predicate"] = json!(true);
    assert_eq!(send("/v1/training", job_frame.clone()).await.status(), 204);
    let published = read().await;
    assert_eq!(published["builder"]["editable_rules"][0], job_suit);
    assert_eq!(published["builder"]["job_suit_predicate"], true);
    assert_eq!(queue(json!({"operation":"add","rule":job_suit})).await, 202);
    assert_eq!(claim().await["parameters"]["standalone_change"]["rule"], job_suit);
    assert_eq!(queue(json!({"operation":"enable","index":0,"script_ids":[]})).await, 202);
    assert_eq!(claim().await["parameters"]["standalone_change"]["operation"], "enable");
    assert_eq!(queue(json!({"operation":"add","rule":job_suit})).await, 202);
    assert_eq!(send("/v1/training", native_frame(&function)).await.status(), 204);
    assert!(claim().await.is_null());
    assert!(read().await["builder"].get("job_suit_predicate").is_none());

    let item_count = json!({"predicates":[{"kind":"item_count","item":"  İtem of Light","count":0}],
        "actions":[{"kind":"disable_all"}]});
    assert_eq!(queue(json!({"operation":"add","rule":item_count})).await, 409);
    let mut invalid_count = item_count.clone();
    invalid_count["predicates"][0]["count"] = json!(4_294_967_296_u64);
    assert_eq!(queue(json!({"operation":"add","rule":invalid_count})).await, 400);
    let mut item_frame = native_frame(&function);
    item_frame["standalone"]["rules"][0]["predicates"] = item_count["predicates"].clone();
    item_frame["standalone"]["rules"][0]["actions"] = json!(["disable_all"]);
    item_frame["standalone_builder"]["editable_rules"][0] = item_count.clone();
    assert_eq!(send("/v1/training", item_frame.clone()).await.status(), 400);
    item_frame["standalone_builder"]["item_count"] = json!({"suggestions":["Crest","Crest"]});
    assert_eq!(send("/v1/training", item_frame.clone()).await.status(), 400);
    item_frame["standalone_builder"]["item_count"] = json!({"suggestions":["Crest","İtem of Light"]});
    assert_eq!(send("/v1/training", item_frame.clone()).await.status(), 204);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET permissions='[]' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    let read_only = read().await;
    assert!(read_only.get("builder").is_none());
    assert_eq!(read_only["rules"][0]["predicates"], item_count["predicates"]);
    assert_eq!(queue(json!({"operation":"add","rule":item_count})).await, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET permissions='[\"conditions\"]' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    let published = read().await;
    let builder = &published["builder"];
    assert_eq!(builder["item_count"]["suggestions"][1], "İtem of Light");
    assert_eq!(builder["editable_rules"][0], item_count);
    assert_eq!(queue(json!({"operation":"add","rule":item_count})).await, 202);
    assert_eq!(claim().await["parameters"]["standalone_change"]["rule"], item_count);
    assert_eq!(queue(json!({"operation":"enable","index":0,"script_ids":[]})).await, 202);
    assert_eq!(send("/v1/training", native_frame(&function)).await.status(), 204);
    assert!(claim().await.is_null());

    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET permissions='[\"conditions\",\"run_bot\"]' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read().await["builder"]["scripts"][0]["label"], "Night route");
    assert_eq!(read().await["builder"]["functions"][0]["label"], "Finish route");
    assert_eq!(queue(json!({"operation":"add","rule":rule(&path)})).await, 409);
    assert_eq!(queue(json!({"operation":"enable","index":0,"script_ids":[function,path]})).await, 409);
    assert_eq!(queue(json!({"operation":"enable","index":0,"script_ids":[path,function]})).await, 202);
    assert_eq!(send("/v1/training", native_frame(&next_function)).await.status(), 204);
    assert!(claim().await.is_null());
    assert_eq!(queue(json!({"operation":"enable","index":0,"script_ids":[path,function]})).await, 409);
    let replace = json!({"operation":"replace","index":0,"previous_script_ids":[path,next_function],"rule":safe});
    assert_eq!(queue(replace.clone()).await, 202);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET permissions='[\"conditions\"]' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert!(claim().await.is_null());
}

#[tokio::test]
async fn standalone_conditions_use_their_own_revision_and_permission() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let digest = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 2;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, value: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}")).header("content-type", "application/json")
        .body(Body::from(value.to_string())).unwrap()).await.unwrap();
    let read = async || {
        let response = api.clone().oneshot(Request::get("/api/characters/1/training")
            .header("cookie", format!("sroster_session={friend}")).body(Body::empty()).unwrap()).await.unwrap();
        let status = response.status();
        let data = if status == 200 { serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 16384)
            .await.unwrap()).unwrap() } else { Value::Null };
        (status, data)
    };
    let queue = async |revision: &str, change: Value| api.clone().oneshot(Request::post("/api/characters/1/commands")
        .header("cookie", format!("sroster_session={friend}")).header("x-csrf-token", "fixture-csrf")
        .header("content-type", "application/json")
        .body(Body::from(json!({"action":"set_training","request_id":uuid::Uuid::new_v4(),
            "parameters":{"profile":"Hunt","expected_revision":revision,"standalone_change":change}
        }).to_string())).unwrap()).await.unwrap().status();
    let revision = "a".repeat(64);
    let newer = "b".repeat(64);
    let report = |time, profile: &str, rev: &str| json!({"version":1,"server":"Legion","name":"Blade","at":time,
        "level":114,"profile":profile,"bot_controls":true,"standalone_conditions_revision":rev});
    let frame = |time, rev: &str, rules: Value| json!({"server":"Legion","name":"Blade","at":time,"profile":"Hunt",
        "standalone":{"revision":rev,"rules":rules}});
    let rules = json!([{"enabled":true,"predicates":[{"kind":"weekday","day":2},{"kind":"unsupported"}],
        "actions":["script","local_python"]},{"enabled":false,"predicates":[],"actions":[]},
        {"enabled":null,"predicates":[{"kind":"unsupported"}],"actions":["unsupported"]}]);
    let disable = json!({"operation":"disable","index":0});
    let remove = json!({"operation":"remove","index":1});
    let target = json!({"server":"Legion","name":"Blade"});
    assert_eq!(send("/v1/report", report(at, "Hunt", &revision)).await.status(), 204);
    assert!(read().await.1["standalone"].is_null());
    assert_eq!(send("/v1/training", frame(at, &newer, rules.clone())).await.status(), 409);
    let mut invalid = rules.clone();
    invalid[0]["predicates"][0]["day"] = json!(7);
    assert_eq!(send("/v1/training", frame(at, &revision, invalid)).await.status(), 400);
    assert_eq!(send("/v1/training", frame(at, &revision, rules.clone())).await.status(), 204);
    let reading = read().await.1;
    assert_eq!(reading["standalone"]["rules"], rules);
    assert!(reading["conditions"].is_null());
    assert_eq!(queue(&revision, disable.clone()).await, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET permissions='[\"training_area\"]' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(queue(&revision, disable.clone()).await, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET permissions='[\"conditions\"]' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(queue(&revision, json!({"operation":"enable","index":0})).await, 400);
    assert_eq!(queue(&revision, json!({"operation":"disable","index":1})).await, 409);
    assert_eq!(queue(&revision, json!({"operation":"remove","index":2})).await, 409);
    assert_eq!(queue(&revision, disable).await, 202);
    assert_eq!(send("/v1/report", report(at + 1, "Hunt", &newer)).await.status(), 204);
    assert!(read().await.1["standalone"]["revision"].is_null());
    assert_eq!(queue(&revision, remove.clone()).await, 409);
    assert_eq!(queue(&newer, remove.clone()).await, 409);
    let claim = send("/v1/commands/next", target.clone()).await;
    let claim: Value = serde_json::from_slice(&to_bytes(claim.into_body(), 4096).await.unwrap()).unwrap();
    assert!(claim["command"].is_null());
    assert_eq!(send("/v1/training", frame(at + 1, &newer, rules)).await.status(), 204);
    assert_eq!(queue(&newer, remove.clone()).await, 202);
    let claim = send("/v1/commands/next", target).await;
    let claim: Value = serde_json::from_slice(&to_bytes(claim.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(claim["command"]["parameters"]["standalone_change"], remove);
    assert_eq!(send("/v1/report", report(at + 2, "Another profile", &revision)).await.status(), 204);
    assert!(read().await.1["standalone"].is_null());
    app.db(|db| { db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?; Ok(()) }).await.unwrap();
    assert_eq!(read().await.0, 404);
}

#[tokio::test]
async fn training_conditions_bind_edits_to_observed_rows_and_areas() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 2;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, value: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(value.to_string())).unwrap()).await.unwrap();
    let read = async || {
        let response = api.clone().oneshot(Request::get("/api/characters/1/training")
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap()
    };
    let queue = async |revision: &str, changes: Value| api.clone().oneshot(Request::post("/api/characters/1/commands")
        .header("cookie", format!("sroster_session={friend}"))
        .header("x-csrf-token", "fixture-csrf")
        .header("content-type", "application/json")
        .body(Body::from(json!({"action":"edit_training_condition","request_id":uuid::Uuid::new_v4(),
            "parameters":{"profile":"Hunt","expected_revision":revision,"changes":changes}
        }).to_string())).unwrap()).await.unwrap().status();
    let revision = "a".repeat(64);
    let newer = "b".repeat(64);
    let report = |at, rev: &str| json!({"version":1,"server":"Legion","name":"Blade","at":at,"level":114,
        "profile":"Hunt","bot_controls":true,"training_conditions_edit_revision":rev});
    let frame = |at, rev: &str, rules: Value| json!({"server":"Legion","name":"Blade","at":at,
        "profile":"Hunt","areas":[{"name":"Hills","enabled":true},{"name":"Gorge","enabled":false}],
        "conditions":rules,"condition_revision":rev});
    let level = json!({"kind":"level","area":"Hills","level":10});
    let rules = json!([level, {"kind":"unsupported"}]);
    assert_eq!(send("/v1/report", report(at, &revision)).await.status(), 204);
    assert!(read().await["conditions"].is_null());
    assert_eq!(read().await["condition_types"], json!([]));
    assert_eq!(send("/v1/training", frame(at, &newer, rules.clone())).await.status(), 409);
    let missing = json!([{"kind":"level","area":"Unknown","level":10}]);
    assert_eq!(send("/v1/training", frame(at, &revision, missing)).await.status(), 400);
    let unsupported = json!([{"kind":"unsupported","path":"fixture route"}]);
    assert_eq!(send("/v1/training", frame(at, &revision, unsupported)).await.status(), 422);
    assert_eq!(send("/v1/training", frame(at, &revision, rules.clone())).await.status(), 204);
    assert_eq!(read().await["conditions"], rules);
    assert_eq!(read().await["condition_revision"], revision.as_str());
    assert_eq!(read().await["condition_types"], json!([{"kind":"level","min":1,"max":255,"default":1}]));

    let add = json!({"operation":"add","area":"Gorge","level":20});
    assert_eq!(queue(&revision, add.clone()).await, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(queue(&revision, json!({"operation":"add","area":"Hills","level":0})).await, 400);
    assert_eq!(queue(&revision, json!({"operation":"add","area":"Hills","level":256})).await, 400);
    for denied in [json!({"operation":"remove","index":1}), json!({"operation":"clear"}),
        json!({"operation":"add","area":"Hills","level":10}), json!({"operation":"add","area":"Unknown","level":9})] {
        assert_eq!(queue(&revision, denied).await, 409);
    }
    assert_eq!(queue(&revision, add.clone()).await, 202);
    let target = json!({"server":"Legion","name":"Blade"});
    let claim = send("/v1/commands/next", target.clone()).await;
    let claim: Value = serde_json::from_slice(&to_bytes(claim.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(claim["command"]["action"], "edit_training_condition");
    assert_eq!(claim["command"]["parameters"]["changes"], add);

    let replace = json!({"operation":"replace","index":0,"area":"Gorge","level":30});
    assert_eq!(queue(&revision, replace).await, 202);
    assert_eq!(send("/v1/report", report(at + 1, &newer)).await.status(), 204);
    let claim = send("/v1/commands/next", target).await;
    let claim: Value = serde_json::from_slice(&to_bytes(claim.into_body(), 4096).await.unwrap()).unwrap();
    assert!(claim["command"].is_null());
    assert!(read().await["condition_revision"].is_null());
    assert_eq!(read().await["condition_types"], json!([]));
    assert_eq!(send("/v1/training", frame(at + 1, &newer, json!([level]))).await.status(), 204);
    assert_eq!(queue(&newer, json!({"operation":"clear"})).await, 202);
}

#[tokio::test]
async fn training_area_edits_require_matching_frames_and_current_gameplay_grants() {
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
    let send = async |path: &str, body: Value| {
        api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap()
    };
    let read = async || {
        let response = api.clone().oneshot(Request::get("/api/characters/1/training")
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap()
    };
    let queue = async |revision: &str, changes: Value| {
        api.clone().oneshot(Request::post("/api/characters/1/commands")
            .header("cookie", format!("sroster_session={friend}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(json!({"action":"edit_training_area","request_id":uuid::Uuid::new_v4(),
                "parameters":{"profile":"Hunt","expected_revision":revision,"changes":changes}
            }).to_string())).unwrap()).await.unwrap().status()
    };
    let revision = "a".repeat(64);
    let newer = "b".repeat(64);
    let report = |at, rev: &str| json!({"version":1,"server":"Legion","name":"Blade","at":at,"level":114,
        "profile":"Hunt","bot_controls":true,"training_area_edit_revision":rev});
    let frame = |at, rev: &str, areas| json!({"server":"Legion","name":"Blade","at":at,"profile":"Hunt",
        "values":null,"revision":null,"areas":areas,"area_revision":rev});
    let create = json!({"operation":"create","name":"Hills","position":{"region":65535,"x":1.0,"y":2.0,"z":-3.5},
        "radius":20.0,"pick_radius":0.0});
    assert_eq!(send("/v1/report", report(at, &revision)).await.status(), 204);
    assert_eq!(send("/v1/training", frame(at, &newer, json!([]))).await.status(), 409);
    assert_eq!(send("/v1/training", frame(at, &revision, json!([]))).await.status(), 204);
    assert_eq!(read().await["area_revision"], revision.as_str());
    assert_eq!(queue(&revision, create.clone()).await, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    let mut no_region = create.clone();
    no_region["position"]["region"] = json!(0);
    assert_eq!(queue(&revision, no_region).await, 400);
    let mut includes_path = create.clone();
    includes_path["path"] = json!("fixture");
    assert_eq!(queue(&revision, includes_path).await, 400);
    assert_eq!(queue(&revision, create.clone()).await, 202);
    let target = json!({"server":"Legion","name":"Blade"});
    let claim = send("/v1/commands/next", target.clone()).await;
    assert_eq!(claim.status(), 200);
    let response: Value = serde_json::from_slice(&to_bytes(claim.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(response["command"]["action"], "edit_training_area");
    assert_eq!(response["command"]["parameters"]["changes"], create);
    assert_eq!(send("/v1/report", report(at + 1, &newer)).await.status(), 204);
    assert!(read().await["area_revision"].is_null());
    let update = json!({"operation":"update","name":"Hills","pick_radius":7.0});
    assert_eq!(queue(&revision, update.clone()).await, 409);
    assert_eq!(queue(&newer, update.clone()).await, 409);
    let areas = json!([
        {"name":"Hills","enabled":false,"radius":20.0,"pick_radius":0.0,"radius_based":true},
        {"name":"Polygon","enabled":true,"radius":50.0},
    ]);
    assert_eq!(send("/v1/training", frame(at + 1, &newer, areas)).await.status(), 204);
    let mut duplicate = create.clone();
    duplicate["name"] = json!("hills");
    assert_eq!(queue(&newer, duplicate).await, 409);
    assert_eq!(queue(&newer, json!({"operation":"update","name":"Hills","pick_radius":0.0})).await, 409);
    assert_eq!(queue(&newer, json!({"operation":"update","name":"Polygon","pick_radius":7.0})).await, 409);
    assert_eq!(queue(&newer, update).await, 202);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='read' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    let claim = send("/v1/commands/next", target).await;
    assert_eq!(claim.status(), 200);
    let response: Value = serde_json::from_slice(&to_bytes(claim.into_body(), 4096).await.unwrap()).unwrap();
    assert!(response["command"].is_null());

    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    let rename = json!({"operation":"rename","name":"Hills","new_name":"East Hills"});
    assert_eq!(queue(&newer, rename.clone()).await, 409); // Older publisher has no management evidence.
    let managed = "c".repeat(64);
    let mut current = report(at + 2, &managed);
    current["camp"] = json!("Live");
    let areas = json!([
        {"name":"Hills","enabled":false,"management":{"linked_conditions":2,"unresolved_reference":false}},
        {"name":"Polygon","enabled":true,"management":{"linked_conditions":0,"unresolved_reference":false}},
        {"name":"Reserved","enabled":false,"management":{"linked_conditions":0,"unresolved_reference":true}},
        {"name":"Live","enabled":false,"management":{"linked_conditions":0,"unresolved_reference":false}},
    ]);
    assert_eq!(send("/v1/report", current).await.status(), 204);
    assert_eq!(send("/v1/training", frame(at + 2, &managed, areas)).await.status(), 204);
    assert_eq!(read().await["areas"][0]["management"]["linked_conditions"], 2);
    assert_eq!(queue(&managed, json!({"operation":"rename","name":"Hills","new_name":"Hills"})).await, 400);
    assert_eq!(queue(&managed, json!({"operation":"rename","name":"Hills","new_name":"polygon"})).await, 409);
    assert_eq!(queue(&managed, json!({"operation":"rename","name":"Reserved","new_name":"New"})).await, 409);
    assert_eq!(queue(&managed, json!({"operation":"delete","name":"Hills","radius":12})).await, 400);
    for name in ["Hills", "Polygon", "Reserved", "Live", "Missing"] {
        assert_eq!(queue(&managed, json!({"operation":"delete","name":name})).await, 409);
    }
    let target = json!({"server":"Legion","name":"Blade"});
    assert_eq!(queue(&managed, rename.clone()).await, 202);
    let claim = send("/v1/commands/next", target.clone()).await;
    let response: Value = serde_json::from_slice(&to_bytes(claim.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(response["command"]["parameters"]["changes"], rename);
    let delete = json!({"operation":"delete","name":"Hills","remove_linked_conditions":true});
    assert_eq!(queue(&managed, delete).await, 202);
    let mut switched = report(at + 3, &managed);
    switched["camp"] = json!("Hills");
    assert_eq!(send("/v1/report", switched).await.status(), 204);
    let claim = send("/v1/commands/next", target).await;
    let response: Value = serde_json::from_slice(&to_bytes(claim.into_body(), 4096).await.unwrap()).unwrap();
    assert!(response["command"].is_null()); // The area became active after the delete was queued.
}

#[tokio::test]
async fn training_areas_and_edits_are_scoped_to_the_active_saved_profile() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 2;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, body: Value| {
        api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap()
    };
    let read = async || {
        let response = api.clone().oneshot(Request::get("/api/characters/1/training")
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap()
    };
    let revision = "a".repeat(64);
    let town = "b".repeat(64);
    let values = json!({
        "loop.Collision Detection":true,"loop.Navigate Drops":false,
        "loop.Skip Town Script":false,"loop.ConditionExecuteDuringScript":false,
        "loop.RetreatLowMPPercent":12.5,"loop.Monster Summon Maintain Count":3,
        "potions.UseSpeedDrug":false,"potions.OnlyUseSpeedInScript":true,
        "town.UseScriptWalkDelay":false,"town.ScriptWalkDelay":1000,
        "town.ScriptBackCoordinateDelay":15,"town.ReturnIfStuckAfter":150,
    });
    let keys: Vec<_> = values.as_object().unwrap().keys().collect();
    let report = |at, profile: &str| json!({"version":1,"server":"Legion","name":"Blade","at":at,"level":114,
        "profile":profile,"bot_controls":true,"training_edit_revision":revision,
        "training_edit_keys":keys,
        "town_edit_revision":town,"town_edit_keys":["loop.Skip Town Script"],
    });
    let frame = |areas| json!({"server":"Legion","name":"Blade","at":at,"profile":"Hunt","revision":revision,
        "values":values,"areas":areas,
    });
    let queue = async |expected: &str, changes: Value| {
        api.clone().oneshot(Request::post("/api/characters/1/commands")
            .header("cookie", format!("sroster_session={friend}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(json!({"action":"set_training","request_id":uuid::Uuid::new_v4(),"parameters":{
                "profile":"Hunt","expected_revision":expected,"changes":changes,
            }}).to_string())).unwrap()).await.unwrap().status()
    };
    assert_eq!(send("/v1/report", report(at, "Hunt")).await.status(), 204);
    assert!(read().await["areas"].is_null());
    assert_eq!(send("/v1/training", frame(json!([]))).await.status(), 204);
    assert_eq!(read().await["areas"], json!([]));
    let private_area = json!([{"name":"Hunt","enabled":true,"path":"fixture.txt"}]);
    assert_eq!(send("/v1/training", frame(private_area)).await.status(), 422);
    let duplicate = json!([{"name":"Hunt","enabled":true},{"name":"Hunt","enabled":false}]);
    assert_eq!(send("/v1/training", frame(duplicate)).await.status(), 400);
    let areas = json!([{"name":"Hunt","enabled":false,"region":65535,"x":15.5,"y":-72.0,
        "z":null,"radius":0.0,"pick_radius":12.0,"has_script":true}]);
    assert_eq!(send("/v1/training", frame(areas.clone())).await.status(), 204);
    let saved = read().await;
    assert_eq!(saved["areas"], areas);
    assert_eq!(saved["values"], values);
    assert_eq!(saved["fields"].as_array().unwrap().len(), 44);
    let changes = json!({"loop.Collision Detection":false,"loop.Skip Town Script":true,"loop.ConditionExecuteDuringScript":true,
        "loop.Navigate Drops":true,"loop.RetreatLowMPPercent":75.25,"loop.Monster Summon Maintain Count":100,
        "potions.UseSpeedDrug":true,"town.ScriptWalkDelay":600000,
        "town.ScriptBackCoordinateDelay":0,"town.ReturnIfStuckAfter":3600});
    assert_eq!(queue(&revision, changes.clone()).await, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(queue(&town, changes.clone()).await, 409);
    assert_eq!(queue(&revision, json!({"loop.Script":{}})).await, 400);
    for invalid in [
        json!({"town.ScriptWalkDelay":600001}), json!({"town.ScriptBackCoordinateDelay":3601}),
        json!({"town.ReturnIfStuckAfter":1.5}), json!({"loop.RetreatLowMPPercent":100.1}),
        json!({"loop.Monster Summon Maintain Count":101}), json!({"potions.UseSpeedDrug":1}),
    ] {
        assert_eq!(queue(&revision, invalid).await, 400);
    }
    assert_eq!(queue(&revision, json!({"loop.StayInTrainingArea":true})).await, 409);
    assert_eq!(queue(&revision, changes.clone()).await, 202);
    let response = send("/v1/commands/next", json!({"server":"Legion","name":"Blade"})).await;
    assert_eq!(response.status(), 200);
    let claimed: Value = serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(claimed["command"]["action"], "set_training");
    assert_eq!(claimed["command"]["parameters"]["changes"], changes);
    assert_eq!(send("/v1/report", report(at + 1, "Different")).await.status(), 204);
    let current = read().await;
    assert!(current["values"].is_null());
    assert!(current["areas"].is_null());
    assert!(current["revision"].is_null());
}

#[tokio::test]
async fn party_settings_require_current_grant_and_frame_and_protect_native_rules() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 2;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, body: Value| {
        api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap()
    };
    let queue = async |revision: &str, changes: Value| {
        api.clone().oneshot(Request::post("/api/characters/1/commands")
            .header("cookie", format!("sroster_session={friend}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(json!({"action":"set_party","request_id":uuid::Uuid::new_v4(),"parameters":{
                "profile":"Hunt","expected_revision":revision,"changes":changes,
            }}).to_string())).unwrap()).await.unwrap().status()
    };
    let keys = ["party.accept_mode","party.leave_mode","party.Accept Delay","party.AutoAcceptParty","party.distribution",
        "party.InviteList","party.Party Leader Names","party.Matching Player Name","party.MatchingTitle",
        "party.Matching Join Title","party.matchingStartLvl","party.matchingEndLvl","party.DoNotRemoveMatching",
        "party.PartySelectOnSpawn","party.Block Players","party.Accept FGW","party.Require Password","party.password_status",
        "taxi.Cost","taxi.Kick","taxi.Auto Add","taxi.Auto Blacklist","taxi.Blacklist After","taxi.Blacklist",
        "party.Taxi Exchange Message","party.Taxi Kick Message","party.Taxi Kick Delay",
        "union.AcceptUnionPartyInvites","union.AutoUnionPartyInvite",
        "union.UnionPartyInvite","union.UnionPartyAccept","union.distribution"];
    let report = |at, revision: &str| json!({"version":1,"server":"Legion","name":"Blade","at":at,"level":114,
        "profile":"Hunt","bot_controls":true,"party_edit_revision":revision,"party_edit_keys":keys,
    });
    let frame = |at, revision: &str, values| json!({"server":"Legion","name":"Blade","at":at,
        "profile":"Hunt","revision":revision,"values":values,
    });
    let revision = "a".repeat(64);
    let newer = "b".repeat(64);
    let mut values = json!({
        "party.accept_mode":"conflict","party.leave_mode":"unlisted_leader","party.Accept Delay":0,
        "party.AutoAcceptParty":false,"party.distribution":"exp_share_items_share",
        "party.InviteList":["^(Cleric|Bard)$","^Leader$"],"party.Party Leader Names":["Leader"],
        "party.Matching Player Name":"","party.MatchingTitle":"Listing","party.Matching Join Title":"Other group",
        "party.matchingStartLvl":1,"party.matchingEndLvl":140,"party.DoNotRemoveMatching":false,
        "party.PartySelectOnSpawn":false,"party.Block Players":false,"party.Accept FGW":false,
        "party.Require Password":false,"party.password_status":"missing",
        "taxi.Cost":1_000_000,"taxi.Kick":false,"taxi.Auto Add":false,"taxi.Auto Blacklist":false,
        "taxi.Blacklist After":1,"taxi.Blacklist":["Passenger"],"party.Taxi Exchange Message":"Pay %0 gold",
        "party.Taxi Kick Message":"%0 minutes left","party.Taxi Kick Delay":5,
        "union.AcceptUnionPartyInvites":false,"union.AutoUnionPartyInvite":true,
        "union.UnionPartyInvite":[],"union.UnionPartyAccept":["^(Cleric|Bard)$"],
        "union.distribution":"exp_free_items_random",
    });
    assert_eq!(send("/v1/report", report(at, &revision)).await.status(), 204);
    let mut secret = values.clone();
    secret["party.Password"] = json!("fixture");
    assert_eq!(send("/v1/party", frame(at, &revision, secret)).await.status(), 400);
    assert_eq!(send("/v1/party", frame(at, &revision, values.clone())).await.status(), 204);
    let reply = api.clone().oneshot(Request::get("/api/characters/1/party")
        .header("cookie", format!("sroster_session={friend}"))
        .body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(reply.status(), 200);
    let read: Value = serde_json::from_slice(&to_bytes(reply.into_body(), 16384).await.unwrap()).unwrap();
    assert_eq!(read["values"], values);
    for key in ["party.distribution", "union.distribution"] {
        let distribution = read["fields"].as_array().unwrap().iter()
            .find(|field| field["key"] == key).unwrap();
        assert!(distribution["choices"].as_array().unwrap().iter().all(|choice| choice["read_only"] == true));
    }
    let exchange = read["fields"].as_array().unwrap().iter()
        .find(|field| field["key"] == "party.Taxi Exchange Message").unwrap();
    assert_eq!(exchange["section"], "Taxi Options");
    assert_eq!(exchange["group"], "Messages");
    let mut changes = json!({"party.accept_mode":"listed","party.InviteList":["^Bard$","^(Cleric|Bard)$"],
        "party.Party Leader Names":["Bard"],"party.Matching Player Name":"Bard",
        "party.leave_mode":"training_area","party.Accept Delay":3600,"party.MatchingTitle":"⚔ Night party",
        "party.Matching Join Title":"","party.matchingStartLvl":255,"party.matchingEndLvl":255,
        "party.DoNotRemoveMatching":true,
        "party.PartySelectOnSpawn":true,"party.Block Players":true,"party.Accept FGW":true,
        "taxi.Cost":100_000_000_000_u64,"taxi.Kick":true,"taxi.Auto Add":true,"taxi.Auto Blacklist":true,
        "taxi.Blacklist After":1000,"taxi.Blacklist":["AnotherPassenger"],
        "party.Taxi Exchange Message":"Exchange %0", "party.Taxi Kick Message":"Time remaining: %0 minutes",
        "party.Taxi Kick Delay":1440,
        "union.AcceptUnionPartyInvites":true,"union.AutoUnionPartyInvite":false,
        "union.UnionPartyInvite":["^Leader$"],"union.UnionPartyAccept":[]});
    assert_eq!(queue(&revision, changes.clone()).await, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    for change in [json!({"party.accept_mode":"unset"}), json!({"party.Matching Player Name":"Bard | Cleric"}),
        json!({"party.distribution":"unrecognized"}),
        json!({"union.distribution":"unrecognized"}), json!({"union.distribution":1}),
        json!({"party.Accept Delay":3601}), json!({"party.matchingEndLvl":0}),
        json!({"party.MatchingTitle":"A\nB"}), json!({"party.Matching Join Title":"🚀".repeat(33)}),
        json!({"taxi.Cost":100_000_000_001_u64}), json!({"taxi.Blacklist After":1001}),
        json!({"party.Taxi Kick Delay":1441}), json!({"party.Taxi Kick Message":"🚀".repeat(101)}),
        json!({"party.Password":"fixture"}), json!({"party.password_status":"configured"}),
        json!({"party.leave_mode":"conflict"})] {
        assert_eq!(queue(&revision, change).await, 400);
    }
    for change in [
        json!({"party.distribution":"exp_share_items_distribution"}),
        json!({"party.InviteList":["^Bard.*$"]}),
        json!({"party.InviteList":["^(Cleric|Bard)$","^(Cleric|Bard)$"]}),
        json!({"party.Party Leader Names":["^Leader$"]}),
        json!({"party.Join By Title":true}),
        json!({"party.AutoAcceptParty":false}),
        json!({"party.matchingStartLvl":141}),
        json!({"party.matchingStartLvl":100,"party.matchingEndLvl":99}),
        json!({"party.Require Password":true}),
        json!({"taxi.Blacklist":["^Passenger$"]}),
        json!({"taxi.Blacklist":["Passenger","Passenger"]}),
        json!({"union.UnionPartyInvite":["^(Cleric|Bard)$"]}),
    ] {
        assert_eq!(queue(&revision, change).await, 409);
    }
    assert_eq!(queue(&revision, changes.clone()).await, 202);
    assert_eq!(send("/v1/report", report(at + 1, &newer)).await.status(), 204);
    assert_eq!(queue(&newer, changes.clone()).await, 409);
    let target = json!({"server":"Legion","name":"Blade"});
    let claim = send("/v1/commands/next", target.clone()).await;
    let receipt: Value = serde_json::from_slice(&to_bytes(claim.into_body(), 4096).await.unwrap()).unwrap();
    assert!(receipt["command"].is_null());
    values["party.password_status"] = json!("configured");
    values["party.distribution"] = json!("unrecognized");
    changes["party.Require Password"] = json!(true);
    assert_eq!(send("/v1/party", frame(at + 1, &newer, values)).await.status(), 204);
    assert_eq!(queue(&newer, changes.clone()).await, 202);
    let claim = send("/v1/commands/next", target).await;
    assert_eq!(claim.status(), 200);
    let receipt: Value = serde_json::from_slice(&to_bytes(claim.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(receipt["command"]["action"], "set_party");
    assert_eq!(receipt["command"]["parameters"]["changes"], changes);
    app.db(|db| {
        assert_eq!(db.query_row("SELECT COUNT(*) FROM gameplay_commands WHERE action='set_party' AND status='cancelled'",
            [], |r| r.get::<_, i64>(0))?, 1);
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn party_type_choices_follow_the_qualified_publisher_and_saved_profile() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let digest = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 6;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let publish = async |path: &str, payload: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}")).header("content-type", "application/json")
        .body(Body::from(payload.to_string())).unwrap()).await.unwrap();
    let read = async || {
        let response = api.clone().oneshot(Request::get("/api/characters/1/party")
            .header("cookie", format!("sroster_session={friend}")).body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 32768).await.unwrap()).unwrap()
    };
    let queue = async |revision: &str, distribution: &str| api.clone().oneshot(Request::post("/api/characters/1/commands")
        .header("cookie", format!("sroster_session={friend}")).header("x-csrf-token", "fixture-csrf")
        .header("content-type", "application/json")
        .body(Body::from(json!({"action":"set_party","request_id":uuid::Uuid::new_v4(),"parameters":{
            "profile":"Hunt","expected_revision":revision,"changes":{"party.distribution":distribution}
        }}).to_string())).unwrap()).await.unwrap().status();
    let claim = async || {
        let response = publish("/v1/commands/next", json!({"server":"Legion","name":"Blade"})).await;
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap()["command"].clone()
    };
    let report = |time, revision: &str, locale, edit| json!({"version":1,"server":"Legion","name":"Blade","at":time,
        "level":114,"profile":"Hunt","game_locale":locale,"bot_controls":true,"party_distribution_edit":edit,
        "party_edit_revision":revision,"party_edit_keys":["party.distribution","party.PartyAllowInvite"]});
    let settings = |time, revision: &str, legacy: &str, extension: Option<&str>| {
        json!({"server":"Legion","name":"Blade","at":time,"profile":"Hunt","revision":revision,
            "values":{"party.distribution":legacy,"party.PartyAllowInvite":false},"party_distribution":extension})
    };
    let legacy = "a".repeat(64);
    let current = "b".repeat(64);
    let unsupported = "c".repeat(64);
    let result = "d".repeat(64);
    let dist_both = "exp_distribution_items_distribution";
    let dist_item = "exp_share_items_distribution";
    let share_items = "exp_distribution_items_share";
    assert_eq!(publish("/v1/report", report(at, &legacy, 22, false)).await.status(), 204);
    assert_eq!(publish("/v1/party", settings(at, &legacy, BOTH_SHARED, None)).await.status(), 204);
    assert_eq!(read().await["values"][PARTY_DISTRIBUTION], BOTH_SHARED);
    assert_eq!(publish("/v1/report", report(at + 1, &current, 22, true)).await.status(), 204);
    assert_eq!(publish("/v1/party", settings(at + 1, &current, BOTH_SHARED, Some(dist_both))).await.status(), 400);
    assert_eq!(publish("/v1/party", settings(at + 1, &current, "unrecognized", Some(dist_both))).await.status(), 204);
    let readout = read().await;
    assert_eq!(readout["values"][PARTY_DISTRIBUTION], dist_both);
    let field = readout["fields"].as_array().unwrap().iter().find(|field| field["key"] == PARTY_DISTRIBUTION).unwrap();
    let choices: Vec<_> = field["choices"].as_array().unwrap().iter().filter(|choice| choice["read_only"] != true)
        .map(|choice| choice["value"].as_str().unwrap()).collect();
    assert_eq!(choices, [dist_both, dist_item, share_items, BOTH_SHARED]);
    assert_eq!(queue(&current, dist_item).await, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(queue(&current, dist_both).await, 409);
    assert_eq!(queue(&current, "unrecognized").await, 400);
    assert_eq!(queue(&current, dist_item).await, 202);
    assert_eq!(publish("/v1/report", report(at + 2, &unsupported, 18, true)).await.status(), 204);
    assert_eq!(publish("/v1/party", settings(at + 2, &unsupported, "unrecognized", Some(dist_both))).await.status(), 409);
    assert_eq!(publish("/v1/party", settings(at + 2, &unsupported, "unrecognized", None)).await.status(), 204);
    assert_eq!(queue(&unsupported, dist_item).await, 409);
    assert!(claim().await.is_null());
    assert_eq!(publish("/v1/report", report(at + 3, &result, 22, true)).await.status(), 204);
    assert_eq!(queue(&result, share_items).await, 409);
    assert_eq!(publish("/v1/party", settings(at + 3, &result, "unrecognized", Some(dist_item))).await.status(), 204);
    assert_eq!(queue(&result, share_items).await, 202);
    assert_eq!(claim().await["parameters"]["changes"][PARTY_DISTRIBUTION], share_items);
}

#[tokio::test]
async fn trace_options_are_scoped_to_the_active_profile_and_gameplay_grant() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 2;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, value: Value| {
        api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(Body::from(value.to_string())).unwrap()).await.unwrap()
    };
    let read = async || {
        api.clone().oneshot(Request::get("/api/characters/1/trace")
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap()
    };
    let queue = async |revision: &str, changes: Value| {
        api.clone().oneshot(Request::post("/api/characters/1/commands")
            .header("cookie", format!("sroster_session={friend}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(json!({"action":"set_trace","request_id":uuid::Uuid::new_v4(),"parameters":{
                "profile":"Hunt","expected_revision":revision,"changes":changes
            }}).to_string())).unwrap()).await.unwrap().status()
    };
    let revision = "e".repeat(64);
    let new_revision = "f".repeat(64);
    let report = |at, profile: &str, edit: &str| json!({
        "version":1,"server":"Legion","name":"Blade","at":at,"level":114,
        "profile":profile,"bot_controls":true,"trace_edit_revision":edit,
        "trace_edit_keys":["trace.Distance","trace.Game","trace.Party Buffs","trace.Name"]
    });
    let values = json!({"trace.Distance":12.5,"trace.Game":false,"trace.Party Buffs":true});
    let frame = |at, profile: &str, revision: &str, values| json!({
        "server":"Legion","name":"Blade","at":at,"profile":profile,"revision":revision,"values":values
    });
    assert_eq!(send("/v1/report", report(at, "Hunt", &revision)).await.status(), 204);
    let mut unscoped = values.clone();
    unscoped["trace.Name"] = json!("FixtureTarget");
    assert_eq!(send("/v1/trace", frame(at, "Hunt", &revision, unscoped)).await.status(), 400);
    assert_eq!(send("/v1/trace", frame(at, "Hunt", &revision, values.clone())).await.status(), 204);
    let response = read().await;
    assert_eq!(response.status(), 200);
    let saved: Value = serde_json::from_slice(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap();
    assert_eq!(saved["values"], values);
    assert_eq!(saved["fields"].as_array().unwrap().len(), 7);
    let changes = json!({"trace.Distance":1000,"trace.Game":true});
    assert_eq!(queue(&revision, changes.clone()).await, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(queue(&new_revision, changes.clone()).await, 409);
    for invalid in [json!({"trace.Distance":12.5}), json!({"trace.Distance":1001}), json!({"trace.Name":"Other"})] {
        assert_eq!(queue(&revision, invalid).await, 400);
    }
    assert_eq!(queue(&revision, json!({"trace.Buffs":true})).await, 409);
    assert_eq!(queue(&revision, changes.clone()).await, 202);
    assert_eq!(send("/v1/report", report(at + 1, "Hunt", &new_revision)).await.status(), 204);
    assert_eq!(queue(&new_revision, changes.clone()).await, 409);
    let target = json!({"server":"Legion","name":"Blade"});
    let response = send("/v1/commands/next", target.clone()).await;
    let claim: Value = serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap();
    assert!(claim["command"].is_null());
    assert_eq!(send("/v1/trace", frame(at + 1, "Hunt", &new_revision, values)).await.status(), 204);
    assert_eq!(queue(&new_revision, changes.clone()).await, 202);
    let response = send("/v1/commands/next", target).await;
    let claim: Value = serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(claim["command"]["action"], "set_trace");
    assert_eq!(claim["command"]["parameters"]["changes"], changes);
    assert_eq!(send("/v1/report", report(at + 2, "Camp", &new_revision)).await.status(), 204);
    let observed: Value = serde_json::from_slice(&to_bytes(read().await.into_body(), 8192).await.unwrap()).unwrap();
    assert_eq!(observed["profile"], "Camp");
    assert!(observed["values"].is_null());
}

#[tokio::test]
async fn auto_configure_reads_and_edits_observed_booleans_in_the_current_scope() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 2;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, value: Value| {
        api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(Body::from(value.to_string())).unwrap()).await.unwrap()
    };
    let read = async || api.clone().oneshot(Request::get("/api/characters/1/auto_configure")
        .header("cookie", format!("sroster_session={friend}"))
        .body(Body::empty()).unwrap()).await.unwrap();
    let queue = async |expected_revision: &str, changes: Value| {
        api.clone().oneshot(Request::post("/api/characters/1/commands")
            .header("cookie", format!("sroster_session={friend}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(json!({"action":"set_auto_configure","request_id":uuid::Uuid::new_v4(),"parameters":{
                "profile":"Hunt","expected_revision":expected_revision,"changes":changes
            }}).to_string())).unwrap()).await.unwrap().status()
    };
    let revision = "e".repeat(64);
    let frame = |profile: &str, values| json!({
        "server":"Legion","name":"Blade","at":at,"profile":profile,"revision":revision,"values":values
    });
    let report = |at, profile: &str| json!({
        "version":1,"server":"Legion","name":"Blade","at":at,"level":114,"profile":profile,
        "bot_controls":true,"auto_configure_edit_revision":revision,
        "auto_configure_edit_keys":["options.Auto Configure","options.Shared Pick Filter","configure.Script Buffs"]
    });
    assert_eq!(send("/v1/report", report(at, "Hunt")).await.status(), 204);
    let values = json!({"options.Auto Configure":false,"options.Shared Pick Filter":false,"configure.Script Buffs":false});
    let changes = json!({"options.Auto Configure":true,"options.Shared Pick Filter":true,"configure.Script Buffs":true});
    assert_eq!(send("/v1/auto_configure", frame("Camp", values.clone())).await.status(), 409);
    assert_eq!(send("/v1/auto_configure", frame("Hunt", json!({"options.Auto Configure":0}))).await.status(), 400);
    assert_eq!(send("/v1/auto_configure", frame("Hunt", json!({"configure.Script Buffs":"false"}))).await.status(), 400);
    assert_eq!(send("/v1/auto_configure", frame("Hunt", values.clone())).await.status(), 204);
    let response = read().await;
    assert_eq!(response.status(), 200);
    let saved: Value = serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(saved["values"], values);
    assert_eq!(saved["fields"].as_array().unwrap().len(), 4);
    assert_eq!(queue(&revision, changes.clone()).await, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(queue(&revision, values).await, 409);
    assert_eq!(queue(&revision, json!({"configure.Attacks And Buffs Only":true})).await, 409);
    assert_eq!(queue(&revision, changes.clone()).await, 202);
    let claim = send("/v1/commands/next", json!({"server":"Legion","name":"Blade"})).await;
    let claim: Value = serde_json::from_slice(&to_bytes(claim.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(claim["command"]["action"], "set_auto_configure");
    assert_eq!(claim["command"]["parameters"]["changes"], changes);
    assert_eq!(send("/v1/report", report(at + 1, "Camp")).await.status(), 204);
    let saved: Value = serde_json::from_slice(&to_bytes(read().await.into_body(), 4096).await.unwrap()).unwrap();
    assert!(saved["values"].is_null());
    assert_eq!(queue(&revision, changes).await, 409);
}

#[tokio::test]
async fn bot_notifications_save_observed_booleans_for_the_current_profile() {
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
    let send = async |path: &str, body: Value| {
        api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap()
    };
    let get = async || api.clone().oneshot(Request::get("/api/characters/1/bot_notifications")
        .header("cookie", format!("sroster_session={friend}"))
        .body(Body::empty()).unwrap()).await.unwrap();
    let read = async || {
        let response = get().await;
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap()
    };
    let revision = "a".repeat(64);
    let report = |at, profile: &str, edit: bool| {
        let mut body = json!({"version":1,"server":"Legion","name":"Blade","at":at,"level":114,
            "profile":profile,"bot_controls":true});
        if edit {
            body["bot_notifications_edit_revision"] = json!(revision);
            body["bot_notifications_edit_keys"] = json!(["notification.Drop","notification.Chat Logging"]);
        }
        body
    };
    let frame = |at, profile: &str, rev: Option<&str>, values: Value| json!({
        "server":"Legion","name":"Blade","at":at,"profile":profile,"revision":rev,"values":values
    });
    let queue = async |changes: Value| api.clone().oneshot(Request::post("/api/characters/1/commands")
        .header("cookie", format!("sroster_session={friend}"))
        .header("x-csrf-token", "fixture-csrf")
        .header("content-type", "application/json")
        .body(Body::from(json!({"action":"set_bot_notifications","request_id":uuid::Uuid::new_v4(),
            "parameters":{"profile":"Hunt","expected_revision":revision,"changes":changes}
        }).to_string())).unwrap()).await.unwrap().status();

    let path = "/v1/bot_notifications";
    let saved = json!({"notification.Drop":true,"notification.Chat Logging":false});
    let changes = json!({"notification.Drop":false,"notification.Chat Logging":true});
    assert_eq!(send("/v1/report", report(at, "Hunt", false)).await.status(), 204);
    assert_eq!(send(path, frame(at, "Hunt", None, saved.clone())).await.status(), 204);
    let read_only = read().await;
    assert_eq!(read_only["values"], saved);
    assert!(read_only["revision"].is_null());

    assert_eq!(send("/v1/report", report(at + 1, "Hunt", true)).await.status(), 204);
    let rev = Some(revision.as_str());
    for invalid in [json!({"notification.Drop":1}), json!({"notification.Contents":"private text"})] {
        assert_eq!(send(path, frame(at + 1, "Hunt", rev, invalid)).await.status(), 400);
    }
    assert_eq!(send(path, frame(at + 1, "Camp", rev, saved.clone())).await.status(), 409);
    assert_eq!(send(path, frame(at + 1, "Hunt", rev, json!({"notification.Drop":true}))).await.status(), 409);
    assert_eq!(send(path, frame(at + 1, "Hunt", rev, saved)).await.status(), 204);
    assert_eq!(read().await["revision"], revision.as_str());
    assert_eq!(queue(changes.clone()).await, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(queue(json!({"notification.Drop":"false"})).await, 400);
    assert_eq!(queue(json!({"notification.Notification Logging":true})).await, 409);
    assert_eq!(queue(changes.clone()).await, 202);
    let target = json!({"server":"Legion","name":"Blade"});
    let claimed = send("/v1/commands/next", target.clone()).await;
    assert_eq!(claimed.status(), 200);
    let claim: Value = serde_json::from_slice(&to_bytes(claimed.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(claim["command"]["action"], "set_bot_notifications");
    assert_eq!(claim["command"]["parameters"]["changes"], changes);

    assert_eq!(queue(changes.clone()).await, 202);
    assert_eq!(send("/v1/report", report(at + 2, "Camp", false)).await.status(), 204);
    assert!(read().await["values"].is_null());
    assert_eq!(queue(changes).await, 409);
    let rejected = send("/v1/commands/next", target).await;
    let claim: Value = serde_json::from_slice(&to_bytes(rejected.into_body(), 4096).await.unwrap()).unwrap();
    assert!(claim["command"].is_null());
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(get().await.status(), 404);
}

#[tokio::test]
async fn pet_settings_save_observed_values_from_both_native_sections() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 2;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, body: Value| {
        api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap()
    };
    let get = async || {
        let response = api.clone().oneshot(Request::get("/api/characters/1/pet")
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap()
    };
    let revision = "a".repeat(64);
    let saved = json!({"attack.UseAttackPet":true,"attack.MaxGrassOfLife":3,"attack.FellowPetSPRecall":false,
        "fellow.Unique Skills":false});
    let keys: Vec<_> = saved.as_object().unwrap().keys().collect();
    assert_eq!(send("/v1/report", json!({"version":1,"server":"Legion","name":"Blade","at":at,
        "level":114,"profile":"Hunt","bot_controls":true,"pet_edit_revision":revision,"pet_edit_keys":keys})).await.status(), 204);
    assert!(get().await["values"].is_null());
    let frame = |values| json!({"server":"Legion","name":"Blade","at":at,"profile":"Hunt",
        "revision":revision,"values":values});
    assert_eq!(send("/v1/pet", frame(json!({"attack.MaxGrassOfLife":1001}))).await.status(), 400);
    assert_eq!(send("/v1/pet", frame(json!({"attack.Unmapped":true}))).await.status(), 400);
    assert_eq!(send("/v1/pet", frame(json!({"attack.UseAttackPet":true}))).await.status(), 409);
    assert_eq!(send("/v1/pet", frame(saved.clone())).await.status(), 204);
    assert_eq!(get().await["values"], saved);
    let queue = async |changes: Value| api.clone().oneshot(Request::post("/api/characters/1/commands")
        .header("cookie", format!("sroster_session={friend}"))
        .header("x-csrf-token", "fixture-csrf")
        .header("content-type", "application/json")
        .body(Body::from(json!({"action":"set_pet","request_id":uuid::Uuid::new_v4(),
            "parameters":{"profile":"Hunt","expected_revision":revision,"changes":changes}
        }).to_string())).unwrap()).await.unwrap().status();
    let changes = json!({"attack.MaxGrassOfLife":0,"attack.FellowPetSPRecall":true,"fellow.Unique Skills":true});
    assert_eq!(queue(changes.clone()).await, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(queue(json!({"attack.Attack Radius":1000})).await, 409);
    assert_eq!(queue(json!({"attack.MaxGrassOfLife":false})).await, 400);
    assert_eq!(queue(changes.clone()).await, 202);
    let target = json!({"server":"Legion","name":"Blade"});
    let claimed = send("/v1/commands/next", target.clone()).await;
    assert_eq!(claimed.status(), 200);
    let claim: Value = serde_json::from_slice(&to_bytes(claimed.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(claim["command"]["action"], "set_pet");
    assert_eq!(claim["command"]["parameters"]["changes"], changes);
    assert_eq!(queue(changes.clone()).await, 202);
    assert_eq!(send("/v1/report", json!({"version":1,"server":"Legion","name":"Blade","at":at+1,
        "level":114,"profile":"Camp","bot_controls":true})).await.status(), 204);
    assert!(get().await["values"].is_null());
    assert_eq!(queue(changes).await, 409);
    let claimed = send("/v1/commands/next", target).await;
    let claim: Value = serde_json::from_slice(&to_bytes(claimed.into_body(), 4096).await.unwrap()).unwrap();
    assert!(claim["command"].is_null());
}

#[tokio::test]
async fn quest_options_bind_to_the_saved_profile_and_gameplay_grant() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 2;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, body: Value| {
        api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap()
    };
    let get = async || api.clone().oneshot(Request::get("/api/characters/1/quest_options")
        .header("cookie", format!("sroster_session={friend}"))
        .body(Body::empty()).unwrap()).await.unwrap();
    let revision = "a".repeat(64);
    let saved = json!({"loop.Higher Quests":true,"loop.Higher Quests Level":5,"loop.QuestChangeTraining":false});
    let keys: Vec<_> = saved.as_object().unwrap().keys().collect();
    assert_eq!(send("/v1/report", json!({"version":1,"server":"Legion","name":"Blade","at":at,
        "level":114,"profile":"Hunt","bot_controls":true,"quest_options_edit_revision":revision,"quest_options_edit_keys":keys})).await.status(), 204);
    let frame = |values| json!({"server":"Legion","name":"Blade","at":at,"profile":"Hunt",
        "revision":revision,"values":values});
    assert_eq!(send("/v1/quest_options", frame(json!({"loop.Higher Quests Level":256}))).await.status(), 400);
    assert_eq!(send("/v1/quest_options", frame(json!({"loop.Quest Training Area":{}}))).await.status(), 400);
    assert_eq!(send("/v1/quest_options", frame(saved.clone())).await.status(), 204);
    let response = get().await;
    assert_eq!(response.status(), 200);
    let read: Value = serde_json::from_slice(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap();
    assert_eq!(read["values"], saved);
    let queue = async |changes: Value| api.clone().oneshot(Request::post("/api/characters/1/commands")
        .header("cookie", format!("sroster_session={friend}"))
        .header("x-csrf-token", "fixture-csrf")
        .header("content-type", "application/json")
        .body(Body::from(json!({"action":"set_quest_options","request_id":uuid::Uuid::new_v4(),
            "parameters":{"profile":"Hunt","expected_revision":revision,"changes":changes}
        }).to_string())).unwrap()).await.unwrap().status();
    let changes = json!({"loop.Higher Quests":false,"loop.Higher Quests Level":255,"loop.QuestChangeTraining":true});
    assert_eq!(queue(changes.clone()).await, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(queue(json!({"loop.Danger":true})).await, 409);
    assert_eq!(queue(json!({"loop.Higher Quests Level":false})).await, 400);
    assert_eq!(queue(changes.clone()).await, 202);
    let target = json!({"server":"Legion","name":"Blade"});
    let claimed = send("/v1/commands/next", target.clone()).await;
    assert_eq!(claimed.status(), 200);
    let claim: Value = serde_json::from_slice(&to_bytes(claimed.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(claim["command"]["action"], "set_quest_options");
    assert_eq!(claim["command"]["parameters"]["changes"], changes);
    assert_eq!(queue(changes).await, 202);
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(get().await.status(), 404);
    let claimed = send("/v1/commands/next", target).await;
    let claim: Value = serde_json::from_slice(&to_bytes(claimed.into_body(), 4096).await.unwrap()).unwrap();
    assert!(claim["command"].is_null());
}

#[tokio::test]
async fn trade_options_expose_only_reported_fields_and_cancel_after_profile_change() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 2;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, payload: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(payload.to_string())).unwrap()).await.unwrap();
    let values = json!({"trade.Repeat Trade Loop":false,"trade.Repeat Trade Loop Count":0,
        "trade.Attack Radius":25,"trade.transport_mode":"stay_on"});
    let keys: Vec<_> = values.as_object().unwrap().keys().collect();
    let revision = "a".repeat(64);
    assert_eq!(send("/v1/report", json!({"version":1,"server":"Legion","name":"Blade","at":at,"level":114,
        "profile":"Hunt","bot_controls":true,"trade_options_edit_revision":revision,"trade_options_edit_keys":keys})).await.status(), 204);
    let frame = |values| json!({"server":"Legion","name":"Blade","at":at,"profile":"Hunt","revision":revision,"values":values});
    assert_eq!(send("/v1/trade_options", frame(json!({"trade.Loop":[]}))).await.status(), 400);
    assert_eq!(send("/v1/trade_options", frame(values.clone())).await.status(), 204);
    let get = async || api.clone().oneshot(Request::get("/api/characters/1/trade_options")
        .header("cookie", format!("sroster_session={friend}"))
        .body(Body::empty()).unwrap()).await.unwrap();
    let response = get().await;
    assert_eq!(response.status(), 200);
    let read: Value = serde_json::from_slice(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap();
    assert_eq!(read["values"], values);
    assert_eq!(read["fields"].as_array().unwrap().last().unwrap()["choices"].as_array().unwrap().len(), 3);
    let queue = async |changes: Value| api.clone().oneshot(Request::post("/api/characters/1/commands")
        .header("cookie", format!("sroster_session={friend}"))
        .header("x-csrf-token", "fixture-csrf")
        .header("content-type", "application/json")
        .body(Body::from(json!({"action":"set_trade_options","request_id":uuid::Uuid::new_v4(),
            "parameters":{"profile":"Hunt","expected_revision":revision,"changes":changes}}).to_string())).unwrap())
        .await.unwrap().status();
    let changes = json!({"trade.transport_mode":"remount","trade.Repeat Trade Loop Count":10000,"trade.Attack Radius":0});
    assert_eq!(queue(changes.clone()).await, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(queue(json!({"trade.transport_mode":"other"})).await, 400);
    assert_eq!(queue(json!({"trade.Attack Radius":1001})).await, 400);
    assert_eq!(queue(json!({"trade.Attack Thieves":true})).await, 409);
    assert_eq!(queue(json!({"trade.transport_mode":"stay_on"})).await, 409);
    assert_eq!(queue(changes.clone()).await, 202);
    let target = json!({"server":"Legion","name":"Blade"});
    let claimed = send("/v1/commands/next", target.clone()).await;
    let claim: Value = serde_json::from_slice(&to_bytes(claimed.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(claim["command"]["parameters"]["changes"], changes);
    assert_eq!(queue(changes).await, 202);
    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.profile','Another') WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    let claimed = send("/v1/commands/next", target).await;
    let claim: Value = serde_json::from_slice(&to_bytes(claimed.into_body(), 4096).await.unwrap()).unwrap();
    assert!(claim["command"].is_null());
}

#[tokio::test]
async fn stall_options_are_private_and_bind_reviewed_edits_to_observed_fields() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 1;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let publish = async |path: &str, body: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(body.to_string())).unwrap()).await.unwrap();
    let values = json!({"stall.Automatic Stall":false,"stall.Count":0,"stall.Title":"Fixture title",
        "stall.Greeting":"Fixture greeting","stall.ChatMessage":""});
    let keys: Vec<_> = values.as_object().unwrap().keys().collect();
    let revision = "a".repeat(64);
    assert_eq!(publish("/v1/report", json!({"version":1,"server":"Legion","name":"Blade","at":at,
        "level":114,"profile":"Hunt","bot_controls":true,"stall_options_edit_revision":revision,
        "stall_options_edit_keys":keys})).await.status(), 204);
    assert_eq!(publish("/v1/stall_options", json!({"server":"Legion","name":"Blade","at":at,
        "profile":"Hunt","revision":revision,"values":values})).await.status(), 204);
    let read = api.clone().oneshot(Request::get("/api/characters/1/stall_options")
        .header("cookie", format!("sroster_session={friend}"))
        .body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(read.status(), 200);
    let frame: Value = serde_json::from_slice(&to_bytes(read.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(frame["values"], values);
    assert_eq!(frame["fields"].as_array().unwrap().len(), 7);
    let queue = async |changes: Value| api.clone().oneshot(Request::post("/api/characters/1/commands")
        .header("cookie", format!("sroster_session={friend}"))
        .header("x-csrf-token", "fixture-csrf")
        .header("content-type", "application/json")
        .body(Body::from(json!({"action":"set_stall_options","request_id":uuid::Uuid::new_v4(),
            "parameters":{"profile":"Hunt","expected_revision":revision,"changes":changes}}).to_string())).unwrap())
        .await.unwrap().status();
    let changes = json!({"stall.Automatic Stall":true,"stall.Count":1000,"stall.Title":""});
    assert_eq!(queue(changes.clone()).await, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    for invalid in [json!({"stall.Count":1001}),json!({"stall.Items":[]}),
        json!({"stall.Greeting":"🧪".repeat(128)}),json!({"stall.ChatMessage":"line\nbreak"})] {
        assert_eq!(queue(invalid).await, 400);
    }
    assert_eq!(queue(json!({"stall.Stall No Refill":true})).await, 409);
    assert_eq!(queue(changes.clone()).await, 202);
    let target = json!({"server":"Legion","name":"Blade"});
    let claim = publish("/v1/commands/next", target.clone()).await;
    let claim: Value = serde_json::from_slice(&to_bytes(claim.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(claim["command"]["action"], "set_stall_options");
    assert_eq!(claim["command"]["parameters"]["changes"], changes);
    assert_eq!(queue(changes).await, 202);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='read' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    let claim = publish("/v1/commands/next", target).await;
    let claim: Value = serde_json::from_slice(&to_bytes(claim.into_body(), 4096).await.unwrap()).unwrap();
    assert!(claim["command"].is_null());
}

#[tokio::test]
async fn town_commands_bind_to_the_independent_saved_profile_frame() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 1;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let publisher = async |path: &str, body: Value| {
        api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap()
    };
    let edit = async |revision: &str, changes: Value| {
        api.clone().oneshot(Request::post("/api/characters/1/commands")
            .header("cookie", format!("sroster_session={friend}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(json!({"action":"set_town","request_id":uuid::Uuid::new_v4(),"parameters":{
                "profile":"Hunt","expected_revision":revision,"changes":changes,
            }}).to_string())).unwrap()).await.unwrap().status()
    };
    let town = "a".repeat(64);
    let attack = "b".repeat(64);
    let changes = json!({"loop.Only Repair Equipped":false,"gold.GoldKeepAmount":0,
        "gold.TakeGoldStorage":true,"gold.TakeGoldGuildStorage":false,"gold.GoldStorage":1000,
        "gold.StoreGoldGuildStorage":true,"gold.GoldGuildStorage":0,
        "town.Guild Storage Skip Nearby":true,"town.Guild Storage Enter Retry":100,
        "town.Ignore Slots Count":200,"loop.Randomize Walk Amount":0,"loop.Drop Items Town":true});
    let values = json!({"loop.Only Repair Equipped":true,"gold.GoldKeepAmount":500,
        "gold.TakeGoldStorage":false,"gold.TakeGoldGuildStorage":true,"gold.GoldStorage":0,
        "gold.StoreGoldGuildStorage":false,"gold.GoldGuildStorage":9_007_199_254_740_991_u64,
        "town.Guild Storage Skip Nearby":false,"town.Guild Storage Enter Retry":0,
        "town.Ignore Slots Count":0,"loop.Randomize Walk Amount":100,"loop.Drop Items Town":false});
    let keys: Vec<_> = values.as_object().unwrap().keys().collect();
    assert_eq!(publisher("/v1/report", json!({"version":1,"server":"Legion","name":"Blade",
        "at":at,"level":114,"profile":"Hunt","bot_controls":true,
        "town_edit_revision":town,"town_edit_keys":keys,
        "attack_edit_revision":attack,"attack_edit_keys":["skills.sNormal"],
    })).await.status(), 204);
    assert_eq!(publisher("/v1/town", json!({"server":"Legion","name":"Blade","at":at,
        "profile":"Hunt","revision":town,"values":values})).await.status(), 204);
    let reply = api.clone().oneshot(Request::get("/api/characters/1/town")
        .header("cookie", format!("sroster_session={friend}"))
        .body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(reply.status(), 200);
    let frame: Value = serde_json::from_slice(&to_bytes(reply.into_body(), 8192).await.unwrap()).unwrap();
    assert_eq!(frame["values"], values);
    assert_eq!(frame["fields"].as_array().unwrap().len(), 23);
    assert_eq!(edit(&town, changes.clone()).await, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(edit(&attack, changes.clone()).await, 409);
    assert_eq!(edit(&town, json!({"gold.GoldKeepAmount":9_007_199_254_740_992_u64})).await, 400);
    assert_eq!(edit(&town, json!({"gold.GoldStorage":-1})).await, 400);
    assert_eq!(edit(&town, json!({"gold.TakeGoldGuildStorage":1})).await, 400);
    assert_eq!(edit(&town, json!({"town.Ignore Slots Count":201})).await, 400);
    assert_eq!(edit(&town, json!({"town.Guild Storage Enter Retry":101})).await, 400);
    assert_eq!(edit(&town, json!({"loop.Randomize Walk Amount":0.5})).await, 400);
    assert_eq!(edit(&town, json!({"town.Guild Storage Skip Nearby":1})).await, 400);
    assert_eq!(edit(&town, json!({"town.Smart Town Loop":true})).await, 409);
    assert_eq!(edit(&town, json!({"loop.Skip Town Script":true})).await, 409);
    assert_eq!(edit(&town, changes.clone()).await, 202);
    let claim = publisher("/v1/commands/next", json!({"server":"Legion","name":"Blade"})).await;
    assert_eq!(claim.status(), 200);
    let claim: Value = serde_json::from_slice(&to_bytes(claim.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(claim["command"]["action"], "set_town");
    assert_eq!(claim["command"]["parameters"]["changes"], changes);
}

#[tokio::test]
async fn pick_filter_advertises_the_whole_catalog_and_edits_independent_rules() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 2;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, body: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(body.to_string())).unwrap()).await.unwrap();
    let fields = Panel::PickFilter.fields();
    assert!(fields.len() > 128);
    let values = Value::Object(fields.iter().map(|field| {
        let value = if field.unit == "count" { json!(0) } else { json!(field.key == "store_blue.Int") };
        (field.key.clone(), value)
    }).collect());
    let keys: Vec<_> = fields.iter().map(|field| field.key.as_str()).collect();
    let revision = "c".repeat(64);
    let report = |at, profile: &str| json!({"version":1,"server":"Legion","name":"Blade","at":at,"level":114,
        "profile":profile,"bot_controls":true,"pick_filter_edit_revision":revision,"pick_filter_edit_keys":keys});
    let frame = |values| json!({"server":"Legion","name":"Blade","at":at,"profile":"Hunt",
        "revision":revision,"values":values});
    assert_eq!(send("/v1/report", report(at, "Hunt")).await.status(), 204);
    assert_eq!(send("/v1/pick_filter", frame(json!({"degree.1":false}))).await.status(), 409);
    assert_eq!(send("/v1/pick_filter", frame(json!({"degree.21":false}))).await.status(), 400);
    assert_eq!(send("/v1/pick_filter", frame(values.clone())).await.status(), 204);
    let get = async || api.clone().oneshot(Request::get("/api/characters/1/pick_filter")
        .header("cookie", format!("sroster_session={friend}"))
        .body(Body::empty()).unwrap()).await.unwrap();
    let reply = get().await;
    assert_eq!(reply.status(), 200);
    let saved: Value = serde_json::from_slice(&to_bytes(reply.into_body(), 64_000).await.unwrap()).unwrap();
    assert_eq!(saved["values"], values);
    assert_eq!(saved["revision"], revision.as_str());

    let queue = async |changes: Value| api.clone().oneshot(Request::post("/api/characters/1/commands")
        .header("cookie", format!("sroster_session={friend}"))
        .header("x-csrf-token", "fixture-csrf")
        .header("content-type", "application/json")
        .body(Body::from(json!({"action":"set_pick_filter","request_id":uuid::Uuid::new_v4(),
            "parameters":{"profile":"Hunt","expected_revision":revision,"changes":changes}
        }).to_string())).unwrap()).await.unwrap().status();
    let changes = json!({"options.PickPet":true,"store_blue.Int":false,"sell_blue.Int":true,
        "dismantle.Plussed Value":5,"degree.20":true});
    assert_eq!(queue(changes.clone()).await, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(queue(json!({"options.StorePlusAbove":-1})).await, 400);
    assert_eq!(queue(json!({"dismantle.Plussed Value":2_147_483_648_u64})).await, 400);
    assert_eq!(queue(json!({"sell_blue.Int":1})).await, 400);
    assert_eq!(queue(changes.clone()).await, 202);
    let target = json!({"server":"Legion","name":"Blade"});
    let claim = send("/v1/commands/next", target.clone()).await;
    let claim: Value = serde_json::from_slice(&to_bytes(claim.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(claim["command"]["action"], "set_pick_filter");
    assert_eq!(claim["command"]["parameters"]["changes"], changes);

    assert_eq!(queue(changes.clone()).await, 202);
    assert_eq!(send("/v1/report", report(at + 1, "Camp")).await.status(), 204);
    let claim = send("/v1/commands/next", target).await;
    let claim: Value = serde_json::from_slice(&to_bytes(claim.into_body(), 4096).await.unwrap()).unwrap();
    assert!(claim["command"].is_null());
}

#[tokio::test]
async fn attack_uses_its_own_saved_frame_and_preserves_exact_list_entries() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 2;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let publisher = async |path: &str, body: Value| {
        api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap()
    };
    let rev = "c".repeat(64);
    let report = |when, revision: &str, member_lists| json!({"version":1,"server":"Legion","name":"Blade",
        "at":when,"level":114,"profile":"Hunt","bot_controls":true,
        "attack_edit_revision":revision,
        "attack_edit_keys":["skills.sNormal","skills.HealPartyHP","UseHP","skills.ProtectPartyMembersList","revive.ResurrectList"],
        "attack_player_list_edit":member_lists,
    });
    let values = json!({"skills.sNormal":["Slice ","Slash","Slice "],"skills.HealPartyHP":80,
        "skills.ProtectPartyMembersList":["Cleric"],"revive.ResurrectList":["Bard"]});
    let frame = |when, revision: &str, values: Value| json!({"server":"Legion","name":"Blade",
        "at":when,"profile":"Hunt","revision":revision,"values":values,
    });
    let read = async || {
        let reply = api.clone().oneshot(Request::get("/api/characters/1/attack")
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(reply.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(reply.into_body(), 65536).await.unwrap()).unwrap()
    };
    let edit = async |revision: &str, changes: Value| {
        let payload = json!({"action":"set_attack","request_id":uuid::Uuid::new_v4(),"parameters":{
            "profile":"Hunt","expected_revision":revision,"changes":changes,
        }});
        api.clone().oneshot(Request::post("/api/characters/1/commands")
            .header("cookie", format!("sroster_session={friend}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(payload.to_string())).unwrap()).await.unwrap().status()
    };

    assert_eq!(publisher("/v1/report", report(at, &rev, false)).await.status(), 204);
    assert_eq!(publisher("/v1/attack", frame(at, &rev, json!({"UseHP":true}))).await.status(), 400);
    assert_eq!(publisher("/v1/attack", frame(at, &"d".repeat(64), values.clone())).await.status(), 409);
    let reorder = json!({"skills.sNormal":["Slash","Slice ","Slice "],"skills.HealPartyHP":73});
    assert_eq!(edit(&rev, reorder.clone()).await, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(edit(&rev, reorder.clone()).await, 409);
    assert_eq!(publisher("/v1/attack", frame(at, &rev, values.clone())).await.status(), 204);
    let saved = read().await;
    assert_eq!(saved["values"], values);
    assert_eq!(saved["revision"].as_str(), Some(rev.as_str()));
    let changes = json!({"skills.ProtectPartyMembersList":[],"revive.ResurrectList":["Bard","Cleric"]});
    let list_unit = |frame: &Value| frame["fields"].as_array().unwrap().iter().find(|field|
        field["key"] == "skills.ProtectPartyMembersList").unwrap()["unit"].clone();
    assert_eq!(list_unit(&saved), "ordered_names");
    assert_eq!(edit(&rev, changes.clone()).await, 409);
    assert_eq!(edit(&rev, json!({"skills.HealPartyHP":101})).await, 400);
    assert_eq!(edit(&rev, json!({"skills.sNormal":["Slash","Slice","Slice "]})).await, 409);
    assert_eq!(edit(&rev, json!({"skills.sNormal":["Slash","Slice "]})).await, 409);
    assert_eq!(edit(&rev, reorder).await, 202);
    let current = "d".repeat(64);
    assert_eq!(publisher("/v1/report", report(at + 1, &current, true)).await.status(), 204);
    assert!(read().await["revision"].is_null());
    let claim = publisher("/v1/commands/next", json!({"server":"Legion","name":"Blade"})).await;
    let claim: Value = serde_json::from_slice(&to_bytes(claim.into_body(), 4096).await.unwrap()).unwrap();
    assert!(claim["command"].is_null());
    assert_eq!(publisher("/v1/attack", frame(at + 1, &current, values)).await.status(), 204);
    assert_eq!(list_unit(&read().await), "player_names");
    assert_eq!(edit(&current, json!({"revive.ResurrectList":["Bard","^Cleric$"]})).await, 409);
    app.db(|db| {
        db.execute(r#"UPDATE sroster_friendgrant SET access='read',permissions='["social"]' WHERE character_id=1"#, [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(edit(&current, changes.clone()).await, 404);
    app.db(|db| {
        db.execute(r#"UPDATE sroster_friendgrant SET permissions='["attack"]' WHERE character_id=1"#, [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(edit(&current, changes.clone()).await, 202);
    let claim = publisher("/v1/commands/next", json!({"server":"Legion","name":"Blade"})).await;
    let claim: Value = serde_json::from_slice(&to_bytes(claim.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(claim["command"]["parameters"]["changes"], changes);
}

#[tokio::test]
async fn protection_fields_follow_the_active_profile_and_current_grants() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let now = chrono::Utc::now().timestamp();
    app.db(move|db|{
        db.execute("UPDATE sroster_installation SET credential_digest=?1",[hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1,latest=json_set(latest,'$.profile','Hunt')",[now])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let submit = |name: &str, profile: &str, values: Value| {
        Request::post("/v1/protection")
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(Body::from(
                json!({"name":name,"server":"Legion","at":now,"profile":profile,"values":values})
                    .to_string(),
            ))
            .unwrap()
    };
    let path = "/api/characters/1/protection";
    let read = || {
        Request::get(path)
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty())
            .unwrap()
    };
    let sample = json!({
        "UseHP":true,"HPUsePercent":80.5,"HPUseDelay":1000,"stat.Add":true,"stat.Str":2,
        "return.Inventory":false,"return.ReturnPartyLessThanAmount":8,
        "return.ReturnAtTime":"00:00","return.ReturnStyriaTimeUTC":"23:59",
        "revive.ReturnIfNotResd":true,"revive.ReturnIfNotResdMinutes":100000,
        "revive.UseResurrectionScroll":false,"revive.UseResurrectionScrollDelay":86400,"town.Switch Primary Weapon":true,
        "berserk.Attacking":true,"berserk.Attacking Amount":0,"berserk.Script":false,
        "spirit.Attacking":false,"spirit.Attacking Amount":2_147_483_647,"spirit.Ready Not Attacking":true,
        "scroll.Accuracy":false,"scroll.EXPTickets":true,"scroll.ScrollsBottingOnly":true,"scroll.Premium":false,
        "town.StopDeath":true,"town.StopDieAmount":1000,"skills.StopBotGreyBar50":false,
        "loop.Only Repair Equipped":true,"monster.Priority":true,"target.Attack Quest Monster":false,
    });
    assert_eq!(
        api.clone()
            .oneshot(submit("Blade", "Other", sample.clone()))
            .await
            .unwrap()
            .status(),
        409
    );
    assert_eq!(
        api.clone()
            .oneshot(submit("Bard", "Hunt", sample.clone()))
            .await
            .unwrap()
            .status(),
        409
    );
    for bad in [
        json!({"password":"sensitive"}),
        json!({"UseHP":1}),
        json!({"HPUsePercent":101}),
        json!({"HPUseDelay":0.5}),
        json!({"return.ReturnPartyLessThanAmount":9}),
        json!({"return.Reset Play Time Ratio":50.5}),
        json!({"return.ReturnAtTime":"9:01"}),
        json!({"return.ReturnAtTime":"24:00"}),
        json!({"return.ReturnStyriaTimeUTC":"23:60"}),
        json!({"return.ReturnStyriaTimeUTC":"12:30Z"}),
        json!({"return.ReturnStyriaDaysUTC":0}),
        json!({"revive.ReturnIfNotResdMinutes":100001}),
        json!({"revive.UseResurrectionScrollDelay":86401}),
        json!({"town.Switch Primary Weapon":1}),
        json!({"stat.Int":-1}),
        json!({"stat.Str":true}),
        json!({"berserk.Attacking Amount":true}),
        json!({"berserk.Attacking Amount":2_147_483_648_u64}),
        json!({"spirit.Attacking Amount":-1}),
        json!({"spirit.Attacking Amount":0.5}),
        json!({"spirit.Ready":1}),
        json!({"spirit.Script":true}),
        json!({"scroll.EXPTickets":1}),
        json!({"scroll.ScrollsTracingOnly":"false"}),
        json!({"town.StopDieAmount":1001}),
        json!({"town.StopDieAmount":-1}),
        json!({"monster.Priority":1}),
    ] {
        assert_eq!(
            api.clone()
                .oneshot(submit("Blade", "Hunt", bad))
                .await
                .unwrap()
                .status(),
            400
        );
    }
    assert_eq!(
        api.clone()
            .oneshot(submit("Blade", "Hunt", sample.clone()))
            .await
            .unwrap()
            .status(),
        204
    );
    let get = async || {
        let response = api.clone().oneshot(read()).await.unwrap();
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 32_000).await.unwrap())
            .unwrap()
    };
    let settings = get().await;
    assert_eq!(settings["values"], sample);
    let fields = settings["fields"].as_array().unwrap();
    for (key, section) in [
        ("berserk.Attacking Amount", "Berserk"),
        ("spirit.Attacking Amount", "Devil's Spirit"),
    ] {
        let count = fields.iter().find(|field| field["key"] == key).unwrap();
        assert_eq!(count["section"], section);
        assert_eq!(count["unit"], "count");
        assert_eq!(count["max"], 2_147_483_647);
    }
    let bulk: Vec<_> = fields.iter().filter(|field| field["bulk_toggle"] == true).collect();
    assert_eq!(bulk.len(), 16);
    assert!(bulk.iter().all(|field| field["section"] == "Scrolls" && field["unit"] == "toggle"));
    for excluded in ["scroll.ScrollsBottingOnly", "scroll.ScrollsTracingOnly", "scroll.Premium"] {
        let field = fields.iter().find(|field| field["key"] == excluded).unwrap();
        assert!(field.get("bulk_toggle").is_none());
    }
    let count = fields.iter().find(|field| field["key"] == "town.StopDieAmount").unwrap();
    assert_eq!(count["max"], 1000);
    let clock = fields.iter().find(|field| field["key"] == "return.ReturnStyriaTimeUTC").unwrap();
    assert_eq!(clock["unit"], "clock");
    assert!(clock.get("max").is_none());
    let delay = fields.iter().find(|field| field["key"] == "revive.UseResurrectionScrollDelay").unwrap();
    assert_eq!(delay["unit"], "seconds");
    assert_eq!(delay["max"], 86400);
    app.db(|db| {
        db.execute(
            "UPDATE sroster_character SET latest=json_set(latest,'$.profile','Other')",
            [],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    assert!(get().await["values"].is_null());
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(api.clone().oneshot(read()).await.unwrap().status(), 404);
    assert_eq!(
        api.oneshot(Request::get(path).body(Body::empty()).unwrap())
            .await
            .unwrap()
            .status(),
        401
    );
}

#[tokio::test]
async fn protection_edits_require_current_grants_revision_and_observed_keys() {
    let (_tmp, app, friend) = fixture().await;
    let other_login = auth::random();
    let other_digest = auth::digest(&other_login);
    let token = format!("sroster_{}", auth::random());
    let hash = auth::digest(&token);
    let first = chrono::Utc::now().timestamp() - 2;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1", [first - 1])?;
        db.execute("INSERT INTO web_sessions VALUES(?1,2,'fixture-csrf',unixepoch()+600)", [other_digest])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let session = api.clone().oneshot(Request::get("/api/session")
        .header("cookie", format!("sroster_session={friend}"))
        .body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(session.status(), 200);
    let session: Value = serde_json::from_slice(&to_bytes(session.into_body(), 4096).await.unwrap()).unwrap();
    let cache_scope = session["cache_scope"].as_str().unwrap();
    let publisher = |path: &str, body: Value| {
        Request::post(path)
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()
    };
    let revision = "a".repeat(64);
    let second_revision = "b".repeat(64);
    let report = |at, revision: &str| publisher("/v1/report", json!({
        "version":1,"server":"Legion","name":"Blade","at":at,"level":114,"profile":"Hunt",
        "bot_controls":true,"protection_edit_revision":revision,
        "protection_edit_keys":["stat.Str","HPUsePercent","UseHP","UseHP","unmapped",
            "berserk.Attacking Amount","berserk.Full","spirit.Attacking Amount","spirit.Ready",
            "scroll.Accuracy","scroll.EXPTickets","scroll.ScrollsBottingOnly","town.StopDieAmount",
            "return.ReturnAtTime","return.ReturnStyriaTimeUTC","revive.UseResurrectionScrollDelay","town.Switch Primary Weapon",
            "loop.Only Repair Equipped","monster.Priority","target.Attack Quest Monster"],
    }));
    let frame = |revision: &str, values| publisher("/v1/protection", json!({
        "server":"Legion","name":"Blade","at":first,"profile":"Hunt","revision":revision,"values":values,
    }));
    let path = "/api/characters/1/protection";
    let get = async |path: &str, cookie: &str| {
        api.clone().oneshot(Request::get(path)
            .header("cookie", format!("sroster_session={cookie}"))
            .header("x-sroster-cache-scope", cache_scope)
            .body(Body::empty()).unwrap()).await.unwrap()
    };
    let read = async || {
        let response = get(path, &friend).await;
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 32_000).await.unwrap()).unwrap()
    };
    assert_eq!(api.clone().oneshot(report(first, &revision)).await.unwrap().status(), 204);
    let values = json!({"UseHP":true,"HPUsePercent":80.5,"stat.Str":2,
        "berserk.Attacking Amount":4,"berserk.Full":false,"spirit.Attacking Amount":2,"spirit.Ready":true,
        "scroll.Accuracy":false,"scroll.EXPTickets":false,"scroll.ScrollsBottingOnly":true,"town.StopDieAmount":10,
        "return.ReturnAtTime":"01:23","return.ReturnStyriaTimeUTC":"12:34",
        "revive.UseResurrectionScrollDelay":120,"town.Switch Primary Weapon":false,
        "loop.Only Repair Equipped":false,"monster.Priority":false,"target.Attack Quest Monster":true});
    assert_eq!(api.clone().oneshot(frame(&second_revision, values.clone())).await.unwrap().status(), 409);
    assert_eq!(api.clone().oneshot(frame(&revision, json!({"UseHP":true}))).await.unwrap().status(), 409);
    assert_eq!(api.clone().oneshot(frame(&revision, values.clone())).await.unwrap().status(), 204);
    assert_eq!(read().await["revision"].as_str(), Some(revision.as_str()));
    assert_eq!(get(path, &other_login).await.status(), 409);
    let queue_with = async |cookie: &str, key: uuid::Uuid, changes: Value| {
        api.clone().oneshot(Request::post("/api/characters/1/commands")
            .header("cookie", format!("sroster_session={cookie}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("x-sroster-cache-scope", cache_scope)
            .header("content-type", "application/json")
            .body(Body::from(json!({"action":"set_protection","request_id":key,"parameters":{
                "profile":"Hunt","expected_revision":revision,"changes":changes,
            }}).to_string())).unwrap()).await.unwrap()
    };
    let queue = async |key: uuid::Uuid, changes: Value| queue_with(&friend, key, changes).await;
    let key = uuid::Uuid::new_v4();
    let changes = json!({"UseHP":false,"HPUsePercent":55.25,"stat.Str":3,
        "berserk.Attacking Amount":0,"berserk.Full":true,"spirit.Attacking Amount":3,"spirit.Ready":false,
        "scroll.Accuracy":true,"scroll.EXPTickets":true,"town.StopDieAmount":0,
        "return.ReturnAtTime":"00:00","return.ReturnStyriaTimeUTC":"23:59",
        "revive.UseResurrectionScrollDelay":0,"town.Switch Primary Weapon":true,
        "loop.Only Repair Equipped":true,"monster.Priority":true,"target.Attack Quest Monster":false});
    assert_eq!(queue(key, changes.clone()).await.status(), 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    for invalid in [
        json!({}), json!({"UseHP":1}), json!({"stat.Str":3.5}), json!({"stat.Str":1001}),
        json!({"berserk.Attacking Amount":2_147_483_648_u64}), json!({"spirit.Attacking Amount":true}),
        json!({"berserk.Full":1}), json!({"town.StopDieAmount":true}), json!({"town.StopDieAmount":1001}),
        json!({"return.ReturnAtTime":"24:00"}), json!({"return.ReturnStyriaTimeUTC":"12:34:00"}),
        json!({"revive.UseResurrectionScrollDelay":0.5}), json!({"revive.UseResurrectionScrollDelay":86401}),
    ] {
        assert_eq!(queue(uuid::Uuid::new_v4(), invalid).await.status(), 400);
    }
    assert_eq!(queue(uuid::Uuid::new_v4(), json!({"MPUseDelay":100})).await.status(), 409);
    assert_eq!(queue(uuid::Uuid::new_v4(), json!({"spirit.Pillars":true})).await.status(), 409);
    assert_eq!(queue(uuid::Uuid::new_v4(), json!({"scroll.Premium":true})).await.status(), 409);
    assert_eq!(queue(uuid::Uuid::new_v4(), json!({"revive.UseResurrectionScroll":true})).await.status(), 409);
    assert_eq!(queue_with(&other_login, key, changes.clone()).await.status(), 409);
    let accepted = queue(key, changes.clone()).await;
    assert_eq!(accepted.status(), 202);
    let receipt = to_bytes(accepted.into_body(), 4096).await.unwrap();
    let parsed: Value = serde_json::from_slice(&receipt).unwrap();
    let command = parsed["id"].as_str().unwrap();
    let receipt_path = format!("/api/characters/1/commands?id={command}");
    assert_eq!(get(&receipt_path, &other_login).await.status(), 409);
    let current = get(&receipt_path, &friend).await;
    assert_eq!(current.status(), 200);
    let current: Value = serde_json::from_slice(&to_bytes(current.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(current["commands"][0]["id"].as_str(), Some(command));
    assert_eq!(api.clone().oneshot(report(first + 1, &second_revision)).await.unwrap().status(), 204);
    let snapshot = read().await;
    assert_eq!(snapshot["values"], values);
    assert!(snapshot["revision"].is_null());
    assert_eq!(queue(uuid::Uuid::new_v4(), changes.clone()).await.status(), 409);
    let retry = queue(key, changes).await;
    assert_eq!(retry.status(), 202);
    assert_eq!(to_bytes(retry.into_body(), 4096).await.unwrap(), receipt);
    let claim = api.oneshot(publisher("/v1/commands/next", json!({"server":"Legion","name":"Blade"})))
        .await.unwrap();
    assert_eq!(claim.status(), 200);
    let claim: Value = serde_json::from_slice(&to_bytes(claim.into_body(), 4096).await.unwrap()).unwrap();
    assert!(claim["command"].is_null());
    app.db(|db| {
        let status: String = db.query_row("SELECT status FROM gameplay_commands WHERE action='set_protection'", [], |r| r.get(0))?;
        assert_eq!(status, "cancelled");
        Ok(())
    }).await.unwrap();
}
