use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::{auth, router, tests::fixture};

#[tokio::test]
async fn tour_progress_merges_completions_and_reset_rejects_old_visits() {
    let (_tmp, app, first) = fixture().await;
    let second = auth::random();
    let owner = auth::random();
    let second_hash = auth::digest(&second);
    let owner_hash = auth::digest(&owner);
    app.db(move |db| {
        for (hash, player) in [(second_hash, 2), (owner_hash, 1)] {
            db.execute(
                "INSERT INTO web_sessions VALUES(?1,?2,'fixture-csrf',unixepoch()+600)",
                rusqlite::params![hash, player],
            )?;
        }
        db.execute_batch("INSERT INTO appearance_preferences(player,revision,character_page,icon_style)
            VALUES(2,5,'simple','color_badge');")?;
        Ok(())
    }).await.unwrap();

    let api = router(app.clone());
    let request = async |method: &str, path: &str, session: Option<&str>, csrf: &str, value: Value| {
        let mut req = Request::builder()
            .method(method).uri(path)
            .header("origin", "http://localhost:8000")
            .header("x-csrf-token", csrf)
            .header("content-type", "application/json");
        if let Some(session) = session {
            req = req.header("cookie", format!("sroster_session={session}"));
        }
        let body = if value.is_null() { Body::empty() } else { Body::from(value.to_string()) };
        let reply = api.clone().oneshot(req.body(body).unwrap()).await.unwrap();
        let status = reply.status();
        let body = to_bytes(reply.into_body(), 65_536).await.unwrap();
        (status, serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null))
    };
    let get = async |session: Option<&str>| {
        request("GET", "/api/preferences/tours", session, "", Value::Null).await
    };
    let complete = async |session: &str, generation, tour: &str| {
        request("POST", "/api/preferences/tours/complete", Some(session), "fixture-csrf",
            json!({"generation":generation,"tour":tour})).await
    };
    let reset = async |session: &str, generation, csrf: &str| {
        request("POST", "/api/preferences/tours/reset", Some(session), csrf,
            json!({"generation":generation})).await
    };

    let initial = json!({"generation":0,"completed":[]});
    assert_eq!(get(None).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(get(Some(&first)).await.1, initial);
    assert_eq!(complete(&first, 0, "unknown").await.0, StatusCode::UNPROCESSABLE_ENTITY);
    let (roster, history) = tokio::join!(complete(&first, 0, "roster"), complete(&second, 0, "history"));
    assert_eq!((roster.0, history.0), (StatusCode::OK, StatusCode::OK));
    let completed = json!({"generation":0,"completed":["roster","history"]});
    assert_eq!(get(Some(&second)).await.1, completed);
    assert_eq!(complete(&first, 0, "history").await.1, completed);
    assert_eq!(get(Some(&owner)).await.1, initial);

    let export = request("GET", "/api/account/export", Some(&first), "", Value::Null).await;
    assert_eq!(export.0, StatusCode::OK);
    assert_eq!(export.1["tour_preferences"], json!([completed]));
    assert_eq!(reset(&second, 0, "invalid").await.0, StatusCode::FORBIDDEN);
    let cleared = json!({"generation":1,"completed":[]});
    assert_eq!(reset(&first, 0, "fixture-csrf").await.1, cleared);
    assert_eq!(reset(&first, 0, "fixture-csrf").await.0, StatusCode::CONFLICT);
    assert_eq!(complete(&second, 0, "notes").await.0, StatusCode::CONFLICT);
    assert_eq!(get(Some(&second)).await.1, cleared);
    let appearance = request("GET", "/api/preferences/appearance", Some(&first), "", Value::Null).await;
    assert_eq!(appearance.1, json!({"revision":5,"character_page":"simple","icon_style":"color_badge","theme":"system"}));
    assert_eq!(complete(&second, 1, "notes").await.1, json!({"generation":1,"completed":["notes"]}));

    app.db(|db| {
        db.execute("INSERT INTO dashboard_pins(player,encoded) VALUES(2,'fixture')", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(complete(&second, 1, "items").await.0, StatusCode::LOCKED);
    assert_eq!(reset(&first, 1, "fixture-csrf").await.0, StatusCode::LOCKED);
}
