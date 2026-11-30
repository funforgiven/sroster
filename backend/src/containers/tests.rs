use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::{auth, router, tests::fixture};

#[tokio::test]
async fn confirmed_job_equipment_is_a_distinct_private_container() {
    let (_temp, app, reader) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let digest = auth::digest(&credential);
    let at = chrono::Utc::now().timestamp() - 10;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let upload = async |at, containers| {
        api.clone().oneshot(Request::post("/v1/containers")
            .header(header::AUTHORIZATION, format!("Bearer {credential}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({"server":"Legion","name":"Blade","at":at,"containers":containers}).to_string()))
            .unwrap()).await.unwrap().status()
    };
    let read = async |path: &str, cookie: &str| {
        let response = api.clone().oneshot(Request::get(path)
            .header(header::COOKIE, format!("sroster_session={cookie}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 32_768).await.unwrap();
        (status, serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null))
    };
    let sample = "/api/characters/1/containers";
    let card = "/api/characters/1/cards/job_equipment/8";

    for invalid in [
        json!({"job_equipment":{"size":9,"items":[]}}),
        json!({"storage":{"size":13,"items":[],"job_slot_observed":true}}),
        json!({"equipment":{"size":8,"items":[],"job_slot_observed":true}}),
        json!({"equipment":{"size":13,"items":[{"slot":8,"name":"Unknown"}],"job_slot_observed":true}}),
    ] {
        assert_eq!(upload(at, invalid).await, StatusCode::BAD_REQUEST);
    }
    assert!(read(sample, &reader).await.1["containers"].get("job_equipment").is_none());
    let suit = json!({"slot":8,"name":"Hunter suit","model":31,"quantity":1,"facts":{"level":20}});
    let armor = json!({"slot":2,"name":"Armor","model":32});
    let cargo = json!({"slot":0,"name":"Job goods","quantity":7});
    assert_eq!(upload(at, json!({
        "equipment":{"size":13,"items":[armor,suit],"job_slot_observed":true},
        "job_pouch":{"size":1,"items":[cargo]}
    })).await, StatusCode::NO_CONTENT);
    assert_eq!(upload(at, json!({"equipment":null})).await, StatusCode::NO_CONTENT);
    let response = read(sample, &reader).await;
    assert_eq!(response.0, StatusCode::OK);
    let containers = &response.1["containers"];
    assert_eq!(containers["equipment"]["contents"], json!({"size":13,"items":[armor]}));
    assert_eq!(containers["job_equipment"]["contents"], json!({"size":9,"items":[suit]}));
    assert_eq!(containers["job_pouch"]["contents"]["items"], json!([cargo]));
    assert!(containers["equipment"]["contents"].get("job_slot_observed").is_none());
    let reading = read(card, &reader).await;
    assert_eq!(reading.0, StatusCode::OK);
    assert_eq!(reading.1["item"]["name"], "Hunter suit");
    assert_eq!(reading.1["can_share"], false);
    assert_eq!(read(card, "").await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(read("/api/characters/1/cards/equipment/8", &reader).await.0, StatusCode::NOT_FOUND);
    for source in ["all", "on_character", "job_equipment"] {
        let results = read(&format!("/api/items?q=hunter&source={source}"), &reader).await;
        assert_eq!(results.0, StatusCode::OK);
        assert_eq!(results.1["places"], 1);
        assert_eq!(results.1["quantity_total"], "1");
        assert_eq!(results.1["items"][0]["source"], "job_equipment");
    }

    for (delta, frame, expected, changed_at) in [
        (1, json!({"size":13,"items":[suit,armor],"job_slot_observed":true}), json!([suit]), at),
        (2, json!({"size":13,"items":[armor],"job_slot_observed":true}), json!([]), at + 2),
        (3, json!({"size":13,"items":[suit,armor]}), Value::Null, at + 3),
    ] {
        app.db(move |db| {
            db.execute("UPDATE sroster_character SET reported_at=?1", [at + delta])?;
            Ok(())
        }).await.unwrap();
        assert_eq!(upload(at + delta, json!({"equipment":frame})).await, StatusCode::NO_CONTENT);
        let result = read(sample, &reader).await.1;
        let job = &result["containers"]["job_equipment"];
        assert_eq!(job["at"], at + delta);
        assert_eq!(job["changed_at"], changed_at);
        assert_eq!(job["contents"]["items"], expected);
    }
    assert_eq!(read(card, &reader).await.0, StatusCode::NOT_FOUND);
    assert_eq!(read("/api/characters/1/cards/equipment/8", &reader).await.0, StatusCode::OK);

    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read(sample, &reader).await.0, StatusCode::NOT_FOUND);
    let results = read("/api/items?q=hunter", &reader).await.1;
    assert_eq!(results["items"], json!([]));
}
