use super::{auth, db::App, router};
use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use futures_util::StreamExt;
use rusqlite::params;
use serde_json::Value;
use std::time::Duration;
use tokio_tungstenite::{connect_async, tungstenite::client::IntoClientRequest};
use tower::ServiceExt;

async fn fixture() -> (tempfile::TempDir, App, String) {
    let temp = tempfile::tempdir().unwrap();
    let app = App::new(temp.path().join("test.db"), "http://localhost:8000".into())
        .await
        .unwrap();
    let token = auth::random();
    let hash = auth::digest(&token);
    app.db(move|db|{
        db.execute_batch("INSERT INTO sroster_player(id,issuer,subject,display_name,friend_code) VALUES
            (1,'issuer','owner','Owner','1111'),(2,'issuer','friend','Friend','2222');
            INSERT INTO sroster_installation(id,name,credential_digest,created_at,owner_id)
            VALUES(1,'PC','test',CURRENT_TIMESTAMP,1);
            INSERT INTO sroster_character (id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES(1,'Blade','Legion',1,1,CURRENT_TIMESTAMP,unixepoch(),'{\"level\":114}','[]');
            INSERT INTO sroster_friendgrant(access,character_id,grantee_id) VALUES ('read',1,2);")?;
        db.execute("INSERT INTO web_sessions VALUES(?1,2,'fixture-csrf',unixepoch()+600)",[hash])?;
        Ok(())
    }).await.unwrap();
    (temp, app, token)
}

#[tokio::test]
async fn protected_http_routes_and_csrf() {
    let (_tmp, app, token) = fixture().await;
    let request = |path: &str, cookie: bool| {
        let mut req = Request::builder().uri(path);
        if cookie {
            req = req.header("cookie", format!("sroster_session={token}"));
        }
        req.body(Body::empty()).unwrap()
    };
    let service = router(app.clone());
    assert_eq!(
        service
            .clone()
            .oneshot(request("/api/party", false))
            .await
            .unwrap()
            .status(),
        401
    );
    let response = service
        .clone()
        .oneshot(request("/api/characters/1", true))
        .await
        .unwrap();
    let json: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
    assert_eq!(json["character"]["name"], "Blade");
    assert_eq!(json["access"], "read");
    let logout = |csrf: &str, origin: &str| {
        Request::post("/auth/logout")
            .header("cookie", format!("sroster_session={token}"))
            .header("x-csrf-token", csrf)
            .header("origin", origin)
            .body(Body::empty())
            .unwrap()
    };
    assert_eq!(
        service
            .clone()
            .oneshot(logout("bad", "http://localhost:8000"))
            .await
            .unwrap()
            .status(),
        403
    );
    assert_eq!(
        service
            .clone()
            .oneshot(logout("fixture-csrf", "https://other.example"))
            .await
            .unwrap()
            .status(),
        403
    );
    assert_eq!(
        service
            .clone()
            .oneshot(logout("fixture-csrf", "http://localhost:8000"))
            .await
            .unwrap()
            .status(),
        204
    );
    assert_eq!(
        service
            .oneshot(request("/api/party", true))
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn open_socket_rechecks_grants_and_sessions() {
    let (_tmp, app, token) = fixture().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let serve_app = app.clone();
    let server =
        tokio::spawn(async move { axum::serve(listener, router(serve_app)).await.unwrap() });
    let request = |origin: &str| {
        let mut req = format!("ws://{addr}/api/live")
            .into_client_request()
            .unwrap();
        req.headers_mut().insert("origin", origin.parse().unwrap());
        req.headers_mut().insert(
            "cookie",
            format!("sroster_session={token}").parse().unwrap(),
        );
        req
    };
    assert!(
        connect_async(request("https://other.example"))
            .await
            .is_err()
    );
    let (mut socket, _) = connect_async(request("http://localhost:8000"))
        .await
        .unwrap();
    let first = socket.next().await.unwrap().unwrap();
    let first: Value = serde_json::from_str(first.to_text().unwrap()).unwrap();
    assert_eq!(first["data"]["members"][0]["name"], "Blade");
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        Ok(())
    })
    .await
    .unwrap();
    app.notify();
    let revoked = tokio::time::timeout(Duration::from_secs(2), socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let revoked: Value = serde_json::from_str(revoked.to_text().unwrap()).unwrap();
    assert_eq!(revoked["data"]["members"].as_array().unwrap().len(), 0);
    app.db(|db| {
        db.execute("DELETE FROM web_sessions", params![])?;
        Ok(())
    })
    .await
    .unwrap();
    app.notify();
    assert!(
        tokio::time::timeout(Duration::from_secs(2), socket.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap()
            .is_close()
    );
    server.abort();
}
