use axum::{body::{Body, to_bytes}, http::Request};
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::{auth, router, tests::fixture};

#[tokio::test]
async fn private_activity_follows_the_accepted_character_report_and_current_grant() {
    let (_tmp, app, viewer) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let owner = auth::random();
    let owner_digest = auth::digest(&owner);
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'owner-csrf',unixepoch()+600)", [owner_digest])?;
        Ok(())
    }).await.unwrap();
    let service = router(app.clone());
    let get = async |path: &str, session: Option<&str>| {
        let mut request = Request::get(path);
        if let Some(token) = session {
            request = request.header("cookie", format!("sroster_session={token}"));
        }
        service.clone().oneshot(request.body(Body::empty()).unwrap()).await.unwrap()
    };
    let publish = async |report: Value| {
        service.clone().oneshot(Request::post("/v1/report")
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(report.to_string())).unwrap()).await.unwrap().status()
    };
    let path = "/api/characters/1/activity";
    let snapshot = async || -> Value {
        let response = get(path, Some(&viewer)).await;
        assert_eq!(response.status(), 200);
        serde_json::from_slice(&to_bytes(response.into_body(), 65536).await.unwrap()).unwrap()
    };
    assert_eq!(get(path, None).await.status(), 401);
    assert!(snapshot().await["observations"].is_null());
    let mut report = json!({"version":1,"at":chrono::Utc::now().timestamp()+1,"level":114,
        "server":"Legion","name":"Blade","game_account_id":17,"activity":{
            "quests":[{"id":1044,"name":"Primer","npcs":[{"model":278,"name":"Manager"}],
                "objectives_completed":true,"completed":false}],
            "pets":[{"kind":"pick","model":7493,"mounted":false}],
            "mastery":{"profile":"Default","disciplines":[{"id":3,"name":"Fire","level":64},{"id":4,"name":"Sword","level":0}],
                "skills":[{"id":99,"name":"Aura ","mastery":3,"level":18,"active":false,"can_cast":true,"book":20}],
                "catalog":[{"id":20,"mastery":3,"series":1,"name":"Aura ","required_level":20},
                    {"id":20,"mastery":4,"series":0,"name":"Second discipline","required_level":12}]},
            "town_shops":{"limited":false,"shops":[{"model":2005,"name":"Herbalist","items":[
                {"page":0,"slot":1,"model":132,"name":"Potion"},
                {"page":1,"slot":1,"model":132,"name":"Potion"}
            ]}]}
        }});
    assert_eq!(publish(report.clone()).await, 204);
    let first = snapshot().await;
    assert_eq!(first["fresh"], true);
    assert_eq!(first["observations"]["quests"][0]["npcs"][0]["name"], "Manager");
    assert_eq!(first["observations"]["pets"][0]["model"], 7493);
    assert_eq!(first["observations"]["mastery"]["catalog"], report["activity"]["mastery"]["catalog"]);
    assert_eq!(first["observations"]["mastery"]["skills"][0]["book"], 20);
    assert_eq!(first["observations"]["town_shops"], report["activity"]["town_shops"]);
    let detail = get("/api/characters/1", Some(&viewer)).await;
    let detail: Value = serde_json::from_slice(&to_bytes(detail.into_body(), 65536).await.unwrap()).unwrap();
    assert!(detail["character"].get("activity").is_none());
    let exported = async |session: &str| -> Value {
        let response = get("/api/account/export", Some(session)).await;
        assert_eq!(response.status(), 200);
        serde_json::from_slice(&to_bytes(response.into_body(), 65536).await.unwrap()).unwrap()
    };
    assert_eq!(exported(&viewer).await["activity"], json!([]));
    assert_eq!(exported(&owner).await["activity"][0]["observations"], first["observations"]);

    let at = report["at"].as_i64().unwrap();
    report["activity"] = json!({"quests":[],"pets":null,"town_shops":{"shops":[],"limited":false}});
    assert_eq!(publish(report.clone()).await, 204);
    assert_eq!(snapshot().await, first);
    report["at"] = json!(at + 1);
    assert_eq!(publish(report.clone()).await, 204);
    assert_eq!(snapshot().await["observations"], report["activity"]);
    app.db(|db| {
        db.execute("UPDATE sroster_character SET received_at=datetime('now','-91 seconds') WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(snapshot().await["fresh"], false);

    report["at"] = json!(at + 2);
    report["activity"]["pets"] = json!([{"kind":"pick","native_instance":17}]);
    assert_eq!(publish(report.clone()).await, 204);
    assert!(snapshot().await["observations"].is_null());
    report["at"] = json!(at + 3);
    report["activity"] = json!({"quests":[],"pets":[],"town_shops":{"limited":false,
        "shops":[{"model":2005,"name":"Herbalist","items":[
            {"page":0,"slot":1,"model":132,"name":"Potion"},
            {"page":0,"slot":1,"model":133,"name":"Potion"}
        ]}]
    }});
    assert_eq!(publish(report.clone()).await, 204);
    assert!(snapshot().await["observations"].is_null());
    report["at"] = json!(at + 4);
    report["game_account_id"] = json!(18);
    report.as_object_mut().unwrap().remove("activity");
    assert_eq!(publish(report).await, 204);
    assert!(snapshot().await["at"].is_null());
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(get(path, Some(&viewer)).await.status(), 404);
}
