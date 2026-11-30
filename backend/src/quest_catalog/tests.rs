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
    let report = |at, revision: Option<&str>| json!({
        "server":"Legion","name":"Blade","at":at,"version":1,"level":114,"quest_catalog_revision":revision,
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
    assert_eq!(publish("/v1/report", report(now + 1, None)).await, 204);
    assert_eq!(read("").await.1["status"], "unavailable");
    assert_eq!(publish("/v1/quest-catalog", frame(now, &rev, quests)).await, 409);
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read("").await.0, 404);
}
