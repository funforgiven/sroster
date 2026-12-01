use super::*;
use crate::{publisher_routes, router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::Request};
use tower::ServiceExt;

async fn send(api: &axum::Router, method: &str, path: &str, header: (&str, &str), body: Value) -> (StatusCode, Value) {
    let request = Request::builder().method(method).uri(path).header(header.0, header.1)
        .header("content-type", "application/json").header("x-csrf-token", "fixture-csrf")
        .body(Body::from(body.to_string())).unwrap();
    let response = api.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), 65536).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

#[tokio::test]
async fn scoped_matching_passwords_are_delivered_once_and_never_enter_receipts() {
    let (_tmp, app, viewer) = fixture().await;
    let bearer = format!("sroster_{}", auth::random());
    let digest = auth::digest(&bearer);
    let party = "a".repeat(64);
    let academy = "b".repeat(64);
    let normal = "c".repeat(64);
    let input = json!({"bot_controls":true,"profile":"Hunt","party_edit_revision":normal,"academy_edit_revision":normal,
        "party_password_revision":party,"academy_password_revision":academy,
        "party_edit_keys":["party.password_status","party.Require Password"],
        "academy_edit_keys":["academy.password_status","academy.Matching Require Password"]});
    let latest = crate::telemetry::clean(114, input.as_object().unwrap());
    assert_eq!(latest["party_password_revision"].as_str(), Some(party.as_str()));
    assert_eq!(latest["academy_password_revision"].as_str(), Some(academy.as_str()));
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET latest=?1 WHERE id=1", [json!(latest).to_string()])?;
        db.execute("INSERT INTO party_settings_frames VALUES (1,1,NULL,'Hunt',unixepoch(),?1,?2)",
            params![json!({"party.password_status":"configured","party.Require Password":true}).to_string(),normal])?;
        db.execute("INSERT INTO academy_settings_frames VALUES (1,1,NULL,'Hunt',unixepoch(),?1,?2)",
            params![json!({"academy.password_status":"configured","academy.Matching Require Password":false}).to_string(),normal])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let publish = publisher_routes().with_state(app.clone());
    let cookie = format!("sroster_session={viewer}");
    let auth = format!("Bearer {bearer}");
    let browser = ("cookie", cookie.as_str());
    let plugin = ("authorization", auth.as_str());
    let queue = "/api/characters/1/matching-password";
    let next = "/v1/commands/next";
    let target = json!({"server":"Legion","name":"Blade"});
    let value = "write-only fixture";
    let edit = json!({"request_id":Uuid::new_v4(),"panel":"party","profile":"Hunt",
        "expected_revision":party,"password":value});
    assert_eq!(send(&api, "GET", "/api/characters/1/party", browser, Value::Null).await.1["matching_password_revision"], party);
    assert_eq!(send(&api, "POST", queue, browser, edit.clone()).await.0, StatusCode::NOT_FOUND);
    app.db(|db| { db.execute("UPDATE sroster_friendgrant SET access='play'", [])?; Ok(()) }).await.unwrap();

    for (field, invalid_value, status) in [("expected_revision", json!("f".repeat(64)), StatusCode::CONFLICT),
        ("password", json!(""), StatusCode::CONFLICT), ("password", json!("  "), StatusCode::BAD_REQUEST)] {
        let mut invalid = edit.clone();
        invalid[field] = invalid_value;
        assert_eq!(send(&api, "POST", queue, browser, invalid).await.0, status);
    }
    let (status, accepted) = send(&api, "POST", queue, browser, edit.clone()).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(send(&api, "POST", queue, browser, edit.clone()).await.1, accepted);
    let mut conflicting = edit.clone();
    conflicting["password"] = json!("another fixture");
    assert_eq!(send(&api, "POST", queue, browser, conflicting).await.0, StatusCode::CONFLICT);

    let wrong_target = json!({"server":"Legion","name":"Another"});
    assert_eq!(send(&publish, "POST", next, plugin, wrong_target).await.0, StatusCode::NOT_FOUND);
    let receipt = send(&api, "GET", "/api/characters/1/commands", browser, Value::Null).await.1;
    assert!(!receipt.to_string().contains(value));
    assert!(receipt["commands"][0]["parameters"].get("password_proof").is_none());
    let claimed = send(&publish, "POST", next, plugin, target.clone()).await.1;
    assert_eq!(claimed["command"]["id"], accepted["id"]);
    assert_eq!(claimed["command"]["matching_password"], value);
    assert!(claimed["command"]["parameters"].get("password_proof").is_none());
    assert!(send(&publish, "POST", next, plugin, target.clone()).await.1["command"].is_null());

    let clear = json!({"request_id":Uuid::new_v4(),"panel":"academy","profile":"Hunt",
        "expected_revision":academy,"password":""});
    assert_eq!(send(&api, "POST", queue, browser, clear.clone()).await.0, StatusCode::ACCEPTED);
    let cleared = send(&publish, "POST", next, plugin, target.clone()).await.1;
    assert_eq!(cleared["command"]["action"], "set_academy");
    assert_eq!(cleared["command"]["matching_password"], "");

    let mut pending = edit.clone();
    pending["request_id"] = json!(Uuid::new_v4());
    assert_eq!(send(&api, "POST", queue, browser, pending.clone()).await.0, StatusCode::ACCEPTED);
    app.db(|db| { db.execute("UPDATE sroster_friendgrant SET access='read'", [])?; Ok(()) }).await.unwrap();
    assert!(send(&publish, "POST", next, plugin, target.clone()).await.1["command"].is_null());
    app.db(|db| { db.execute("UPDATE sroster_friendgrant SET access='play'", [])?; Ok(()) }).await.unwrap();
    pending["request_id"] = json!(Uuid::new_v4());
    assert_eq!(send(&api, "POST", queue, browser, pending.clone()).await.0, StatusCode::ACCEPTED);
    app.db(|db| { db.execute("INSERT INTO dashboard_pins(player,encoded) VALUES(2,'fixture')", [])?; Ok(()) }).await.unwrap();
    assert!(send(&publish, "POST", next, plugin, target.clone()).await.1["command"].is_null());
    app.db(|db| { db.execute("DELETE FROM dashboard_pins WHERE player=2", [])?; Ok(()) }).await.unwrap();
    pending["request_id"] = json!(Uuid::new_v4());
    assert_eq!(send(&api, "POST", queue, browser, pending).await.0, StatusCode::ACCEPTED);
    let restarted = App::new(app.path.as_ref().clone(), app.origin.to_string()).await.unwrap();
    assert!(send(&publisher_routes().with_state(restarted), "POST", next, plugin, target).await.1["command"].is_null());
    app.db(|db| {
        assert_eq!(db.query_row("SELECT COUNT(*) FROM gameplay_commands WHERE status='cancelled'", [], |row| row.get::<_,i64>(0))?, 3);
        assert!(!db.prepare("SELECT 1 FROM gameplay_commands WHERE instr(parameters,'write-only fixture')>0")?.exists([])?);
        Ok(())
    }).await.unwrap();
}
