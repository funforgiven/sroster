use axum::{body::{Body, to_bytes}, http::Request};
use serde_json::{Value, json};
use tower::ServiceExt;

use super::*;
use crate::{auth, router, tests::fixture};

const PATH: &str = "/api/characters/1/map/terrain";
const VIEW: &str = "?left=6300&bottom=960&right=6600&top=1140";

async fn read(app: &App, session: &str, path: &str) -> Response {
    router(app.clone()).oneshot(Request::get(path)
        .header("cookie", format!("sroster_session={session}"))
        .body(Body::empty()).unwrap()).await.unwrap()
}

fn tile(server: &str, id: &str, region: Option<u16>, left: i64) -> Value {
    json!({"server":server,"id":id,"region":region,
        "bounds":{"left":left,"bottom":960,"right":left+192,"top":1152}})
}

#[tokio::test]
async fn terrain_uses_the_current_reporters_server_space_and_grant() {
    let (temp, mut app, friend) = fixture().await;
    let mut cave = tile("Legion","cave",Some(32769),6336);
    cave["altitude"] = json!({"min":-7.17,"max":10});
    let mut upper_floor = tile("Legion","upper_floor",Some(32769),6336);
    upper_floor["altitude"] = json!({"min":10,"max":50});
    let manifest = json!({"version":1,"tiles":[
        tile("Legion","outdoor",None,6336),
        tile("Legion","next_section",None,6528),
        tile("Legion","too_far",None,6720),
        cave,
        upper_floor,
        tile("Legion","other_cave",Some(32770),6336),
        tile("Other","other_server",None,6336),
    ]});
    let dir = temp.path();
    std::fs::write(dir.join("manifest.json"), manifest.to_string()).unwrap();
    let png = resvg::tiny_skia::Pixmap::new(1,1).unwrap().encode_png().unwrap();
    std::fs::write(dir.join("outdoor.png"), &png).unwrap();
    std::fs::write(dir.join("cave.png"), &png).unwrap();
    std::fs::write(dir.join("upper_floor.png"), &png).unwrap();
    std::fs::write(dir.join("next_section.png"), b"not an image").unwrap();
    app.terrain = Some(Arc::new(Terrain::load(dir).unwrap()));
    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_object('region',25000,'x',6428.2,'y',1086.7) WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();

    let listing = format!("{PATH}{VIEW}");
    assert_eq!(read(&app, "", &listing).await.status(), 401);
    assert_eq!(read(&app, "", &format!("{PATH}/outdoor")).await.status(), 401);
    assert_eq!(read(&app, &friend, &format!("{PATH}?left=10&bottom=0&right=5&top=8")).await.status(), 400);
    let view = read(&app, &friend, &listing).await;
    assert_eq!(view.status(), 200);
    let value: Value = serde_json::from_slice(&to_bytes(view.into_body(), 16_000).await.unwrap()).unwrap();
    assert_eq!(value, json!({"server":"Legion","region":25000,"outdoor":true,"z":null,"truncated":false,
        "tiles":[{"id":"outdoor","bounds":{"left":6336.,"bottom":960.,"right":6528.,"top":1152.}},
                 {"id":"next_section","bounds":{"left":6528.,"bottom":960.,"right":6720.,"top":1152.}}]}));
    for tile in ["other_server", "next_section", "cave"] {
        assert_eq!(read(&app, &friend, &format!("{PATH}/{tile}")).await.status(), 404);
    }
    let image = read(&app, &friend, &format!("{PATH}/outdoor")).await;
    assert_eq!(image.status(), 200);
    assert_eq!(image.headers()[header::CONTENT_TYPE], "image/png");
    assert_eq!(image.headers()[header::CACHE_CONTROL], "no-store");
    assert_eq!(&to_bytes(image.into_body(), 1024).await.unwrap()[..], png.as_slice());

    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_object('region',32769,'x',6428.2,'y',1086.7,'z',0) WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    let view = read(&app, &friend, &listing).await;
    let value: Value = serde_json::from_slice(&to_bytes(view.into_body(), 16_000).await.unwrap()).unwrap();
    assert_eq!(value["tiles"].as_array().unwrap().len(), 1);
    assert_eq!(value["tiles"][0]["id"], "cave");
    assert_eq!(value["outdoor"], false);
    assert_eq!(read(&app, &friend, &format!("{PATH}/outdoor")).await.status(), 404);
    assert_eq!(read(&app, &friend, &format!("{PATH}/other_cave")).await.status(), 404);
    assert_eq!(read(&app, &friend, &format!("{PATH}/cave")).await.status(), 200);
    assert_eq!(read(&app, &friend, &format!("{PATH}/upper_floor")).await.status(), 404);
    for (height, expected) in [(-10., 200), (-10.18, 404)] {
        app.db(move |db| {
            db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.z',?1) WHERE id=1", [height])?;
            Ok(())
        }).await.unwrap();
        let view = read(&app, &friend, &listing).await;
        let value: Value = serde_json::from_slice(&to_bytes(view.into_body(), 16_000).await.unwrap()).unwrap();
        assert_eq!(value["z"], height);
        assert_eq!(value["tiles"].as_array().unwrap().len(), usize::from(expected == 200));
        if expected == 200 {
            assert_eq!(value["reusable_heights"], json!([-10.17, 10.]));
        } else {
            assert!(value.get("reusable_heights").is_none());
        }
        assert_eq!(read(&app, &friend, &format!("{PATH}/cave")).await.status(), expected);
        assert_eq!(read(&app, &friend, &format!("{PATH}/upper_floor")).await.status(), 404);
    }
    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.z',10) WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read(&app, &friend, &format!("{PATH}/cave")).await.status(), 404);
    assert_eq!(read(&app, &friend, &format!("{PATH}/upper_floor")).await.status(), 200);
    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_remove(latest,'$.z') WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read(&app, &friend, &format!("{PATH}/upper_floor")).await.status(), 404);

    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let session = "a".repeat(32);
    let observed_session = session.clone();
    let at = chrono::Utc::now().timestamp() - 2;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1,latest=json_set(latest,'$.z',0)
            WHERE id=1", [at])?;
        crate::social::bind_report(db, 1, 1, None, None, Some(&observed_session))?;
        Ok(())
    }).await.unwrap();
    let live = async |sequence, region, z| {
        let body = json!({"server":"Legion","name":"Blade","at":at,"game_session":session,
            "sequence":sequence,"teleport":sequence,
            "position":{"region":region,"x":6428.2,"y":1086.7,"z":z}});
        let response = router(app.clone()).oneshot(Request::post("/v1/telemetry/live")
            .header("authorization", format!("Bearer {credential}")).header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap();
        assert_eq!(response.status(), 204);
    };
    live(1, 32769, 12).await;
    let view = read(&app, &friend, &listing).await;
    let value: Value = serde_json::from_slice(&to_bytes(view.into_body(), 16_000).await.unwrap()).unwrap();
    assert_eq!(value["z"], 12.0);
    assert_eq!(value["tiles"][0]["id"], "upper_floor");
    assert_eq!(read(&app, &friend, &format!("{PATH}/cave")).await.status(), 404);
    assert_eq!(read(&app, &friend, &format!("{PATH}/upper_floor")).await.status(), 200);
    live(2, 32770, 12).await;
    let view = read(&app, &friend, &listing).await;
    let value: Value = serde_json::from_slice(&to_bytes(view.into_body(), 16_000).await.unwrap()).unwrap();
    assert_eq!(value["region"], 32770);
    assert_eq!(value["tiles"][0]["id"], "other_cave");
    assert_eq!(read(&app, &friend, &format!("{PATH}/upper_floor")).await.status(), 404);
    app.db(move |db| {
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at + 1])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read(&app, &friend, &format!("{PATH}/cave")).await.status(), 200);

    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read(&app, &friend, &listing).await.status(), 404);
    assert_eq!(read(&app, &friend, &format!("{PATH}/cave")).await.status(), 404);
}

#[tokio::test]
async fn flower_terrain_uses_the_saved_outdoor_spot_and_current_scope() {
    let (temp, mut app, friend) = fixture().await;
    let manifest = json!({"version":1,"tiles":[
        tile("Legion","outdoor",None,6336),
        tile("Legion","cave",Some(32769),6336),
        tile("Other","other_server",None,6336)
    ]});
    std::fs::write(temp.path().join("manifest.json"), manifest.to_string()).unwrap();
    let png = resvg::tiny_skia::Pixmap::new(1, 1).unwrap().encode_png().unwrap();
    for id in ["outdoor", "cave", "other_server"] {
        std::fs::write(temp.path().join(format!("{id}.png")), &png).unwrap();
    }
    app.terrain = Some(Arc::new(Terrain::load(temp.path()).unwrap()));
    let state = json!({"enabled":true,"slots":[
        {"enabled":true,"item":"","position":{"region":25000,"x":6428.2,"y":1086.7}},
        null,
        {"enabled":false,"item":"","position":{"region":32769,"x":6428.2,"y":1086.7}},
        {"enabled":false,"item":"","position":{"region":25001,"x":6428.2,"y":1086.7}},
        {"enabled":false,"item":"","position":null}
    ]});
    app.db(move |db| {
        db.execute("UPDATE sroster_character SET latest=json_object('profile','Hunt','region',32769,'x',6428.2,'y',1086.7),
            received_at=datetime('now','-91 seconds') WHERE id=1", [])?;
        db.execute("INSERT INTO training_frames(character,installation,account,profile,at,flowers)
            SELECT id,installation_id,account_id,'Hunt',reported_at,?1 FROM sroster_character WHERE id=1",
            [state.to_string()])?;
        Ok(())
    }).await.unwrap();
    let path = "/api/characters/1/training/flowers";
    let listing = format!("{path}/1/terrain{VIEW}&profile=Hunt");
    let image = format!("{path}/1/terrain/outdoor?profile=Hunt");
    assert_eq!(read(&app, "", &listing).await.status(), 401);
    let response = read(&app, &friend, &listing).await;
    assert_eq!(response.status(), 200);
    let data: Value = serde_json::from_slice(&to_bytes(response.into_body(), 16_000).await.unwrap()).unwrap();
    assert_eq!(data["region"], 25000);
    assert_eq!(data["outdoor"], true);
    assert_eq!(data["tiles"].as_array().unwrap().len(), 1);
    assert_eq!(data["tiles"][0]["id"], "outdoor");
    assert_eq!(&to_bytes(read(&app, &friend, &image).await.into_body(), 1024).await.unwrap()[..], png.as_slice());
    for slot in [0, 2, 3, 4, 5, 6] {
        let request = format!("{path}/{slot}/terrain{VIEW}&profile=Hunt");
        assert_eq!(read(&app, &friend, &request).await.status(), 404);
    }
    for id in ["cave", "other_server"] {
        assert_eq!(read(&app, &friend, &format!("{path}/1/terrain/{id}?profile=Hunt")).await.status(), 404);
    }
    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.profile','Changed') WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read(&app, &friend, &image).await.status(), 404);
    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.profile','Hunt') WHERE id=1", [])?;
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read(&app, &friend, &listing).await.status(), 404);
    assert_eq!(read(&app, &friend, &image).await.status(), 404);
}

#[tokio::test]
async fn training_terrain_uses_the_selected_saved_area_and_rechecks_image_access() {
    let (temp, mut app, friend) = fixture().await;
    let mut cave = tile("Legion", "cave", Some(32769), 6336);
    cave["altitude"] = json!({"min":-10,"max":10});
    let mut upper = tile("Legion", "upper", Some(32769), 6336);
    upper["altitude"] = json!({"min":10,"max":50});
    let mut lower_neighbor = tile("Legion", "cave_neighbor", Some(32769), 6528);
    lower_neighbor["altitude"] = cave["altitude"].clone();
    let mut other_server = tile("Other", "other_server", Some(32769), 6336);
    other_server["altitude"] = json!({"min":-4,"max":4});
    let mut overlap = tile("Legion", "overlap", Some(32769), 6336);
    overlap["altitude"] = json!({"min":60,"max":70});
    let mut overlapping = tile("Legion", "overlapping", Some(32769), 6336);
    overlapping["altitude"] = json!({"min":65,"max":75});
    let manifest = json!({"version":1,"tiles":[
        cave, lower_neighbor, upper, overlap, overlapping, tile("Legion","outdoor",None,6336), other_server,
    ]});
    let dir = temp.path();
    std::fs::write(dir.join("manifest.json"), manifest.to_string()).unwrap();
    let png = resvg::tiny_skia::Pixmap::new(1, 1).unwrap().encode_png().unwrap();
    for id in ["cave", "cave_neighbor", "upper", "overlap", "overlapping", "outdoor", "other_server"] {
        std::fs::write(dir.join(format!("{id}.png")), &png).unwrap();
    }
    app.terrain = Some(Arc::new(Terrain::load(dir).unwrap()));
    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_object('profile','','region',25000,'x',6428.2,'y',1086.7) WHERE id=1", [])?;
        let areas = json!([
            {"name":"Cave & side","enabled":false,"region":32769,"x":6428.2,"y":1086.7,"z":0,"radius_based":true,"radius":5},
            {"name":"Upper","enabled":false,"region":32769,"x":6428.2,"y":1086.7,"z":10,"radius_based":true,"radius":5},
            {"name":"Unknown floor","enabled":false,"region":32769,"x":6428.2,"y":1086.7},
            {"name":"Ambiguous","enabled":false,"region":32769,"x":6428.2,"y":1086.7,"z":66},
            {"name":"Town","enabled":true,"region":25000,"x":6428.2,"y":1086.7,"z":0},
            {"name":"Wrong section","enabled":false,"region":25001,"x":6428.2,"y":1086.7}
        ]);
        db.execute("INSERT INTO training_frames(character,installation,account,profile,at,areas)
            SELECT id,installation_id,account_id,'',reported_at,?1 FROM sroster_character WHERE id=1",
            [areas.to_string()])?;
        Ok(())
    }).await.unwrap();
    let path = "/api/characters/1/training/area-map/terrain";
    let choice = "profile=&area=Cave+%26+side";
    let view = format!("{path}{VIEW}&{choice}");
    let image = format!("{path}/cave?{choice}");
    assert_eq!(read(&app, "", &view).await.status(), 401);
    let response = read(&app, &friend, &view).await;
    assert_eq!(response.status(), 200);
    let data: Value = serde_json::from_slice(&to_bytes(response.into_body(), 16_000).await.unwrap()).unwrap();
    assert_eq!(data["region"], 32769);
    assert_eq!(data["z"], 0.);
    assert_eq!(data["tiles"].as_array().unwrap().len(), 2);
    assert_eq!(data["tiles"][0]["id"], "cave");
    let response = read(&app, &friend, &image).await;
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    assert_eq!(&to_bytes(response.into_body(), 1024).await.unwrap()[..], png.as_slice());
    for id in ["outdoor", "upper", "other_server"] {
        assert_eq!(read(&app, &friend, &format!("{path}/{id}?{choice}")).await.status(), 404);
    }
    for area in ["Unknown+floor", "Wrong+section", "Missing"] {
        assert_eq!(read(&app, &friend, &format!("{path}/cave?profile=&area={area}")).await.status(), 404);
    }
    for id in ["overlap", "overlapping"] {
        assert_eq!(read(&app, &friend, &format!("{path}/{id}?profile=&area=Ambiguous")).await.status(), 404);
    }
    assert_eq!(read(&app, &friend, &format!("{path}/outdoor?profile=&area=Town")).await.status(), 200);
    assert_eq!(read(&app, &friend, &format!("{path}{VIEW}&profile=Other&area=Town")).await.status(), 404);
    let preview = async |area: &str| {
        let path = format!("/api/characters/1/training/area-map?profile=&area={area}");
        let response = read(&app, &friend, &path).await;
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 16_000).await.unwrap()).unwrap()
    };
    assert_eq!(preview("Cave+%26+side").await["live_on_map"], false);
    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.region',32769,'$.z',0) WHERE id=1", [])?;
        let layers = json!({"monsters":[
            {"name":"Lower","region":32769,"x":6428.2,"y":1086.7,"z":-10},
            {"name":"Upper","region":32769,"x":6428.2,"y":1086.7,"z":10},
            {"name":"Missing height","region":32769,"x":6428.2,"y":1086.7},
            {"name":"Outside calibration","region":32769,"x":6428.2,"y":1086.7,"z":50},
            {"name":"Other region","region":32770,"x":6428.2,"y":1086.7}
        ]});
        db.execute("INSERT INTO map_frames(character,at,layers)
            SELECT id,reported_at,?1 FROM sroster_character WHERE id=1", [layers.to_string()])?;
        Ok(())
    }).await.unwrap();
    let lower = preview("Cave+%26+side").await;
    assert_eq!(lower["live_on_map"], true);
    assert_eq!(lower["monsters"]["nearby"], 1);
    assert_eq!(lower["monsters"]["in_radius"], 1);
    assert_eq!(lower["monsters"]["unknown_floor"], 2);
    assert_eq!(lower["monsters"]["sightings"][0]["name"], "Lower");
    assert_eq!(lower["monsters"]["species"][0]["name"], "Lower");
    let revision = lower["geometry_revision"].as_str().unwrap();
    let pinned_view = format!("{view}&geometry_revision={revision}");
    let pinned_image = format!("{image}&geometry_revision={revision}");
    assert_eq!(read(&app, &friend, &pinned_view).await.status(), 200);
    assert_eq!(read(&app, &friend, &pinned_image).await.status(), 200);
    let upper = preview("Upper").await;
    assert_eq!(upper["live"]["region"], 32769);
    assert_eq!(upper["live_on_map"], false);
    assert!(upper["monsters"].is_null());
    assert!(preview("Unknown+floor").await["monsters"].is_null());
    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.z',10) WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    let upper = preview("Upper").await;
    assert_eq!(upper["live_on_map"], true);
    assert_eq!(upper["monsters"]["sightings"][0]["name"], "Upper");
    assert_eq!(preview("Cave+%26+side").await["live_on_map"], false);
    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_remove(latest,'$.z') WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(preview("Upper").await["live_on_map"], false);
    assert_eq!(preview("Cave+%26+side").await["geometry_revision"], revision);
    app.db(|db| {
        db.execute("UPDATE training_frames SET areas=json_set(areas,'$[0].z',10) WHERE character=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read(&app, &friend, &pinned_view).await.status(), 409);
    assert_eq!(read(&app, &friend, &pinned_image).await.status(), 409);
    let changed = preview("Cave+%26+side").await;
    let current = changed["geometry_revision"].as_str().unwrap();
    assert_ne!(current, revision);
    assert_eq!(read(&app, &friend, &format!("{path}/upper?{choice}&geometry_revision={current}")).await.status(), 200);
    assert_eq!(read(&app, &friend, &image).await.status(), 404);
    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.profile','Changed') WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read(&app, &friend, &image).await.status(), 404);
    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.profile','') WHERE id=1", [])?;
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read(&app, &friend, &view).await.status(), 404);
    assert_eq!(read(&app, &friend, &image).await.status(), 404);
}

#[test]
fn overlapping_cave_altitudes_do_not_supply_a_floor() {
    let bands = [Altitude { min: -10., max: 10. }, Altitude { min: 5., max: 20. }];
    let floor = CaveFloor { bands: &bands, selected: CaveFloor::band_at(&bands, Some(0.)) };
    assert!(floor.compare(Some(4.)) == FloorRelation::Same);
    assert!(floor.compare(Some(6.)) == FloorRelation::Unknown);
    assert!(floor.compare(Some(10.)) == FloorRelation::Other);
    assert!(CaveFloor::band_at(&bands, Some(6.)).is_none());
    assert_eq!(CaveFloor { bands: &bands, selected: None }.discovery_height(Some(6.)), None);
}

#[test]
fn native_height_boundaries_narrow_a_reusable_floor_without_losing_its_standing_margin() {
    let mut lower = [-8., 10.];
    let mut upper = lower;
    let native = [[-5., 4.], [4., 10.]];
    constrain_discovery_heights(&mut lower, -5., Some(-5.), native.into_iter());
    constrain_discovery_heights(&mut upper, 7., Some(-5.), native.into_iter());
    assert_eq!(lower, [-8., 4.]);
    assert_eq!(upper, [4., 10.]);
}

#[test]
fn live_height_margin_leaves_inter_floor_gaps_and_ambiguity_unassigned() {
    let bands = [Altitude { min: -7.17, max: 10.75 }, Altitude { min: 11.56, max: 25.34 }];
    let selected = |height| CaveFloor { bands: &bands, selected: CaveFloor::band_at(&bands, height) }
        .with_live_standing_height(height);
    assert!(selected(Some(-10.)).selected == Some(bands[0]));
    assert_eq!(selected(Some(-10.)).discovery_height(Some(-10.)), Some(bands[0].min));
    assert!(selected(None).selected.is_none());
    assert!(selected(Some(11.)).selected.is_none());
    assert!(selected(Some(26.)).selected.is_none());
    let ambiguous = [bands[0], Altitude { min: bands[0].min, max: 5. }];
    assert!(CaveFloor { bands: &ambiguous, selected: None }
        .with_live_standing_height(Some(-10.)).selected.is_none());
    let overlap = [Altitude { min: -5., max: 5. }, Altitude { min: 4., max: 10. }];
    let below_overlap = CaveFloor { bands: &overlap, selected: CaveFloor::band_at(&overlap, Some(0.)) };
    let above_overlap = CaveFloor { bands: &overlap, selected: CaveFloor::band_at(&overlap, Some(7.)) };
    assert_eq!(below_overlap.reusable_heights(Some(0.), true), Some([-8., 4.]));
    assert_eq!(above_overlap.reusable_heights(Some(7.), true), Some([5., 10.]));
}

#[tokio::test]
async fn monster_location_catalog_keeps_stacked_floors_and_merges_recent_sightings_on_each_floor() {
    let (temp, mut app, friend) = fixture().await;
    let mut lower = tile("Legion", "lower", Some(32769), 6336);
    lower["altitude"] = json!({"min":-10,"max":10});
    let mut upper = tile("Legion", "upper", Some(32769), 6336);
    upper["altitude"] = json!({"min":10,"max":50});
    let dir = temp.path();
    std::fs::write(dir.join("manifest.json"), json!({"version":1,"tiles":[lower,upper]}).to_string()).unwrap();
    let png = resvg::tiny_skia::Pixmap::new(1,1).unwrap().encode_png().unwrap();
    std::fs::write(dir.join("upper.png"), &png).unwrap();
    std::fs::write(dir.join("lower.png"), &png).unwrap();
    app.terrain = Some(Arc::new(Terrain::load(dir).unwrap()));
    let token = format!("sroster_{}", auth::random());
    let digest = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 2;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1,latest=json_object('region',32769) WHERE id=1", [at])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let observe = async |at, markers: Value| {
        api.clone().oneshot(Request::post("/v1/map")
            .header("authorization", format!("Bearer {token}")).header("content-type", "application/json")
            .body(Body::from(json!({"server":"Legion","name":"Blade","at":at,
                "layers":{"monster_models":true,"monsters":markers}}).to_string())).unwrap()).await.unwrap().status()
    };
    let marker = |z: Option<f64>| json!({"name":"Native cave wolf","model":30,"level":31,"region":32769,"x":6405.,"y":1086.,"z":z});
    assert_eq!(observe(at, json!([marker(Some(-4.)), marker(Some(22.)), marker(None)])).await, 204);
    app.db(move |db| {
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at + 1])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(observe(at+1, json!([marker(Some(0.))])).await, 204);
    let path = "/api/characters/1/training/monster-areas?level=31&model=30";
    let response = read(&app, &friend, path).await;
    assert_eq!(response.status(), 200);
    let data: Value = serde_json::from_slice(&to_bytes(response.into_body(), 16_000).await.unwrap()).unwrap();
    assert_eq!(data["monsters"][0]["area_count"], 3);
    let areas = data["areas"].as_array().unwrap();
    assert_eq!(areas.len(), 3);
    assert_eq!(areas[0]["floor"], json!([-10.,10.]));
    assert_eq!(areas[0]["z"], 0.);
    assert_eq!(areas[0]["seen_at"], at + 1);
    assert!(areas[1]["floor"].is_null());
    assert!(areas[1]["z"].is_null());
    assert_eq!(areas[2]["floor"], json!([10.,50.]));
    assert_eq!(areas[2]["z"], 22.);

    let path = "/api/characters/1/training/monster-areas/terrain";
    let viewport = "left=6300&bottom=960&right=6600&top=1140";
    let selection = |area: &Value| format!("source=sightings&level=31&model=30&location={}&seen_at={}",
        area["sighting_id"].as_str().unwrap(), area["seen_at"].as_i64().unwrap());
    for (area, tile) in [(0, Some("lower")), (1, None), (2, Some("upper"))] {
        let listing = read(&app, &friend, &format!("{path}?{viewport}&{}", selection(&areas[area]))).await;
        assert_eq!(listing.status(), 200);
        let data: Value = serde_json::from_slice(&to_bytes(listing.into_body(), 16_000).await.unwrap()).unwrap();
        let ids = data["tiles"].as_array().unwrap().iter().map(|row| row["id"].as_str().unwrap()).collect::<Vec<_>>();
        assert_eq!(ids, tile.into_iter().collect::<Vec<_>>());
    }
    let upper = selection(&areas[2]);
    let image = read(&app, &friend, &format!("{path}/upper?{upper}")).await;
    assert_eq!(image.status(), 200);
    assert_eq!(image.headers()[header::CACHE_CONTROL], "no-store");
    assert_eq!(&to_bytes(image.into_body(), 1024).await.unwrap()[..], png.as_slice());
    assert_eq!(read(&app, &friend, &format!("{path}/lower?{upper}")).await.status(), 404);
    assert_eq!(read(&app, "", &format!("{path}/upper?{upper}")).await.status(), 401);
    assert_eq!(read(&app, &friend, &format!("{path}/upper?{}", upper.replace("model=30","model=31"))).await.status(), 404);
    assert_eq!(read(&app, &friend, &format!("{path}/upper?{}", upper.replace("&seen_at=", "0&seen_at="))).await.status(), 404);
    app.db(|db| {
        db.execute("UPDATE monster_area_sightings SET seen_at=seen_at+1 WHERE model=30 AND z=22", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read(&app, &friend, &format!("{path}/upper?{upper}")).await.status(), 404);
}

#[tokio::test]
async fn route_terrain_uses_only_the_current_viewers_ready_receipt_and_waypoint_height() {
    let (temp, mut app, friend) = fixture().await;
    let dir = temp.path();
    let mut low = tile("Legion", "low_floor", Some(32769), 6336);
    low["altitude"] = json!({"min":-10,"max":10});
    let mut high = tile("Legion", "high_floor", Some(32769), 6336);
    high["altitude"] = json!({"min":10,"max":30});
    let manifest = json!({"version":1,"tiles":[low,high,
        tile("Legion","outdoors",None,6336),
        tile("Legion","other_area",Some(32770),6336),
        tile("Other","other_server",Some(32769),6336)
    ]});
    std::fs::write(dir.join("manifest.json"), manifest.to_string()).unwrap();
    let png = resvg::tiny_skia::Pixmap::new(1, 1).unwrap().encode_png().unwrap();
    for name in ["low_floor", "high_floor", "outdoors", "other_area", "other_server"] {
        std::fs::write(dir.join(format!("{name}.png")), &png).unwrap();
    }
    app.terrain = Some(Arc::new(Terrain::load(dir).unwrap()));

    let request = Uuid::new_v4();
    let inspection = Uuid::new_v4();
    let expired = Uuid::new_v4();
    let queued = Uuid::new_v4();
    let owner = auth::random();
    let digest = auth::digest(&owner);
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [digest])?;
        db.execute("UPDATE sroster_character SET latest=json_object('region',25000,'x',6428.2,'y',1086.7) WHERE id=1", [])?;
        let script = "walk,6428,1087,0\nteleport,GATE_A,GATE_B\nwalk,32769,6428,1087,0\nwalk,32769,6429,1087,10";
        for (id, state, offset) in [(request, "ready", 45), (expired, "ready", -901), (queued, "queued", 45)] {
            db.execute("INSERT INTO native_route_requests
                (id,actor,character,installation,destination,mode,status,created,expires,script)
                VALUES(?1,2,1,1,'{}','allow_teleports',?2,unixepoch()-5,unixepoch()+?3,?4)",
                params![id.to_string(), state, offset, (state == "ready").then_some(script)])?;
        }
        let preview = json!({"legs":[[{"line":1,"x":6428,"y":1087,"z":0,"region":32769}]],
            "distance":0,"estimated_seconds":25,"wait_ms":0,"teleports":1,"teleport_steps":[],
            "estimated_gold":0,"skipped_lines":[],"preview_only":true});
        db.execute("INSERT INTO native_route_requests
            (id,actor,character,installation,destination,mode,status,created,expires,walk_on_preview)
            VALUES(?1,2,1,1,'{}','allow_teleports','ready',unixepoch()-5,unixepoch()+45,?2)",
            params![inspection.to_string(), preview.to_string()])?;
        Ok(())
    }).await.unwrap();
    let result = |id| format!("/api/characters/1/routes/calculations/{id}");
    let prefix = format!("{}/terrain", result(request));
    let selected = format!("{prefix}/1/1");
    let listing = format!("{selected}{VIEW}");
    let result_body = read(&app, &friend, &result(request)).await;
    let body: Value = serde_json::from_slice(&to_bytes(result_body.into_body(), 16_000).await.unwrap()).unwrap();
    assert_eq!(body["preview"]["terrain_source"]["request"], request.to_string());
    assert!(body["preview"]["terrain_source"]["expires_at"].as_i64().is_some());
    assert_eq!(read(&app, &owner, &listing).await.status(), 404);
    assert_eq!(read(&app, "", &listing).await.status(), 401);
    let view = read(&app, &friend, &listing).await;
    assert_eq!(view.status(), 200);
    let body: Value = serde_json::from_slice(&to_bytes(view.into_body(), 16_000).await.unwrap()).unwrap();
    assert_eq!(body["region"], 32769);
    assert_eq!(body["z"], 10.);
    assert_eq!(body["tiles"].as_array().unwrap().len(), 1);
    assert_eq!(body["tiles"][0]["id"], "high_floor");
    for id in ["low_floor", "outdoors", "other_area", "other_server"] {
        assert_eq!(read(&app, &friend, &format!("{selected}/{id}")).await.status(), 404);
    }
    let image_path = format!("{selected}/high_floor");
    let image = read(&app, &friend, &image_path).await;
    assert_eq!(image.status(), 200);
    assert_eq!(image.headers()[header::CACHE_CONTROL], "no-store");
    assert_eq!(read(&app, &friend, &format!("{prefix}/0/0/outdoors")).await.status(), 200);
    assert_eq!(read(&app, &friend, &format!("{prefix}/1/2{VIEW}")).await.status(), 404);
    assert_eq!(read(&app, &friend, &format!("{}/terrain/0/0/low_floor", result(inspection))).await.status(), 200);
    for id in [expired, queued] {
        assert_eq!(read(&app, &friend, &format!("{}/terrain/1/1{VIEW}", result(id))).await.status(), 404);
    }
    assert_eq!(read(&app, &friend, &format!("{PATH}/high_floor")).await.status(), 404);
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read(&app, &friend, &listing).await.status(), 404);
    assert_eq!(read(&app, &friend, &image_path).await.status(), 404);
}

#[test]
fn manifest_requires_unique_ids_safe_filenames_and_ordered_bounds() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let repeated = tile("Legion","tile",None,6336);
    let mut reversed = tile("Legion","reversed",None,6336);
    reversed["bounds"]["right"] = json!(6300);
    let mut outdoor_altitude = tile("Legion","outdoor_altitude",None,6336);
    outdoor_altitude["altitude"] = json!({"min":0,"max":1});
    for rows in [
        vec![tile("Legion","../private",None,6300)],
        vec![repeated.clone(), repeated],
        vec![reversed],
        vec![outdoor_altitude],
    ] {
        std::fs::write(root.join("manifest.json"), json!({"version":1,"tiles":rows}).to_string()).unwrap();
        assert!(Terrain::load(root).is_err());
    }
}
