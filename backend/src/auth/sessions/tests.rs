use crate::{auth, router, tests::fixture};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::Request,
};
use futures_util::StreamExt;
use serde_json::Value;
use std::time::Duration;
use tokio_tungstenite::{connect_async, tungstenite::client::IntoClientRequest};
use tower::ServiceExt;

#[tokio::test]
async fn existing_sessions_survive_the_metadata_upgrade() {
    let (_tmp, old, token) = fixture().await;
    old.db(|db| {
        db.execute_batch(
            "DROP TRIGGER track_new_browser_session; DROP TABLE browser_session_details;",
        )?;
        Ok(())
    })
    .await
    .unwrap();
    let app = crate::db::App::new((*old.path).clone(), old.origin.to_string())
        .await
        .unwrap();
    let api = router(app);
    let (code, reply) = request(&api, "GET", "/api/account/sessions", &token, "").await;
    assert_eq!(code, 200);
    let session = &reply["sessions"][0];
    assert_eq!(session["current"], true);
    assert!(session["started"].is_null());
    assert!(session["last_used"].is_i64());
    assert_eq!(session["device"], "Firefox on Linux");
}

async fn request(
    api: &Router,
    method: &str,
    path: &str,
    session: &str,
    csrf: &str,
) -> (u16, Value) {
    let req = Request::builder()
        .method(method)
        .uri(path)
        .header(
            "user-agent",
            "Mozilla/5.0 (X11; Linux x86_64) Firefox/140.0",
        )
        .header("cookie", format!("sroster_session={session}"))
        .header("x-csrf-token", csrf)
        .body(Body::empty())
        .unwrap();
    let reply = api.clone().oneshot(req).await.unwrap();
    let status = reply.status().as_u16();
    (
        status,
        serde_json::from_slice(&to_bytes(reply.into_body(), 8192).await.unwrap()).unwrap(),
    )
}

#[tokio::test]
async fn ending_browser_sessions_is_scoped_and_closes_an_open_roster() {
    let (_tmp, app, current) = fixture().await;
    let api = router(app.clone());
    let other = auth::random();
    let unrelated = auth::random();
    let hashes = [auth::digest(&other), auth::digest(&unrelated)];
    app.db(move |db| {
        for (hash, player) in hashes.into_iter().zip([2, 1]) {
            db.execute(
                "INSERT INTO web_sessions VALUES(?1,?2,'fixture-csrf',unixepoch()+600)",
                rusqlite::params![hash, player],
            )?;
        }
        Ok(())
    })
    .await
    .unwrap();
    let path = "/api/account/sessions";
    let (code, list) = request(&api, "GET", path, &current, "").await;
    assert_eq!(code, 200);
    let entries = list["sessions"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0]["current"], true);
    assert_eq!(entries[0]["device"], "Firefox on Linux");
    assert!(entries[0]["started"].is_i64() && entries[0]["last_used"].is_i64());
    for entry in entries {
        let id = entry["id"].as_str().unwrap();
        assert_ne!(id, auth::digest(&current));
        assert_ne!(id, auth::digest(&other));
        assert_eq!(entry.as_object().unwrap().len(), 6);
    }
    let own_path = format!("{path}/{}", entries[0]["id"].as_str().unwrap());
    let other_path = format!("{path}/{}", entries[1]["id"].as_str().unwrap());
    assert_eq!(
        request(&api, "DELETE", &own_path, &current, "fixture-csrf")
            .await
            .0,
        409
    );
    assert_eq!(
        request(&api, "DELETE", &other_path, &unrelated, "fixture-csrf")
            .await
            .0,
        404
    );
    assert_eq!(
        request(&api, "DELETE", &other_path, &current, "wrong")
            .await
            .0,
        403
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let live = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, live).await.unwrap() });
    let mut handshake = format!("ws://{address}/api/live")
        .into_client_request()
        .unwrap();
    handshake
        .headers_mut()
        .insert("origin", "http://localhost:8000".parse().unwrap());
    handshake.headers_mut().insert(
        "cookie",
        format!("sroster_session={other}").parse().unwrap(),
    );
    let (mut socket, _) = connect_async(handshake).await.unwrap();
    assert!(socket.next().await.unwrap().unwrap().is_text());
    assert_eq!(
        request(&api, "DELETE", &other_path, &current, "fixture-csrf")
            .await
            .1["signed_out"],
        1
    );
    assert!(
        tokio::time::timeout(Duration::from_secs(3), socket.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap()
            .is_close()
    );
    assert_eq!(request(&api, "GET", path, &other, "").await.0, 401);
    assert_eq!(request(&api, "GET", path, &unrelated, "").await.0, 200);
    app.db(|db| {
        for _ in 0..2 {
            db.execute(
                "INSERT INTO web_sessions VALUES(?1,2,'fixture-csrf',unixepoch()+600)",
                [auth::digest(&auth::random())],
            )?;
        }
        Ok(())
    })
    .await
    .unwrap();
    let all = format!("{path}/others");
    assert_eq!(
        request(&api, "DELETE", &all, &current, "fixture-csrf")
            .await
            .1["signed_out"],
        2
    );
    assert_eq!(
        request(&api, "DELETE", &all, &current, "fixture-csrf")
            .await
            .1["signed_out"],
        0
    );
    assert_eq!(
        request(&api, "GET", path, &current, "").await.1["sessions"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    server.abort();
}
