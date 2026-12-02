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
    std::fs::write(temp.path().join("manifest.json"), json!({"version":1,"tiles":[
        {"server":"Legion","id":"native_field","region":null,"bounds":{"left":6336,"bottom":960,"right":6528,"top":1152}}
    ]}).to_string()).unwrap();
    app.terrain = Some(Arc::new(Terrain::load(temp.path()).unwrap()));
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
    let terrain_path = "/api/characters/1/training/monster-areas/terrain";
    let terrain = async |model, location| {
        api.clone().oneshot(Request::get(format!(
            "{terrain_path}?source=spawns&level=31&model={model}&location={location}&left=6336&bottom=960&right=6528&top=1152"))
            .header("cookie", format!("sroster_session={friend}")).body(Body::empty()).unwrap()).await.unwrap()
    };
    let preview = terrain(30, 129).await;
    assert_eq!(preview.status(), 200);
    let preview: Value = serde_json::from_slice(&to_bytes(preview.into_body(), 8192).await.unwrap()).unwrap();
    assert_eq!(preview["tiles"][0]["id"], "native_field");
    assert_eq!(preview["outdoor"], true);
    assert_eq!(terrain(31, 129).await.status(), 404);
    assert_eq!(terrain(30, 130).await.status(), 404);
    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.game_locale',18) WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read(&friend, "&source=preferred").await.1["source"], "sightings");
    assert_eq!(terrain(30, 129).await.status(), 404);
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

#[tokio::test]
async fn saved_area_spawn_overlay_uses_nearby_sections_and_calibrated_cave_floors_while_offline() {
    let (temp, mut app, viewer) = fixture().await;
    let spawns = temp.path().join("spawns");
    std::fs::create_dir(&spawns).unwrap();
    let point = |id, model, region, x, y, z| json!({
        "id":id,"model":model,"name":"Native monster","level":31,"region":region,"x":x,"y":y,"z":z
    });
    let mut rows = vec![
        point(1, 30, 25000, 6519., 1100., 0.),
        point(2, 30, 25001, 6529., 1100., 0.),
        point(3, 30, 24999, 6200., 1100., 0.),
        point(4, 30, 32769, -24390., 0., 0.),
        point(5, 30, 32769, -24390., 0., 10.),
        point(6, 30, 32769, -24390., 0., 50.),
    ];
    rows.extend((0..129).map(|index| point(1000 + index, 31, 23687, 100. + f64::from(index) / 10., 100., 0.)));
    std::fs::write(spawns.join("legion.json"), json!({"version":1,"server":"Legion","locale":"vSRO","spawns":rows}).to_string()).unwrap();
    app.monster_spawns = Some(Arc::new(Catalog::load(&spawns).unwrap()));
    let tile = |id, min, max| json!({
        "id":id,"server":"Legion","region":32769,
        "bounds":{"left":-24400,"bottom":-20,"right":-24300,"top":20},
        "altitude":{"min":min,"max":max}
    });
    std::fs::write(temp.path().join("manifest.json"),
        json!({"version":1,"tiles":[tile("lower",-10,10),tile("upper",10,50)]}).to_string()).unwrap();
    app.terrain = Some(Arc::new(Terrain::load(temp.path()).unwrap()));
    app.db(|db| {
        db.execute("UPDATE sroster_character SET received_at=datetime('now','-2 minutes'),
            latest=json_object('profile','Hunt','game_locale',22) WHERE id=1", [])?;
        let areas = json!([
            {"name":"Field","region":25000,"x":6519,"y":1100,"z":0,"radius":5,"radius_based":true,"enabled":true},
            {"name":"Lower","region":32769,"x":-24390,"y":0,"z":0,"radius":5,"radius_based":true,"enabled":false},
            {"name":"Unknown","region":32769,"x":-24390,"y":0,"enabled":false},
            {"name":"Empty","region":32770,"x":-24390,"y":0,"enabled":false},
            {"name":"Dense","region":23687,"x":100,"y":100,"enabled":false}
        ]);
        db.execute("INSERT INTO training_frames(character,installation,account,profile,at,areas)
            SELECT id,installation_id,account_id,'Hunt',reported_at,?1 FROM sroster_character WHERE id=1",
            [areas.to_string()])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let read = async |area: &str, include: bool, revision: Option<&str>| {
        let revision = revision.map_or_else(String::new, |revision| format!("&geometry_revision={revision}"));
        let response = api.clone().oneshot(Request::get(format!(
            "/api/characters/1/training/area-map?profile=Hunt&area={area}&include_spawns={include}{revision}"))
            .header("cookie", format!("sroster_session={viewer}")).body(Body::empty()).unwrap()).await.unwrap();
        let status = response.status();
        let data: Value = serde_json::from_slice(&to_bytes(response.into_body(), 32_000).await.unwrap()).unwrap();
        (status, data)
    };
    let legacy = read("Field", false, None).await.1;
    assert_eq!(legacy["spawn_catalog"], true);
    assert!(legacy["spawns"].is_null());
    let revision = legacy["geometry_revision"].as_str().unwrap();
    let (status, field) = read("Field", true, Some(revision)).await;
    assert_eq!(status, 200);
    assert_eq!(field["geometry_revision"], revision);
    assert!(field["live"].is_null());
    assert!(field["monsters"].is_null());
    assert_eq!(field["spawns"]["total"], 2);
    assert_eq!(field["spawns"]["in_radius"], 1);
    assert_eq!(field["spawns"]["sightings"][1]["region"], 25001);
    assert_eq!(field["spawns"]["species"][0]["model"], 30);
    let lower = read("Lower", true, None).await.1;
    assert_eq!(lower["spawns"]["nearby"], 1);
    assert_eq!(lower["spawns"]["unknown_floor"], 1);
    assert_eq!(lower["spawns"]["sightings"][0]["spawn_id"], 4);
    assert!(read("Unknown", true, None).await.1["spawns"].is_null());
    assert_eq!(read("Empty", true, None).await.1["spawns"]["total"], 0);
    let dense = read("Dense", true, None).await.1;
    assert_eq!(dense["spawns"]["nearby"], 128);
    assert_eq!(dense["spawns"]["total"], 129);
    assert_eq!(dense["spawns"]["sightings"][127]["spawn_id"], 1127);
    app.db(|db| {
        db.execute("UPDATE training_frames SET areas=json_set(areas,'$[0].radius',15) WHERE character=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read("Field", true, Some(revision)).await.0, 409);
    let updated = read("Field", false, None).await.1;
    let current = updated["geometry_revision"].as_str().unwrap();
    assert_ne!(current, revision);
    let (status, field) = read("Field", true, Some(current)).await;
    assert_eq!(status, 200);
    assert_eq!(field["spawns"]["in_radius"], 2);
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read("Field", true, Some(current)).await.0, 404);
}
