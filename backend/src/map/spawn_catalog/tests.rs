use axum::{body::{Body, to_bytes}, http::Request};
use tower::ServiceExt;

use crate::{router, tests::fixture};

use super::*;

#[tokio::test]
async fn native_spawns_use_exact_server_read_access_and_stable_paging() {
    let (temp, mut app, friend) = fixture().await;
    let root = temp.path().join("spawns");
    std::fs::create_dir(&root).unwrap();
    let rows: Vec<_> = (1..=129).rev().map(|id| json!({
        "id":id,"model":30,"name":"Native wolf","level":31,"region":25000,
        "x":6428.8,"y":1086.,"z":-32.
    })).collect();
    std::fs::write(root.join("legion.json"), json!({"version":1,"server":"Legion","locale":"vSRO","spawns":rows}).to_string()).unwrap();
    std::fs::write(root.join("empty.json"), json!({"version":1,"server":"Empty","locale":"vSRO","spawns":[]}).to_string()).unwrap();
    app.monster_spawns = Some(Arc::new(Catalog::load(&root).unwrap()));
    let api = router(app.clone());
    let read = async |token: &str, query: &str| {
        let response = api.clone().oneshot(Request::get(format!("/api/characters/1/training/monster-areas?level=31{query}"))
            .header("cookie", format!("sroster_session={token}")).body(Body::empty()).unwrap()).await.unwrap();
        let status = response.status();
        let body = serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 32_000).await.unwrap()).unwrap();
        (status, body)
    };
    assert_eq!(read("", "&source=spawns").await.0, 401);
    let legacy = read(&friend, "&model=30").await.1;
    assert_eq!(legacy["source"], "sightings");
    assert_eq!(legacy["status"], "unavailable");
    assert_eq!(legacy["spawn_catalog"], false);
    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.game_locale',22) WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read(&friend, "").await.1["source"], "sightings");
    assert_eq!(read(&friend, "").await.1["spawn_catalog"], true);
    let preferred = read(&friend, "&source=preferred&model=30").await.1;
    assert_eq!(preferred["source"], "spawns");
    assert_eq!(preferred["monsters"], json!([{"model":30,"name":"Native wolf","area_count":129}]));
    assert_eq!(preferred["areas"].as_array().unwrap().len(), 128);
    assert_eq!(preferred["areas"][0], json!({"spawn_id":1,"region":25000,"x":6428.8,"y":1086.,"z":-32.,
        "floor":null,"zone":null,"seen_at":null}));
    assert_eq!(preferred["next_offset"], 128);
    let last = read(&friend, "&source=spawns&model=30&offset=128").await.1;
    assert_eq!(last["areas"][0]["spawn_id"], 129);
    assert_eq!(last["previous_offset"], 0);
    assert!(last["next_offset"].is_null());
    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.game_locale',18) WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read(&friend, "&source=preferred").await.1["source"], "sightings");
    app.db(|db| {
        db.execute("UPDATE sroster_character SET server='Empty',latest=json_set(latest,'$.game_locale',22) WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    let empty = read(&friend, "&source=preferred").await.1;
    assert_eq!(empty["source"], "spawns");
    assert_eq!(empty["status"], "ready");
    assert_eq!(empty["monsters"], json!([]));
    app.db(|db| {
        db.execute("UPDATE sroster_character SET server='legion' WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read(&friend, "&source=preferred").await.1["source"], "sightings");
    assert_eq!(read(&friend, "&source=spawns").await.1["spawn_catalog"], false);
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read(&friend, "&source=spawns").await.0, 404);
}
