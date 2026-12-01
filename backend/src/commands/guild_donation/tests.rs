use super::ACTION;
use crate::{auth, router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::Request};
use serde_json::{Value, json};
use tower::ServiceExt;

#[tokio::test]
async fn guild_donation_rechecks_social_access_and_spends_each_review_at_most_once() {
    let (_tmp, app, friend) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let digest = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 15;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let request = async |path: &str, value: Value, publisher: bool| {
        let mut builder = Request::post(path).header("content-type", "application/json");
        if publisher {
            builder = builder.header("authorization", format!("Bearer {token}"));
        } else {
            builder = builder.header("cookie", format!("sroster_session={friend}"))
                .header("x-csrf-token", "fixture-csrf");
        }
        let reply = api.clone().oneshot(builder.body(Body::from(value.to_string())).unwrap()).await.unwrap();
        let status = reply.status();
        let bytes = to_bytes(reply.into_body(), 15_000).await.unwrap();
        (status, serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null))
    };
    let first = "a".repeat(64);
    let second = "b".repeat(64);
    let third = "c".repeat(64);
    let report = |elapsed, account, guild: &str, rev: &str| json!({
        "version":1,"server":"Legion","name":"Blade","at":at+elapsed,"game_account_id":account,
        "game_session":"a".repeat(32),"level":114,"bot_controls":true,"dead":false,"guild":guild,
        "guild_donation":{"guild":guild,"revision":rev,"available_sp":50}
    });
    let command = |guild: &str, revision: &str, amount| json!({"action":ACTION,"request_id":uuid::Uuid::new_v4(),
        "parameters":{"guild":guild,"expected_revision":revision,"skill_points":amount}});
    let submit = async |value| request("/api/characters/1/commands", value, false).await;
    let claim = async || request("/v1/commands/next", json!({"server":"Legion","name":"Blade"}), true).await.1["command"].clone();
    let ack = async |id: &str| request(&format!("/v1/commands/{id}/ack"),
        json!({"server":"Legion","name":"Blade","success":true}), true).await.0;
    assert_eq!(request("/v1/report", report(0, 17, "Legion Guild", &first), true).await.0, 204);
    assert_eq!(submit(command("Legion Guild", &first, 2)).await.0, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET permissions='[\"social\"]' WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(submit(command("Legion Guild", &first, 2)).await.0, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET permissions='[\"social\",\"use_items\"]' WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    for (value, expected) in [
        (command("Legion Guild", &first, 0), 400),
        (command("Legion Guild", &first, 51), 409),
        (command("Other guild", &first, 2), 409),
        (command("Legion Guild", &second, 2), 409),
    ] {
        assert_eq!(submit(value).await.0, expected);
    }

    let retry = command("Legion Guild", &first, 5);
    let queued = submit(retry.clone()).await;
    assert_eq!(queued.0, 202);
    assert_eq!(submit(retry).await.1, queued.1);
    assert_eq!(submit(command("Legion Guild", &first, 10)).await.0, 409);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET permissions='[\"use_items\"]' WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    assert!(claim().await.is_null());
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET permissions='[\"social\",\"use_items\"]' WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(submit(command("Legion Guild", &first, 5)).await.0, 202);
    let dispatched = claim().await;
    assert_eq!(dispatched["parameters"]["skill_points"], 5);
    assert!(claim().await.is_null());
    let sent_id = dispatched["id"].as_str().unwrap();
    let old_id = sent_id.to_owned();
    app.db(move |db| {
        db.execute("UPDATE gameplay_commands SET expires=unixepoch()-1 WHERE id=?1", [old_id])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(submit(command("Legion Guild", &first, 5)).await.0, 409);
    assert_eq!(ack(sent_id).await, 204);
    assert_eq!(submit(command("Legion Guild", &first, 5)).await.0, 409);
    let receipt = api.clone().oneshot(Request::get(format!("/api/characters/1/commands?id={sent_id}"))
        .header("cookie", format!("sroster_session={friend}")).body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(receipt.status(), 200);
    let receipts: Value = serde_json::from_slice(&to_bytes(receipt.into_body(), 15_000).await.unwrap()).unwrap();
    let receipts = receipts["commands"].as_array().unwrap();
    assert_eq!(receipts.len(), 1);
    assert_eq!(receipts[0]["status"], "done");

    assert_eq!(request("/v1/report", report(1, 17, "Legion Guild", &second), true).await.0, 204);
    assert_eq!(submit(command("Legion Guild", &second, 5)).await.0, 202);
    let second = claim().await;
    assert_eq!(request("/v1/report", report(2, 18, "New Guild", &third), true).await.0, 204);
    assert_eq!(ack(second["id"].as_str().unwrap()).await, 404);
}
