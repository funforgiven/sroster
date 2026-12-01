use super::ACTION;
use crate::{auth, router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::Request};
use serde_json::{Value, json};
use tower::ServiceExt;

#[tokio::test]
async fn guild_invite_requires_the_current_authority_and_exact_publisher_choice() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let digest = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 20;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let request = async |path: &str, body: Value, installation: bool| {
        let request = Request::post(path).header("content-type", "application/json");
        let request = if installation {
            request.header("authorization", format!("Bearer {token}"))
        } else {
            request.header("cookie", format!("sroster_session={friend}")).header("x-csrf-token", "fixture-csrf")
        };
        let reply = api.clone().oneshot(request.body(Body::from(body.to_string())).unwrap()).await.unwrap();
        let status = reply.status();
        let bytes = to_bytes(reply.into_body(), 25_000).await.unwrap();
        (status, serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null))
    };
    let revision = "a".repeat(64);
    let replaced = "b".repeat(64);
    let report = |delta, account, allowed, revision: &str| json!({
        "version":1,"server":"Legion","name":"Blade","at":at+delta,"game_account_id":account,
        "game_session":"a".repeat(32),"level":114,"bot_controls":true,"dead":false,"guild":"Native Guild",
        "guild_can_invite":allowed,"guild_invite":{"guild":"Native Guild","choices":[
            {"player":"Native Bard","expected_revision":revision}]}
    });
    let command = |guild: &str, player: &str, revision: &str| json!({
        "action":ACTION,"request_id":uuid::Uuid::new_v4(),
        "parameters":{"guild":guild,"player":player,"expected_revision":revision}
    });
    let claim = async || request("/v1/commands/next", json!({"server":"Legion","name":"Blade"}), true).await.1["command"].clone();
    let queue = async |body| request("/api/characters/1/commands", body, false).await;
    assert_eq!(request("/v1/report", report(0, 17, true, &revision), true).await.0, 204);
    assert_eq!(queue(command("Native Guild", "Native Bard", &revision)).await.0, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET permissions='[\"social\"]' WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    for (guild, player, stamp) in [("Other Guild", "Native Bard", &revision),
        ("Native Guild", "native bard", &revision), ("Native Guild", "Native Bard", &replaced)]
    {
        assert_eq!(queue(command(guild, player, stamp)).await.0, 409);
    }
    let mut raw_uid = command("Native Guild", "Native Bard", &revision);
    raw_uid["parameters"]["uid"] = json!(440);
    assert_eq!(queue(raw_uid).await.0, 400);

    let same = command("Native Guild", "Native Bard", &revision);
    let queued = queue(same.clone()).await;
    assert_eq!(queued.0, 202);
    assert_eq!(queue(same).await.1, queued.1);
    assert_eq!(queue(command("Native Guild", "Native Bard", &revision)).await.0, 409);
    let mut despawned = report(1, 17, true, &revision);
    despawned["guild_invite"]["choices"] = json!([]);
    assert_eq!(request("/v1/report", despawned, true).await.0, 204);
    assert!(claim().await.is_null());
    assert_eq!(queue(command("Native Guild", "Native Bard", &revision)).await.0, 409);
    assert_eq!(request("/v1/report", report(2, 17, false, &replaced), true).await.0, 204);
    assert_eq!(queue(command("Native Guild", "Native Bard", &replaced)).await.0, 409);
    assert_eq!(request("/v1/report", report(3, 17, true, &replaced), true).await.0, 204);
    assert_eq!(queue(command("Native Guild", "Native Bard", &replaced)).await.0, 202);
    let dispatched = claim().await;
    assert_eq!(dispatched["parameters"], json!({"guild":"Native Guild","player":"Native Bard","expected_revision":replaced}));
    assert!(claim().await.is_null());
    assert_eq!(request("/v1/report", report(4, 18, true, &replaced), true).await.0, 204);
    let path = format!("/v1/commands/{}/ack", dispatched["id"].as_str().unwrap());
    assert_eq!(request(&path, json!({"server":"Legion","name":"Blade","success":true}), true).await.0, 404);
}

#[test]
fn invitation_frames_preserve_known_empty_and_reject_self_or_ambiguous_names() {
    let revision = "a".repeat(64);
    let empty = json!({"guild":"Native Guild","choices":[]});
    assert_eq!(super::observation(&empty, Some("Native Guild"), "Blade"), Some(empty));
    for players in [vec!["Blade"], vec!["blade"], vec!["Bard", "bard"]] {
        let choices: Vec<_> = players.iter().map(|name| json!({"player":name,"expected_revision":revision})).collect();
        assert!(super::observation(&json!({"guild":"Native Guild","choices":choices}), Some("Native Guild"), "Blade").is_none());
    }
}
