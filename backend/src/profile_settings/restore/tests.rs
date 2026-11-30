use axum::{body::{Body, to_bytes}, http::Request};
use tower::ServiceExt;

use super::*;
use crate::{auth, router, tests::fixture};

#[tokio::test]
async fn profile_restore_uses_only_current_advertised_backups_and_gameplay_access() {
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
    let id = "b".repeat(64);
    let other_id = "c".repeat(64);
    let choice = json!({"id":id,"profile":"Patrol","date":"2026-11-28"});
    let catalog = |choices| json!({"revision":revision,"choices":choices});
    let publisher = |path: &str, data: Value| Request::post(path)
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(data.to_string())).unwrap();
    let report = async |at, enabled, backups: Value| {
        let req = publisher("/v1/report", json!({
            "version":1,"server":"Legion","name":"Blade","at":at,"level":114,"profile":"Hunt",
            "bot_controls":enabled,"profile_backups":backups,
        }));
        assert_eq!(api.clone().oneshot(req).await.unwrap().status(), 204);
    };
    let read = async || {
        let req = Request::get("/api/characters/1")
            .header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap();
        let res = api.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(res.into_body(), 24_000).await.unwrap())
            .unwrap()["character"]["profile_backups"].clone()
    };
    let queue = async |parameters| {
        let req = Request::post("/api/characters/1/commands")
            .header("cookie", format!("sroster_session={friend}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(json!({"action":ACTION,"request_id":uuid::Uuid::new_v4(),"parameters":parameters}).to_string()))
            .unwrap();
        api.clone().oneshot(req).await.unwrap().status()
    };
    let claim = async || {
        let req = publisher("/v1/commands/next", json!({"server":"Legion","name":"Blade"}));
        let res = api.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(res.into_body(), 16_000).await.unwrap())
            .unwrap()["command"].clone()
    };

    let valid = catalog(json!([choice]));
    let params = json!({"profile":"Hunt","expected_revision":revision,"backup_id":id});
    let malformed = [
        catalog(json!([{"id":id,"profile":"..\\Patrol","date":"2026-11-28"}])),
        catalog(json!([{"id":id,"profile":"","date":"2026-02-30"}])),
        catalog(json!([{"id":id,"profile":"","date":"2026-01-01","path":"secret"}])),
        catalog(json!([choice,choice])),
    ];
    for bad in &malformed {
        assert!(project(bad).is_none());
    }
    report(at, false, valid.clone()).await;
    assert!(read().await.is_null());
    report(at + 1, true, valid.clone()).await;
    assert_eq!(read().await, valid);
    assert_eq!(queue(params.clone()).await, 404);
    app.db(|db| {
        db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(queue(json!({"profile":"Hunt","expected_revision":revision,"backup_id":"../native.json"})).await, 400);
    assert_eq!(queue(json!({"profile":"Hunt","expected_revision":revision,"backup_id":other_id})).await, 409);
    assert_eq!(queue(json!({"profile":"Patrol","expected_revision":revision,"backup_id":id})).await, 409);
    assert_eq!(queue(params.clone()).await, 202);

    let removed = catalog(json!([]));
    report(at + 2, true, removed.clone()).await;
    assert_eq!(read().await, removed);
    assert!(claim().await.is_null());
    report(at + 3, true, valid).await;
    assert_eq!(queue(params.clone()).await, 202);
    let command = claim().await;
    assert_eq!(command["action"], ACTION);
    assert_eq!(command["parameters"], params);
}
