use super::*;
use crate::{router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use tower::ServiceExt;

async fn request(
    api: &axum::Router,
    token: &str,
    csrf: &str,
    edit: Option<Value>,
) -> (StatusCode, Value) {
    let path = "/api/roster/layouts";
    let request = match edit {
        Some(body) => Request::put(path)
            .header("cookie", format!("sroster_session={token}"))
            .header("x-csrf-token", csrf)
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap(),
        None => Request::get(path)
            .header("cookie", format!("sroster_session={token}"))
            .body(Body::empty())
            .unwrap(),
    };
    let reply = api.clone().oneshot(request).await.unwrap();
    let status = reply.status();
    let body = serde_json::from_slice::<Value>(&to_bytes(reply.into_body(), 65536).await.unwrap())
        .unwrap();
    (status, body)
}

#[tokio::test]
async fn layouts_are_private_and_device_specific_with_an_immutable_preset() {
    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let hash = auth::digest(&owner);
    app.db(move |db| {
        db.execute(
            "INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)",
            [hash],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    let api = router(app);
    let call = async |token: &str, edit| request(&api, token, "fixture-csrf", edit).await;
    let (_, initial) = call(&friend, None).await;
    let preset = initial["preset"].clone();
    let id = Uuid::new_v4();
    let mut layout = preset.clone();
    layout["id"] = json!(id);
    layout["name"] = json!("Field");
    layout["devices"]["phone"][0]["visible"] = json!(false);
    let mut settings = json!({"revision":0,"selected":id,"layouts":[layout]});
    for bad in ["width", "kind"] {
        let mut invalid = settings.clone();
        invalid["layouts"][0]["devices"]["computer"][0][bad] = if bad == "kind" {
            json!("console")
        } else {
            json!(3)
        };
        assert_eq!(call(&friend, Some(invalid)).await.0, 400);
    }
    let (status, saved) = call(&friend, Some(settings.clone())).await;
    assert_eq!(status, 200);
    assert_eq!(saved["preset"], preset);
    assert_eq!(
        saved["settings"]["layouts"][0]["devices"]["computer"][0]["visible"],
        true
    );
    assert_eq!(
        saved["settings"]["layouts"][0]["devices"]["phone"][0]["visible"],
        false
    );
    assert_eq!(call(&friend, Some(settings.clone())).await.0, 409);
    assert_eq!(call(&owner, None).await.1, initial);
    settings["layouts"] = json!([]);
    settings["revision"] = json!(1);
    assert_eq!(call(&friend, Some(settings.clone())).await.0, 400);
    settings["selected"] = Value::Null;
    assert_eq!(call(&friend, Some(settings)).await.0, 200);
    assert_eq!(call(&friend, None).await.1["preset"], preset);
}

#[tokio::test]
async fn grid_placement_settles_collisions_and_preserves_older_clients() {
    let (_tmp, app, session) = fixture().await;
    let api = router(app);
    let call = async |edit| request(&api, &session, "fixture-csrf", edit).await;
    let (_, initial) = call(None).await;
    let id = Uuid::new_v4();
    let mut layout = initial["preset"].clone();
    layout["id"] = json!(id);
    layout["name"] = json!("Custom");
    // First create a layout from a client that predates grid support.
    layout.as_object_mut().unwrap().remove("grid");
    let old = json!({"revision":0,"selected":id,"layouts":[layout]});
    assert_eq!(
        request(&api, &session, "incorrect", Some(old.clone()))
            .await
            .0,
        403
    );
    assert_eq!(request(&api, "", "", None).await.0, 401);
    let (status, created) = call(Some(old)).await;
    assert_eq!(status, 200);
    let mut edit = created["settings"].clone();
    let phone = edit["layouts"][0]["grid"]["phone"].clone();
    let board = &mut edit["layouts"][0]["grid"]["computer"];
    board["mode"] = json!("advanced");
    board["blocks"][0]["y"] = json!(4);
    board["blocks"][0]["width"] = json!(9);
    board["blocks"][0]["height"] = json!(5);
    assert_eq!(call(Some(edit.clone())).await.0, 400);
    edit["placement"] = json!({"layout":id,"device":"computer","kind":"today"});
    let (status, saved) = call(Some(edit.clone())).await;
    assert_eq!(status, 200);
    let grid = &saved["settings"]["layouts"][0]["grid"];
    assert_eq!(grid["phone"], phone);
    let cells = &grid["computer"]["blocks"];
    assert_eq!(
        (cells[0]["x"].as_i64(), cells[0]["y"].as_i64()),
        (Some(0), Some(4))
    );
    assert_eq!(cells[1]["y"], 9);
    assert_eq!(cells[2]["y"], 9);
    assert_eq!(cells[3]["y"], 27);
    assert!(saved["settings"].get("placement").is_none());
    assert_eq!(call(Some(edit)).await.0, 409);
    let mut legacy = saved["settings"].clone();
    legacy["layouts"][0].as_object_mut().unwrap().remove("grid");
    legacy["layouts"][0]["name"] = json!("Old client rename");
    let (status, renamed) = call(Some(legacy)).await;
    assert_eq!(status, 200);
    assert_eq!(renamed["settings"]["layouts"][0]["grid"], *grid);

    let mut limits = renamed["settings"].clone();
    limits["placement"] = json!({"layout":id,"device":"computer","kind":"today"});
    limits["layouts"][0]["grid"]["computer"]["blocks"][0]["height"] = json!(508);
    assert_eq!(call(Some(limits.clone())).await.0, 400);
    limits["layouts"][0]["grid"]["computer"]["blocks"][0]["x"] = json!(65535);
    assert_eq!(call(Some(limits)).await.0, 400);
    assert_eq!(call(None).await.1["settings"], renamed["settings"]);
}

#[tokio::test]
async fn earlier_selections_upgrade_to_two_defaults_without_overwriting_device_choices() {
    let (_tmp, app, session) = fixture().await;
    let computer = Uuid::new_v4();
    let phone = Uuid::new_v4();
    app.db(move |db| {
        let old = json!({"revision":7,"selected":computer,"layouts":[{
            "id":computer,"name":"Raid","devices":Devices::default(),
        }]});
        db.execute("INSERT INTO dashboard_layouts(player,revision,settings) VALUES(2,7,?1)", [old.to_string()])?;
        Ok(())
    }).await.unwrap();
    let api = router(app);
    let call = async |edit| request(&api, &session, "fixture-csrf", edit).await;
    let (_, before) = call(None).await;
    assert_eq!(before["settings"]["defaults"], json!({"computer":computer,"phone":computer}));
    assert_eq!(before["settings"]["live_hidden"], json!({"computer":false,"phone":false}));
    assert_eq!(before["settings"]["revision"], 7);
    let mut edit = before["settings"].clone();
    let mut second = before["preset"].clone();
    second["id"] = json!(phone);
    second["name"] = json!("Travel");
    edit["layouts"].as_array_mut().unwrap().push(second);
    edit["defaults"]["phone"] = json!(phone);
    let (status, independent) = call(Some(edit.clone())).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(independent["settings"]["selected"], json!(computer));
    assert_eq!(independent["settings"]["defaults"], json!({"computer":computer,"phone":phone}));
    assert_eq!(call(Some(edit)).await.0, StatusCode::CONFLICT);

    let mut legacy = independent["settings"].clone();
    legacy.as_object_mut().unwrap().remove("defaults");
    legacy["layouts"][0]["name"] = json!("Raids");
    let (status, renamed) = call(Some(legacy)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(renamed["settings"]["defaults"]["phone"], json!(phone));
    let mut remove = renamed["settings"].clone();
    remove["layouts"].as_array_mut().unwrap().pop();
    assert_eq!(call(Some(remove.clone())).await.0, StatusCode::BAD_REQUEST);
    remove["defaults"]["phone"] = Value::Null;
    let (status, removed) = call(Some(remove)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(removed["settings"]["defaults"],json!({"computer":computer,"phone":null}));
    assert_eq!(call(None).await.1, removed);
}

#[tokio::test]
async fn live_panel_visibility_is_private_and_independent_of_layout_geometry() {
    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let hash = auth::digest(&owner);
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [hash])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let call = async |edit| request(&api, &friend, "fixture-csrf", edit).await;
    let (_, initial) = call(None).await;
    assert_eq!(initial["settings"]["live_hidden"],json!({"computer":false,"phone":false}));
    let id = Uuid::new_v4();
    let mut layout = initial["preset"].clone();
    layout["name"] = json!("Hunt");
    layout["id"] = json!(id);
    layout["grid"]["phone"]["mode"] = json!("advanced");
    let (_, saved) = call(Some(json!({
        "revision":0,"defaults":{"computer":null,"phone":id},"layouts":[layout],
    }))).await;
    let mut mobile = saved["settings"].clone();
    mobile["live_hidden"]["phone"] = json!(true);
    let (status, hidden) = call(Some(mobile.clone())).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(hidden["settings"]["layouts"], saved["settings"]["layouts"]);
    assert_eq!(hidden["settings"]["defaults"], saved["settings"]["defaults"]);
    assert_eq!(hidden["settings"]["live_hidden"],json!({"computer":false,"phone":true}));
    assert_eq!(call(Some(mobile)).await.0, StatusCode::CONFLICT);
    let mut legacy = hidden["settings"].clone();
    legacy.as_object_mut().unwrap().remove("live_hidden");
    let (_, preserved) = call(Some(legacy)).await;
    assert_eq!(preserved["settings"]["live_hidden"],hidden["settings"]["live_hidden"]);
    assert_eq!(request(&api,&owner,"",None).await.1["settings"]["live_hidden"],initial["settings"]["live_hidden"]);
    let mut show = preserved["settings"].clone();
    show["live_hidden"]["phone"] = json!(false);
    let (status, restored) = call(Some(show)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(restored["settings"]["live_hidden"],initial["settings"]["live_hidden"]);
    let mut locked_edit = restored["settings"].clone();
    locked_edit["live_hidden"]["computer"] = json!(true);
    app.db(|db| {
        db.execute("INSERT INTO dashboard_pins(player,encoded) VALUES(2,'fixture')",[])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(call(Some(locked_edit)).await.0, StatusCode::LOCKED);
    assert_eq!(call(None).await.1["settings"],restored["settings"]);
}
