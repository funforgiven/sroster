use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::{auth, router, tests::fixture};

async fn request(
    api: &Router,
    method: &str,
    path: &str,
    token: &str,
    csrf: &str,
    value: Value,
) -> (StatusCode, Value) {
    let reply = api.clone().oneshot(Request::builder()
        .method(method).uri(path)
        .header(header::COOKIE, format!("sroster_session={token}"))
        .header(header::ORIGIN, "http://localhost:8000")
        .header(header::CONTENT_TYPE, "application/json")
        .header("x-csrf-token", csrf)
        .body(Body::from(value.to_string())).unwrap()).await.unwrap();
    let status = reply.status();
    let bytes = to_bytes(reply.into_body(), 65_536).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

async fn publish(api: &Router, credential: &str, path: &str, body: Value) -> StatusCode {
    api.clone().oneshot(Request::post(path)
        .header(header::AUTHORIZATION, format!("Bearer {credential}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string())).unwrap())
        .await.unwrap().status()
}

#[tokio::test]
async fn removes_only_selected_owned_characters_and_requires_a_fresh_readmission() {
    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let link = auth::random();
    let credential = format!("sroster_{}", auth::random());
    let owner_hash = auth::digest(&owner);
    let link_hash = auth::digest(&link);
    let installation_hash = auth::digest(&credential);
    let old_report = chrono::Utc::now().timestamp() - 20;
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [owner_hash])?;
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [installation_hash])?;
        db.execute("INSERT INTO sroster_publiclink VALUES(1,?1,'Shared','[]',CURRENT_TIMESTAMP,NULL,1)", [link_hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [old_report])?;
        db.execute_batch("
            INSERT INTO sroster_gameaccount VALUES(1,'Legion',42,1);
            UPDATE sroster_character SET account_id=1 WHERE id=1;
            INSERT INTO sroster_installation VALUES(2,'Friend PC','friend-install',CURRENT_TIMESTAMP,NULL,2);
            INSERT INTO sroster_character(id,server,name,owner_id,installation_id,account_id,received_at,reported_at,latest,xp_samples)
                VALUES(2,'Legion','Friend',2,2,NULL,CURRENT_TIMESTAMP,unixepoch(),'{\"level\":40}','[]'),
                    (3,'Legion','Stale',1,1,1,datetime('now','-4 days'),unixepoch()-345600,'{\"level\":40}','[]'),
                    (4,'Other server','Blade',1,1,NULL,CURRENT_TIMESTAMP,unixepoch(),'{\"level\":40}','[]');
            UPDATE sroster_friendgrant SET access='play' WHERE character_id=1;
            INSERT INTO sroster_friendgrant(access,account_id,grantee_id) VALUES('read',1,2);
            INSERT INTO notes VALUES('friend-note',2,'Keep','Independent text',0,'[]',1,unixepoch());
            INSERT INTO note_characters VALUES('friend-note',1);
            INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
                VALUES('queued-other','one',1,4,1,'start_bot','queued',unixepoch(),unixepoch()+60),
                    ('queued-deleted','two',2,1,1,'stop_bot','queued',unixepoch(),unixepoch()+60);
            INSERT INTO character_events(character,event_key,kind,at,account)
                VALUES(1,'earlier','death',unixepoch()-15,1),(4,'other','death',unixepoch()-15,NULL);
            INSERT INTO stream_overlays(owner,revision,settings,panel_digest,session_at,session_event)
                VALUES(1,1,'{\"characters\":[1,4],\"corner\":\"top_left\",\"hide_names\":false,\"split\":false,
                       \"panels\":true,\"level_xp\":true,\"hp_mp\":true,\"drops\":true,\"session_totals\":false}',
                       'overlay-fixture',unixepoch(),0);
            CREATE TABLE blocked_reference(character INTEGER REFERENCES sroster_character(id));
            INSERT INTO blocked_reference VALUES(3);
        ")?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let csrf = "fixture-csrf";
    let list = "/api/account/characters";
    let remove = async |token: &str, csrf: &str, ids: Value, word: &str| {
        request(&api, "POST", "/api/account/characters/delete", token, csrf,
            json!({"characters":ids,"confirmation":word})).await.0
    };
    assert_eq!(request(&api, "GET", list, "", "", Value::Null).await.0, StatusCode::UNAUTHORIZED);
    let listed = request(&api, "GET", list, &owner, "", Value::Null).await.1;
    assert_eq!(listed.as_array().unwrap().len(), 3);
    assert!(listed.as_array().unwrap().iter().any(|row| row["id"] == 3));
    let listed = request(&api, "GET", list, &friend, "", Value::Null).await.1;
    assert_eq!(listed.as_array().unwrap().len(), 1);
    assert_eq!(listed[0]["id"], 2);
    assert_eq!(remove(&owner, "", json!([1]), "DELETE").await, StatusCode::FORBIDDEN);
    assert_eq!(remove(&owner, csrf, json!([1]), "Delete").await, StatusCode::BAD_REQUEST);
    assert_eq!(remove(&owner, csrf, json!([1,1]), "DELETE").await, StatusCode::BAD_REQUEST);
    assert_eq!(remove(&owner, csrf, json!([1,2]), "DELETE").await, StatusCode::NOT_FOUND);
    assert_eq!(remove(&friend, csrf, json!([1]), "DELETE").await, StatusCode::NOT_FOUND);
    assert_eq!(remove(&owner, csrf, json!([1,3]), "DELETE").await, StatusCode::INTERNAL_SERVER_ERROR);
    app.db(|db| {
        assert!(db.prepare("SELECT 1 FROM gameplay_commands WHERE id='queued-deleted'")?.exists([])?);
        assert!(!db.prepare("SELECT 1 FROM character_admissions")?.exists([])?);
        db.execute_batch("DROP TABLE blocked_reference;
            INSERT INTO dashboard_pins(player,encoded) VALUES(1,'fixture');")?;
        Ok(())
    }).await.unwrap();
    assert_eq!(remove(&owner, csrf, json!([1,3]), "DELETE").await, StatusCode::LOCKED);
    app.db(|db| { db.execute("DELETE FROM dashboard_pins WHERE player=1", [])?; Ok(()) }).await.unwrap();
    assert_eq!(remove(&owner, csrf, json!([1,3]), "DELETE").await, StatusCode::NO_CONTENT);
    assert_eq!(remove(&owner, csrf, json!([1,3]), "DELETE").await, StatusCode::NOT_FOUND);
    assert_eq!(request(&api, "GET", "/api/characters/1", &friend, "", Value::Null).await.0, StatusCode::NOT_FOUND);
    let public = api.clone().oneshot(Request::get("/api/public/profile")
        .header(header::AUTHORIZATION, format!("Bearer {link}"))
        .body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(public.status(), StatusCode::NOT_FOUND);
    let (admission, after): (String, i64) = app.db(|db| {
        for table in ["sroster_character", "character_events", "gameplay_commands", "note_characters"] {
            let target = match table {
                "sroster_character" => "id",
                "gameplay_commands" => "target",
                _ => "character",
            };
            assert!(!db.prepare(&format!("SELECT 1 FROM {table} WHERE {target} IN (1,3)"))?.exists([])?);
        }
        assert!(db.prepare("SELECT 1 FROM gameplay_commands WHERE id='queued-other'")?.exists([])?);
        assert!(db.prepare("SELECT 1 FROM notes WHERE id='friend-note' AND body='Independent text'")?.exists([])?);
        assert!(db.prepare("SELECT 1 FROM sroster_friendgrant WHERE account_id=1")?.exists([])?);
        assert!(db.prepare("SELECT 1 FROM stream_overlays WHERE revision=2
            AND panel_digest='overlay-fixture' AND json_extract(settings,'$.characters')='[4]'")?.exists([])?);
        assert!(!db.prepare("PRAGMA foreign_key_check")?.exists([])?);
        Ok(db.query_row("SELECT id,report_after FROM character_admissions WHERE name='Blade' AND state='ignored'",
           [], |row| Ok((row.get(0)?, row.get(1)?)))?)
    }).await.unwrap();
    let report = async |at: i64, level: i64| {
        publish(&api, &credential, "/v1/report", json!({"version":1,"at":at,"server":"Legion",
            "name":"Blade","level":level,"game_account_id":42})).await
    };
    assert_eq!(report(after + 1, 96).await, StatusCode::FORBIDDEN);
    assert_eq!(request(&api, "PUT", &format!("/api/admissions/{admission}"), &owner, csrf,
        json!({"action":"reconsider","expected":"ignored"})).await.0, StatusCode::NO_CONTENT);
    assert_eq!(report(old_report, 42).await, StatusCode::FORBIDDEN);
    assert_eq!(report(after + 1, 96).await, StatusCode::NO_CONTENT);
    let list = request(&api, "GET", list, &owner, "", Value::Null).await.1;
    let rejoined = list.as_array().unwrap().iter().find(|row| row["server"] == "Legion").unwrap();
    let id = rejoined["id"].as_i64().unwrap();
    assert!(id > 4);
    let details = request(&api, "GET", &format!("/api/characters/{id}"), &friend, "", Value::Null).await;
    assert_eq!(details.0, StatusCode::OK);
    assert_eq!(details.1["access"], "read");
}

#[tokio::test]
async fn deletion_without_ignore_waits_for_a_new_session_and_applies_admission_policy() {
    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let credential = format!("sroster_{}", auth::random());
    let owner_hash = auth::digest(&owner);
    let installation_hash = auth::digest(&credential);
    let first_report = chrono::Utc::now().timestamp() - 20;
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [owner_hash])?;
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [installation_hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [first_report - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let old_session = "00112233445566778899aabbccddeeff";
    let new_session = "ffeeddccbbaa99887766554433221100";
    let report = async |name: &str, at: i64, session: Option<&str>| {
        let mut body = json!({"version":1,"server":"Legion","name":name,"at":at,"level":42});
        if let Some(session) = session { body["game_session"] = json!(session); }
        publish(&api, &credential, "/v1/report", body).await
    };
    assert_eq!(report("Blade", first_report, Some(old_session)).await, StatusCode::NO_CONTENT);
    assert_eq!(report("Legacy", first_report, None).await, StatusCode::NO_CONTENT);

    let list = "/api/account/characters";
    let remove = "/api/account/characters/delete";
    let admissions = "/api/admissions";
    let csrf = "fixture-csrf";
    let (_, characters) = request(&api, "GET", list, &owner, "", Value::Null).await;
    let ids: Vec<_> = characters.as_array().unwrap().iter().map(|row| row["id"].as_i64().unwrap()).collect();
    assert_eq!(ids.len(), 2);
    assert_eq!(request(&api, "POST", remove, &friend, csrf,
        json!({"mode":"delete","characters":ids,"confirmation":"DELETE"})).await.0, StatusCode::NOT_FOUND);
    assert_eq!(request(&api, "POST", remove, &owner, csrf,
        json!({"mode":"delete","characters":ids,"confirmation":"DELETE"})).await.0, StatusCode::NO_CONTENT);
    let cutoff = app.db(|db| Ok(db.query_row(
        "SELECT report_after FROM character_admissions WHERE name='Blade'", [], |row| row.get::<_, i64>(0),
    )?)).await.unwrap();

    assert_eq!(request(&api, "PUT", admissions, &owner, csrf, json!({"ask_first":true})).await.0, StatusCode::NO_CONTENT);
    assert_eq!(report("Blade", cutoff + 1, Some(old_session)).await, StatusCode::FORBIDDEN);
    assert_eq!(report("Blade", cutoff, Some(new_session)).await, StatusCode::FORBIDDEN);
    assert_eq!(request(&api, "GET", admissions, &owner, "", Value::Null).await.1["characters"], json!([]));
    assert_eq!(report("Blade", cutoff + 1, Some(new_session)).await, StatusCode::FORBIDDEN);
    let (_, pending) = request(&api, "GET", admissions, &owner, "", Value::Null).await;
    assert_eq!(pending["characters"][0]["state"], "pending");
    let decision = format!("{admissions}/{}", pending["characters"][0]["id"].as_str().unwrap());
    assert_eq!(request(&api, "PUT", &decision, &owner, csrf,
        json!({"action":"approve","expected":"pending"})).await.0, StatusCode::NO_CONTENT);
    let admitted = cutoff + 2;
    assert_eq!(report("Blade", admitted, Some(old_session)).await, StatusCode::FORBIDDEN);
    assert_eq!(report("Blade", admitted, Some(new_session)).await, StatusCode::NO_CONTENT);
    assert_eq!(request(&api, "GET", "/api/characters/1", &owner, "", Value::Null).await.0, StatusCode::NOT_FOUND);
    let (_, characters) = request(&api, "GET", list, &owner, "", Value::Null).await;
    let blade = characters[0]["id"].as_i64().unwrap();
    assert!(!ids.contains(&blade));
    let buffered = uuid::Uuid::new_v4().to_string();
    let current = uuid::Uuid::new_v4().to_string();
    assert_eq!(publish(&api, &credential, "/v1/events", json!({"server":"Legion","name":"Blade","at":admitted,
        "events":[{"id":buffered,"at":cutoff,"kind":"death"},{"id":current,"at":admitted,"kind":"death"}]})).await,
        StatusCode::NO_CONTENT);
    app.db(move |db| {
        assert!(!db.prepare("SELECT 1 FROM character_events WHERE character=?1 AND event_key=?2")?.exists(rusqlite::params![blade, buffered])?);
        assert!(db.prepare("SELECT 1 FROM character_events WHERE character=?1 AND event_key=?2")?.exists(rusqlite::params![blade, current])?);
        Ok(())
    }).await.unwrap();

    assert_eq!(request(&api, "PUT", admissions, &owner, csrf, json!({"ask_first":false})).await.0, StatusCode::NO_CONTENT);
    assert_eq!(report("Legacy", first_report, None).await, StatusCode::FORBIDDEN);
    assert_eq!(report("Legacy", cutoff + 1, None).await, StatusCode::NO_CONTENT);
    assert_eq!(request(&api, "POST", remove, &owner, csrf,
        json!({"mode":"delete_and_ignore","characters":[blade],"confirmation":"DELETE"})).await.0, StatusCode::NO_CONTENT);
    assert_eq!(report("Blade", cutoff + 15, Some(old_session)).await, StatusCode::FORBIDDEN);
    let (_, decisions) = request(&api, "GET", admissions, &owner, "", Value::Null).await;
    assert_eq!(decisions["characters"][0]["state"], "ignored");
}
