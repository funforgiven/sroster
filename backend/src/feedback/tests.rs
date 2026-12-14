use super::*;
use crate::{router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::Request};
use serde_json::{Value, json};
use tower::ServiceExt;

#[tokio::test]
async fn receipts_are_idempotent_and_only_unlocked_reviewers_see_feedback() {
    let (_tmp, mut app, author) = fixture().await;
    let reviewer = auth::random();
    let hash = auth::digest(&reviewer);
    app.feedback.reviewers = Arc::new(HashSet::from(["owner".into(), "friend".into()]));
    app.db(move |db| {
        db.execute("UPDATE sroster_player SET issuer=?1 WHERE id=1", [auth::issuer()])?;
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [hash])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let post = async |value: Value, token: Option<&str>, csrf: &str| {
        let mut request = Request::post("/api/feedback").header("content-type", "application/json")
            .header("x-csrf-token", csrf);
        if let Some(token) = token { request = request.header("cookie", format!("sroster_session={token}")); }
        api.clone().oneshot(request.body(Body::from(value.to_string())).unwrap()).await.unwrap()
    };
    let get = async |path: &str, token: &str| {
        api.clone().oneshot(Request::get(path).header("cookie", format!("sroster_session={token}"))
            .body(Body::empty()).unwrap()).await.unwrap()
    };
    let read = async |response: axum::response::Response| -> Value {
        serde_json::from_slice(&to_bytes(response.into_body(), 16384).await.unwrap()).unwrap()
    };

    let sample = json!({"request_id":Uuid::new_v4(),"category":"idea","page":"  /notes ",
        "message":"  Add a second option.\r\nThis would help.  ", "contact":"discord-handle"});
    assert_eq!(post(sample.clone(), None, "fixture-csrf").await.status(), 401);
    assert_eq!(post(sample.clone(), Some(&author), "wrong").await.status(), 403);
    let mut extras = sample.clone();
    extras["email"] = json!("unasked-for@example.test");
    assert_eq!(post(extras, Some(&author), "fixture-csrf").await.status(), 422);
    let mut short = sample.clone();
    short["message"] = json!(" too short ");
    assert_eq!(post(short, Some(&author), "fixture-csrf").await.status(), 400);
    let response = post(sample.clone(), Some(&author), "fixture-csrf").await;
    assert_eq!(response.status(), 201);
    let receipt = read(response).await;
    let id = receipt["id"].as_str().unwrap();
    let response = post(sample.clone(), Some(&author), "fixture-csrf").await;
    assert_eq!(response.status(), 200);
    assert_eq!(read(response).await, receipt);
    let mut changed = sample.clone();
    changed["message"] = json!("A different message under the same request ID.");
    assert_eq!(post(changed, Some(&author), "fixture-csrf").await.status(), 409);
    let mut separate = sample.clone();
    separate["request_id"] = json!(Uuid::new_v4());
    assert_eq!(post(separate, Some(&author), "fixture-csrf").await.status(), 429);

    let inbox = "/api/feedback/review";
    let entry = format!("{inbox}/{id}");
    assert_eq!(read(get("/api/feedback/info", &author).await).await["can_review"], false);
    assert_eq!(get(inbox, &author).await.status(), 404);
    assert_eq!(get(&entry, &author).await.status(), 404);
    let reviewed = read(get(&entry, &reviewer).await).await;
    assert_eq!(reviewed["message"], "Add a second option.\nThis would help.");
    assert_eq!(reviewed["page"], "/notes");
    assert_eq!(reviewed["contact"], "discord-handle");
    assert_eq!(reviewed["relay_state"], "not_configured");
    assert!(reviewed.get("author").is_none());
    assert!(reviewed.get("email").is_none());
    assert_eq!(read(get(inbox, &reviewer).await).await["entries"], json!([reviewed]));

    app.db(|db| {
        db.execute("INSERT INTO dashboard_pins(player,encoded) VALUES(1,'fixture')", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(get(&entry, &reviewer).await.status(), 423);
    assert_eq!(post(sample, Some(&reviewer), "fixture-csrf").await.status(), 423);
}
