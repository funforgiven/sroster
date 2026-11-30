use super::*;
use crate::{router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::Request};
use tower::ServiceExt;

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
    let devices = initial["preset"]["devices"].clone();
    assert_eq!(devices["phone"].as_array().unwrap().len(), CARDS.len());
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
