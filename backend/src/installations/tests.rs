use crate::{auth, router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use futures_util::{SinkExt, StreamExt};
use rusqlite::params;
use serde_json::{Value, json};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{Message, client::IntoClientRequest},
};
use tower::ServiceExt;

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

async fn next_installations(socket: &mut Socket) -> Value {
    tokio::time::timeout(Duration::from_secs(3), async {
        while let Some(message) = socket.next().await {
            let Message::Text(text) = message.unwrap() else { continue };
            let frame: Value = serde_json::from_str(text.as_str()).unwrap();
            if frame["view"]["topic"] == "installations" {
                return frame["data"]["installations"].clone();
            }
        }
        panic!("Installation subscription closed");
    }).await.unwrap()
}

#[tokio::test]
async fn installation_metadata_streams_across_owner_sessions_without_credentials() {
    let (_tmp, app, friend) = fixture().await;
    let writer = auth::random();
    let observer = auth::random();
    let sessions = [auth::digest(&writer), auth::digest(&observer)];
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600),
                    (?2,1,'observer-csrf',unixepoch()+600)", sessions)?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let subscribe = async |session: &str| {
        let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
        request.headers_mut().insert("origin", app.origin.parse().unwrap());
        request.headers_mut().insert("cookie", format!("sroster_session={session}").parse().unwrap());
        let (mut socket, _) = connect_async(request).await.unwrap();
        socket.next().await.unwrap().unwrap();
        socket.send(Message::Text(r#"{"type":"subscribe","views":[{"topic":"installations"}]}"#.into())).await.unwrap();
        socket
    };
    let mut open = subscribe(&observer).await;
    let mut shared = subscribe(&friend).await;
    let first = next_installations(&mut open).await;
    assert_eq!(first.as_array().unwrap().len(), 1);
    assert_eq!(next_installations(&mut shared).await, json!([]));

    let call = async |method: &str, path: &str, payload: Option<Value>| {
        let response = api.clone().oneshot(Request::builder().method(method).uri(path)
            .header("cookie", format!("sroster_session={writer}"))
            .header("x-csrf-token", "fixture-csrf").header("content-type", "application/json")
            .body(payload.map_or_else(Body::empty, |value| Body::from(value.to_string()))).unwrap()).await.unwrap();
        let status = response.status().as_u16();
        let bytes = to_bytes(response.into_body(), 16_384).await.unwrap();
        (status, if bytes.is_empty() { Value::Null } else { serde_json::from_slice(&bytes).unwrap() })
    };
    let (status, issued) = call("POST", "/api/installations", Some(json!({"name":"Test PC"}))).await;
    assert_eq!(status, 201);
    let id = issued["id"].as_i64().unwrap();
    let original = issued["token"].as_str().unwrap();
    let added = next_installations(&mut open).await;
    assert_eq!(added[1]["id"], id);
    assert_eq!(added[1]["status"], "awaiting_report");
    assert!(!added.to_string().contains(original));
    assert_eq!(added, call("GET", "/api/installations", None).await.1["installations"]);
    let send = async |credential: &str, at: i64| {
        api.clone().oneshot(Request::post("/v1/report")
            .header("authorization", format!("Bearer {credential}")).header("content-type", "application/json")
            .body(Body::from(json!({"version":1,"server":"Legion","name":"Test Blade","at":at,"level":100}).to_string()))
            .unwrap()).await.unwrap().status()
    };
    let at = chrono::Utc::now().timestamp() - 10;
    assert_eq!(send(original, at).await, 204);
    let reported = next_installations(&mut open).await;
    assert_eq!(reported[1]["status"], "reporting");
    assert!(reported[1]["last_report_at"].is_number());

    let rotation = format!("/api/installations/{id}/rotation");
    let (status, pending) = call("POST", &rotation, None).await;
    assert_eq!(status, 201);
    let staged = next_installations(&mut open).await;
    let pending_token = pending["token"].as_str().unwrap();
    assert_eq!(staged[1]["rotation_id"], pending["rotation_id"]);
    assert_eq!(staged[1]["rotation_expires"], pending["expires"]);
    assert!(staged[1]["rotation_id"].is_string());
    assert!(!staged.to_string().contains(pending_token));
    assert!(!staged.to_string().contains(auth::digest(pending_token).as_str()));
    let pending_id = pending["rotation_id"].as_str().unwrap();
    let cancel_pending = format!("{rotation}?rotation_id={pending_id}");
    assert_eq!(call("DELETE", &cancel_pending, None).await.0, 204);
    let cancelled = next_installations(&mut open).await;
    assert!(cancelled[1]["rotation_id"].is_null());
    assert!(cancelled[1]["rotation_expires"].is_null());
    assert_eq!(send(pending_token, at + 1).await, 401);

    let (status, next) = call("POST", &rotation, None).await;
    assert_eq!(status, 201);
    assert_ne!(next["rotation_id"], pending["rotation_id"]);
    assert_eq!(next_installations(&mut open).await[1]["rotation_id"], next["rotation_id"]);
    assert_eq!(call("DELETE", &cancel_pending, None).await.0, 409);
    let replacement = next["token"].as_str().unwrap();
    assert_eq!(send(replacement, at + 1).await, 204);
    let activated = next_installations(&mut open).await;
    assert!(activated[1]["rotated_at"].is_number());
    assert!(activated[1]["rotation_id"].is_null());
    assert!(!activated.to_string().contains(replacement));
    assert_eq!(send(original, at + 2).await, 401);

    assert_eq!(call("POST", &format!("/api/installations/{id}/revoke"), None).await.0, 204);
    let revoked = next_installations(&mut open).await;
    assert_eq!(revoked[1]["status"], "revoked");
    assert_eq!(revoked[0], first[0]);
    assert_eq!(revoked, call("GET", "/api/installations", None).await.1["installations"]);
    assert_eq!(send(replacement, at + 2).await, 401);
    let separate = api.clone().oneshot(Request::post("/api/installations")
        .header("cookie", format!("sroster_session={friend}"))
        .header("x-csrf-token", "fixture-csrf").header("content-type", "application/json")
        .body(Body::from(r#"{"name":"Friend PC"}"#)).unwrap()).await.unwrap();
    assert_eq!(separate.status(), 201);
    let friend_installations = next_installations(&mut shared).await;
    assert_eq!(friend_installations.as_array().unwrap().len(), 1);
    assert_eq!(friend_installations[0]["name"], "Friend PC");
    server.abort();
}

#[tokio::test]
async fn installation_snapshots_distinguish_overdue_reports_and_equal_rotation_deadlines() {
    let (_tmp, app, _) = fixture().await;
    app.db(|db| {
        db.execute_batch("INSERT INTO sroster_installation(id,name,credential_digest,created_at,owner_id)
            VALUES(2,'Other','other',CURRENT_TIMESTAMP,1);
            INSERT INTO installation_reports(installation,last_report_at) VALUES(1,100);
            INSERT INTO installation_rotations(installation,pending_digest,expires)
            VALUES(1,'first-digest',300),(2,'second-digest',300);")?;
        let projected = super::snapshot(db, 1, 190)?;
        assert_eq!(projected["installations"][0]["status"], "reporting");
        assert_eq!(projected["installations"][0]["rotation_expires"], 300);
        assert_eq!(projected["installations"][1]["rotation_expires"], 300);
        assert_ne!(projected["installations"][0]["rotation_id"], projected["installations"][1]["rotation_id"]);
        assert!(!super::snapshot_due(&projected, 190));
        assert!(super::snapshot_due(&projected, 191));
        let stale = super::snapshot(db, 1, 191)?;
        assert_eq!(stale["installations"][0]["status"], "stale");
        assert!(!super::snapshot_due(&stale, 299));
        assert!(super::snapshot_due(&stale, 300));
        let expired = super::snapshot(db, 1, 300)?;
        assert!(expired["installations"][0]["rotation_id"].is_null());
        assert!(expired["installations"][0]["rotation_expires"].is_null());
        assert!(!super::snapshot_due(&expired, 300));
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn installation_status_follows_accepted_reports_and_survives_a_character_move() {
    use crate::{db::App, telemetry::{Report, save}};
    let (_temp, prior, friend) = fixture().await;
    let now = chrono::Utc::now().timestamp();
    let old_at = now - 180;
    let owner = auth::random();
    let session = auth::digest(&owner);
    prior.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [session])?;
        db.execute("INSERT INTO sroster_installation (id,name,credential_digest,owner_id,created_at)
            VALUES(2,'New PC','new-pc',1,CURRENT_TIMESTAMP)", [])?;
        db.execute("UPDATE sroster_character SET reported_at=?1,received_at=datetime(?1,'unixepoch')", [old_at])?;
        db.execute_batch("DROP TABLE installation_reports; PRAGMA user_version=111;")?;
        Ok(())
    }).await.unwrap();
    let app = App::new(prior.path.as_ref().clone(), prior.origin.to_string()).await.unwrap();
    let api = router(app.clone());
    let list = async |session: &str| {
        let response = api.clone().oneshot(Request::get("/api/installations")
            .header("cookie", format!("sroster_session={session}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap()
    };
    assert_eq!(list(&friend).await["installations"], json!([]));
    let before = list(&owner).await;
    assert_eq!(before["installations"][0]["status"], "stale");
    assert_eq!(before["installations"][0]["last_report_at"], old_at);
    assert_eq!(before["installations"][1]["status"], "awaiting_report");
    assert!(before["installations"][1]["last_report_at"].is_null());

    app.db(move |db| {
        let report = |at| Report { version: 1, at, name: "Blade".into(), server: "Legion".into(),
            level: 114, game_account_id: None, measurements: serde_json::Map::new() };
        let new_digest = "new-pc".to_owned();
        assert!(save(db, new_digest.clone(), report(now - 9), now - 7)?);
        assert!(!save(db, new_digest.clone(), report(now - 9), now - 6)?);
        assert_eq!(save(db, new_digest, report(now - 10), now - 5).unwrap_err().0, 409);
        assert_eq!(db.query_row("SELECT installation_id FROM sroster_character WHERE id=1", [], |r| r.get::<_, i64>(0))?, 2);
        Ok(())
    }).await.unwrap();
    let reported = list(&owner).await;
    assert_eq!(reported["installations"][0]["last_report_at"], old_at);
    assert_eq!(reported["installations"][1]["status"], "reporting");
    assert_eq!(reported["installations"][1]["last_report_at"], now - 7);
    assert!(reported["now"].as_i64().unwrap() >= now - 7);

    let revoke = api.clone().oneshot(Request::post("/api/installations/2/revoke")
        .header("cookie", format!("sroster_session={owner}"))
        .header("x-csrf-token", "fixture-csrf")
        .body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(revoke.status(), 204);
    let after = list(&owner).await;
    assert_eq!(after["installations"][1]["status"], "revoked");
    assert_eq!(after["installations"][1]["last_report_at"], now - 7);
}

#[tokio::test]
async fn replacement_activates_on_fresh_data_and_preserves_other_installations() {
    let (_temp, app, friend) = fixture().await;
    let api = router(app.clone());
    let owner = auth::random();
    let primary = format!("sroster_{}", auth::random());
    let secondary = format!("sroster_{}", auth::random());
    let (session, old, other) = (
        auth::digest(&owner),
        auth::digest(&primary),
        auth::digest(&secondary),
    );
    let now = chrono::Utc::now().timestamp();
    app.db(move|db|{
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)",[session])?;
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1",[old])?;
        db.execute("UPDATE sroster_character SET reported_at=?1",[now-30])?;
        db.execute("INSERT INTO sroster_installation(name,credential_digest,owner_id,created_at) VALUES('other',?1,1,CURRENT_TIMESTAMP)",[other])?;
        Ok(())
    }).await.unwrap();
    let change = |session: &str, method: &str, path: &str| {
        Request::builder()
            .method(method)
            .uri(path)
            .header("cookie", format!("sroster_session={session}"))
            .header("x-csrf-token", "fixture-csrf")
            .body(Body::empty())
            .unwrap()
    };
    let send = |token: &str, at: i64, name: &str| {
        Request::post("/v1/report")
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(Body::from(
                json!({"version":1,"at":at,"level":114,"server":"Legion","name":name}).to_string(),
            ))
            .unwrap()
    };
    let path = "/api/installations/1/rotation";
    assert_eq!(
        api.clone()
            .oneshot(change(&friend, "POST", path))
            .await
            .unwrap()
            .status(),
        404
    );
    let stage = || async {
        let reply = api
            .clone()
            .oneshot(change(&owner, "POST", path))
            .await
            .unwrap();
        assert_eq!(reply.status(), 201);
        let body: Value =
            serde_json::from_slice(&to_bytes(reply.into_body(), 1024).await.unwrap()).unwrap();
        body["token"].as_str().unwrap().to_owned()
    };
    let discarded = stage().await;
    assert_eq!(
        api.clone()
            .oneshot(change(&owner, "POST", path))
            .await
            .unwrap()
            .status(),
        409
    );
    assert_eq!(
        api.clone()
            .oneshot(change(&owner, "DELETE", path))
            .await
            .unwrap()
            .status(),
        204
    );
    assert_eq!(
        api.clone()
            .oneshot(send(&discarded, now, "Blade"))
            .await
            .unwrap()
            .status(),
        401
    );
    let expired = stage().await;
    app.db(|db| {
        db.execute("UPDATE installation_rotations SET expires=unixepoch()", [])?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(
        api.clone()
            .oneshot(send(&expired, now, "Blade"))
            .await
            .unwrap()
            .status(),
        401
    );
    let replacement = stage().await;
    assert_eq!(
        api.clone()
            .oneshot(send(&replacement, now - 31, "Blade"))
            .await
            .unwrap()
            .status(),
        409
    );
    let same_timestamp = api.clone().oneshot(send(&replacement, now - 30, "Blade")).await.unwrap();
    assert_eq!(same_timestamp.status(), 409);
    let body: Value = serde_json::from_slice(&to_bytes(same_timestamp.into_body(), 1024).await.unwrap()).unwrap();
    assert_eq!(body["error"], "A newer report is required to activate the replacement credential.");
    assert_eq!(
        api.clone()
            .oneshot(send(&primary, now - 10, "Blade"))
            .await
            .unwrap()
            .status(),
        204
    );
    assert_eq!(
        api.clone()
            .oneshot(send(&replacement, now, "Blade"))
            .await
            .unwrap()
            .status(),
        204
    );
    assert_eq!(
        api.clone()
            .oneshot(send(&primary, now + 1, "Blade"))
            .await
            .unwrap()
            .status(),
        401
    );
    assert_eq!(
        api.clone()
            .oneshot(send(&secondary, now, "Other"))
            .await
            .unwrap()
            .status(),
        204
    );
    let later = stage().await;
    assert_eq!(
        api.clone()
            .oneshot(change(&owner, "POST", "/api/installations/1/revoke"))
            .await
            .unwrap()
            .status(),
        204
    );
    for key in [&later, &replacement] {
        assert_eq!(
            api.clone()
                .oneshot(send(key, now + 1, "Blade"))
                .await
                .unwrap()
                .status(),
            401
        );
    }
    app.db(|db| {
        assert_eq!(
            db.query_row(
                "SELECT installation_id FROM sroster_character WHERE name=?1",
                params!["Blade"],
                |r| r.get::<_, i64>(0)
            )?,
            1
        );
        Ok(())
    })
    .await
    .unwrap();
}
