use super::*;
use crate::{router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::Request};
use tower::ServiceExt;

#[test]
fn older_pace_customizations_gain_hidden_slots_and_the_preset_has_live_pace() {
    let mut board = preset().computer;
    let pace = board.iter_mut().find(|block| block.kind == Card::Pace).unwrap();
    let tiles = pace.tiles.as_mut().unwrap();
    let visible: Vec<_> = tiles.iter().filter(|tile| tile.visible).map(|tile| tile.kind.as_str()).collect();
    assert_eq!(visible.as_slice(), LIVE_PACE);
    tiles.retain(|tile| !ADDED_PACE.contains(&tile.kind.as_str()));
    let raw_xp = tiles.iter_mut().find(|tile| tile.kind == "xp_per_hour").unwrap();
    raw_xp.visible = true;
    let older = json!(tiles);
    normalize_board(&mut board, Device::Computer).unwrap();
    let pace = board.iter().find(|block| block.kind == Card::Pace).unwrap();
    let tiles = pace.tiles.as_ref().unwrap();
    assert_eq!(json!(&tiles[..4]), older);
    assert!(tiles[4..].iter().all(|tile| !tile.visible));
}

#[test]
fn older_now_customizations_keep_order_and_visibility_while_gaining_hidden_tiles() {
    let mut board = preset().phone;
    let now = board.iter_mut().find(|block| block.kind == Card::Now).unwrap();
    let tiles = now.tiles.as_mut().unwrap();
    let visible: Vec<_> = tiles.iter().filter(|tile| tile.visible).map(|tile| tile.kind.as_str()).collect();
    assert_eq!(visible.as_slice(), LIVE_NOW);
    tiles.retain(|tile| !LIVE_NOW.contains(&tile.kind.as_str()));
    tiles.reverse();
    tiles[0].visible = true;
    let before = json!(tiles);
    let old_count = tiles.len();
    normalize_board(&mut board, Device::Phone).unwrap();
    let now = board.iter().find(|block| block.kind == Card::Now).unwrap();
    let tiles = now.tiles.as_ref().unwrap();
    assert_eq!(json!(&tiles[..old_count]), before);
    assert!(tiles[old_count..].iter().all(|tile| !tile.visible));
}

#[tokio::test]
async fn overview_layouts_keep_device_defaults_and_private_overrides_scoped() {
    let (_temp, app, viewer) = fixture().await;
    let owner = auth::random();
    let hash = auth::digest(&owner);
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)",[hash])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = |method: &str, session: &str, body: Value| {
        let request = Request::builder().method(method).uri("/api/preferences/overview-layouts")
            .header("cookie",format!("sroster_session={session}"))
            .header("origin","http://localhost:8000")
            .header("x-csrf-token","fixture-csrf")
            .header("content-type","application/json")
            .body(Body::from(body.to_string())).unwrap();
        let api = api.clone();
        async move {
            let response = api.oneshot(request).await.unwrap();
            let status = response.status();
            let bytes = to_bytes(response.into_body(),50_000).await.unwrap();
            (status,serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null))
        }
    };
    let initial = send("GET",&viewer,Value::Null).await.1;
    let mut devices = initial["preset"]["devices"].clone();
    assert_eq!(devices["phone"].as_array().unwrap().len(), CARDS.len() + METRICS.len());
    for device in ["computer", "phone"] {
        let blocks = devices[device].as_array_mut().unwrap();
        blocks.truncate(CARDS.len());
        for block in blocks { block.as_object_mut().unwrap().remove("tiles"); }
    }
    let id = Uuid::new_v4();
    let mut settings = json!({
        "revision":0,"defaults":{"computer":id,"phone":null},
        "layouts":[{"id":id,"name":"  Raid  ","devices":devices}],
        "overrides":[{"character_id":1,"device":"computer","layout":null},
            {"character_id":1,"device":"phone","layout":id}],
    });
    let mut invalid = settings.clone();
    invalid["layouts"][0]["devices"]["phone"][0]["width"] = json!(0);
    assert_eq!(send("PUT",&viewer,invalid).await.0, StatusCode::BAD_REQUEST);
    let mut foreign = settings.clone();
    foreign["overrides"][0]["character_id"] = json!(99);
    assert_eq!(send("PUT",&viewer,foreign).await.0, StatusCode::NOT_FOUND);
    settings["layouts"][0]["devices"]["phone"][1]["visible"] = json!(false);
    let saved = send("PUT",&viewer,settings.clone()).await.1;
    assert_eq!(saved["settings"]["defaults"],json!({"computer":id,"phone":null}));
    assert_eq!(saved["settings"]["layouts"][0]["name"],"Raid");
    assert_eq!(saved["settings"]["overrides"], settings["overrides"]);
    let mut update = saved["settings"].clone();
    let original_phone = update["layouts"][0]["devices"]["phone"].clone();
    assert_eq!(original_phone[1]["visible"], false);
    assert_eq!(original_phone.as_array().unwrap().len(), CARDS.len() + METRICS.len());
    let original_computer = update["layouts"][0]["devices"]["computer"].clone();
    let computer = &mut update["layouts"][0]["devices"]["computer"];
    computer[0]["tiles"].as_array_mut().unwrap().insert(0, json!({"kind":"xp_gained","visible":true}));
    computer[0]["tiles"][1]["visible"] = json!(false);
    let mut invalid_metrics = update.clone();
    let invalid_board = invalid_metrics["layouts"][0]["devices"]["computer"].as_array_mut().unwrap();
    invalid_board.iter_mut().find(|block| block["kind"] == "xp_gained").unwrap()["visible"] = json!(true);
    assert_eq!(send("PUT",&viewer,invalid_metrics).await.0, StatusCode::BAD_REQUEST);
    let mut invalid_tiles = update.clone();
    invalid_tiles["layouts"][0]["devices"]["computer"][2]["tiles"].as_array_mut().unwrap()
        .push(json!({"kind":"xp_gained","visible":false}));
    assert_eq!(send("PUT",&viewer,invalid_tiles).await.0, StatusCode::BAD_REQUEST);
    update["layouts"][0]["devices"]["computer"][2]["tiles"].as_array_mut().unwrap()
        .retain(|tile| tile["kind"] != "sp_per_hour");
    let cards = update["layouts"][0]["devices"]["computer"].as_array_mut().unwrap();
    cards.iter_mut().find(|card| card["kind"] == "sp_per_hour").unwrap()["visible"] = json!(true);
    let returned = send("PUT",&viewer,update.clone()).await;
    assert_eq!(returned.0, StatusCode::OK);
    let mut expected = update["layouts"].clone();
    let cells = expected[0]["grid"]["computer"]["blocks"].as_array_mut().unwrap();
    cells.iter_mut().find(|cell| cell["kind"] == "sp_per_hour").unwrap()["visible"] = json!(true);
    assert_eq!(returned.1["settings"]["layouts"], expected);
    assert_eq!(returned.1["settings"]["layouts"][0]["devices"]["phone"], original_phone);
    assert_ne!(returned.1["settings"]["layouts"][0]["devices"]["computer"], original_computer);
    assert_eq!(send("GET",&owner,Value::Null).await.1["settings"]["revision"],0);
    assert_eq!(send("PUT",&viewer,settings).await.0, StatusCode::CONFLICT);
    app.db(|db| { db.execute("DELETE FROM sroster_friendgrant",[])?; Ok(()) }).await.unwrap();
    let after = send("GET",&viewer,Value::Null).await.1;
    assert_eq!(after["settings"]["overrides"],json!([]));
    let mut invalid = after["settings"].clone();
    invalid["layouts"] = json!([]);
    assert_eq!(send("PUT",&viewer,invalid).await.0, StatusCode::BAD_REQUEST);
    let mut remove = after["settings"].clone();
    remove["layouts"] = json!([]);
    remove["defaults"]["computer"] = Value::Null;
    assert_eq!(send("PUT",&viewer,remove).await.0, StatusCode::OK);
}
