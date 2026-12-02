use super::*;
use axum::{
    body::{Body, Bytes, to_bytes},
    http::Request as HttpRequest,
};
use resvg::tiny_skia::{Color, Pixmap};
use serde_json::{Value, json};
use tower::ServiceExt;

async fn request(
    app: &App,
    uri: &str,
    session: Option<&str>,
    credential: Option<&str>,
    body: Value,
) -> (StatusCode, Bytes) {
    let mut req = HttpRequest::builder().uri(uri);
    if let Some(session) = session {
        req = req.header("cookie", format!("sroster_session={session}"));
    }
    if let Some(credential) = credential {
        req = req
            .method("POST")
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json");
    }
    let response = crate::router(app.clone())
        .oneshot(req.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    let (parts, body) = response.into_parts();
    (parts.status, to_bytes(body, 8_000_000).await.unwrap())
}

fn image(channel: u8) -> Vec<u8> {
    let mut pixmap = Pixmap::new(4, 4).unwrap();
    pixmap.fill(Color::from_rgba8(channel, 30, 90, 255));
    pixmap.encode_png().unwrap()
}

#[tokio::test]
async fn native_assets_are_requested_on_view_and_cached_for_the_exact_owner_and_build() {
    let (temp, mut app, friend) = crate::tests::fixture().await;
    let path = temp.path().join("assets.db");
    app.native_assets = Some(Assets::open(path.clone()).unwrap().into());
    let token = format!("sroster_{}", auth::random());
    let other = format!("sroster_{}", auth::random());
    let one = auth::digest(&token);
    let two = auth::digest(&other);
    let at = Utc::now().timestamp();
    let build = "a".repeat(64);
    let session = "c".repeat(32);
    let observed_session = session.clone();
    let latest = json!({"level":114,"native_asset_build":build,"region":32769,"x":-24100.0,"y":-100.0,"z":1.0})
        .to_string();
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1",[one])?;
        db.execute("UPDATE sroster_character SET latest=?1,reported_at=?2 WHERE id=1",params![latest,at])?;
        crate::social::bind_report(db, 1, 1, None, None, Some(&observed_session))?;
        db.execute("INSERT INTO sroster_installation(id,name,credential_digest,created_at,owner_id)
                VALUES(2,'Other PC',?1,CURRENT_TIMESTAMP,2)", [two])?;
        db.execute("INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES(2,'Alt','Legion',2,2,CURRENT_TIMESTAMP,?1,?2,'[]')", params![at,latest])?;
        Ok(())
    }).await.unwrap();

    let next = "/v1/native-assets/next";
    let result = "/v1/native-assets/result";
    let icon = "/api/characters/1/item-icons/19?code=ITEM_TEST";
    let map = "/api/characters/1/map/terrain?left=-24191&bottom=-191&right=-24001&top=-1";
    let blade = json!({"server":"Legion","name":"Blade","at":at});
    let alt = json!({"server":"Legion","name":"Alt","at":at});
    let work = async |credential: &str, target: &Value| -> Value {
        let (status, payload) = request(&app, next, None, Some(credential), target.clone()).await;
        assert_eq!(status, StatusCode::OK);
        serde_json::from_slice(&payload).unwrap()
    };
    assert_eq!(work(&token, &blade).await, json!([]));
    assert_eq!(
        request(&app, icon, None, None, Value::Null).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(work(&token, &blade).await, json!([]));
    assert_eq!(
        request(&app, icon, Some(&friend), None, Value::Null)
            .await
            .0,
        StatusCode::ACCEPTED
    );
    assert_eq!(
        request(&app, icon, Some(&friend), None, Value::Null)
            .await
            .0,
        StatusCode::ACCEPTED
    );
    assert_eq!(work(&other, &alt).await, json!([]));
    let jobs = work(&token, &blade).await;
    assert_eq!(jobs.as_array().unwrap().len(), 1);
    assert_eq!(
        jobs[0]["request"],
        json!({"kind":"icon","model":19,"code":"ITEM_TEST","name":null})
    );
    assert_eq!(jobs[0]["build"], build);
    let icon_png = image(10);
    let completion = json!({"server":"Legion","name":"Blade","at":at,"id":jobs[0]["id"],
        "images":[{"band":null,"png":STANDARD.encode(&icon_png)}]});
    let mut stolen = completion.clone();
    stolen["name"] = json!("Alt");
    assert_eq!(
        request(&app, result, None, Some(&other), stolen).await.0,
        StatusCode::CONFLICT
    );
    let mut invalid = completion.clone();
    invalid["images"][0]["png"] = json!("aW52YWxpZA==");
    assert_eq!(
        request(&app, result, None, Some(&token), invalid).await.0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        request(&app, result, None, Some(&token), completion.clone())
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        request(&app, result, None, Some(&token), completion)
            .await
            .0,
        StatusCode::CONFLICT
    );
    assert_eq!(
        request(&app, icon, Some(&friend), None, Value::Null)
            .await
            .1
            .as_ref(),
        icon_png
    );
    assert_eq!(work(&token, &blade).await, json!([]));

    let (_, before) = request(&app, map, Some(&friend), None, Value::Null).await;
    let before: Value = serde_json::from_slice(&before).unwrap();
    assert_eq!(before["pending"], true);
    assert_eq!(before["tiles"], json!([]));
    let jobs = work(&token, &blade).await;
    assert_eq!(jobs.as_array().unwrap().len(), 1);
    assert_eq!(
        jobs[0]["request"],
        json!({"kind":"terrain","cave":32769,"column":129,"row":127})
    );
    let tile_png = image(100);
    let upper_png = image(200);
    let completion = json!({"server":"Legion","name":"Blade","at":at,"id":jobs[0]["id"],"images":[
        {"band":[-5,5],"png":STANDARD.encode(&tile_png)},{"band":[5,15],"png":STANDARD.encode(&upper_png)}]});
    assert_eq!(
        request(&app, result, None, Some(&token), completion)
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    app.native_assets = Some(Assets::open(path).unwrap().into());
    let (_, after) = request(&app, map, Some(&friend), None, Value::Null).await;
    let after: Value = serde_json::from_slice(&after).unwrap();
    assert_eq!(after["pending"], false);
    assert_eq!(after["reusable_heights"], json!([-5.0, 5.0]));
    assert_eq!(
        after["tiles"][0]["bounds"],
        json!({"left":-24192.0,"bottom":-192.0,"right":-24000.0,"top":0.0})
    );
    let tile = format!(
        "/api/characters/1/map/terrain/{}",
        after["tiles"][0]["id"].as_str().unwrap()
    );
    assert_eq!(
        request(&app, &tile, Some(&friend), None, Value::Null)
            .await
            .1
            .as_ref(),
        tile_png
    );
    let moved = json!({"server":"Legion","name":"Blade","at":at,"game_session":session,
        "sequence":1,"teleport":1,"position":{"region":32769,"x":-24100.0,"y":-100.0,"z":7}});
    assert_eq!(
        request(&app, "/v1/telemetry/live", None, Some(&token), moved).await.0,
        StatusCode::NO_CONTENT
    );
    let (_, moved) = request(&app, map, Some(&friend), None, Value::Null).await;
    let moved: Value = serde_json::from_slice(&moved).unwrap();
    assert_eq!(moved["z"], 7.0);
    assert_eq!(moved["reusable_heights"], json!([5.0, 15.0]));
    let upper_tile = format!("/api/characters/1/map/terrain/{}", moved["tiles"][0]["id"].as_str().unwrap());
    assert_ne!(tile, upper_tile);
    assert_eq!(
        request(&app, &tile, Some(&friend), None, Value::Null).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        request(&app, &upper_tile, Some(&friend), None, Value::Null)
            .await
            .1
            .as_ref(),
        upper_png
    );
    let (legacy, _) = tile.rsplit_once('-').unwrap();
    assert_eq!(
        request(&app, legacy, Some(&friend), None, Value::Null).await.1.as_ref(),
        upper_png
    );
    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.native_asset_build',?1) WHERE id=1",["b".repeat(64)])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(
        request(&app, &upper_tile, Some(&friend), None, Value::Null)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        request(&app, icon, Some(&friend), None, Value::Null)
            .await
            .0,
        StatusCode::ACCEPTED
    );
    let jobs = request(&app, next, None, Some(&token), blade.clone())
        .await
        .1;
    let job: Value = serde_json::from_slice(&jobs).unwrap();
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        Ok(())
    })
    .await
    .unwrap();
    let revoked = json!({"server":"Legion","name":"Blade","at":at,"id":job[0]["id"],"images":[]});
    assert_eq!(
        request(&app, result, None, Some(&token), revoked).await.0,
        StatusCode::CONFLICT
    );
    assert_eq!(
        request(&app, icon, Some(&friend), None, Value::Null)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
}
