use crate::{auth, router, tests::fixture};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::Request,
};
use serde_json::{Value, json};
use tower::ServiceExt;

async fn player(
    api: &Router,
    session: &str,
    method: &str,
    path: &str,
    data: Value,
) -> (u16, Value) {
    let response = api
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header("cookie", format!("sroster_session={session}"))
                .header("x-csrf-token", "fixture-csrf")
                .header("content-type", "application/json")
                .body(Body::from(data.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status().as_u16();
    let bytes = to_bytes(response.into_body(), 32000).await.unwrap();
    (
        status,
        if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).unwrap()
        },
    )
}

async fn publish(api: &Router, token: &str, path: &str, data: Value) -> u16 {
    api.clone()
        .oneshot(
            Request::post(path)
                .header("authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(Body::from(data.to_string()))
                .unwrap(),
        )
        .await
        .unwrap()
        .status()
        .as_u16()
}

#[tokio::test]
async fn pending_report_reaches_only_the_owners_open_review_and_roster_notice() {
    use futures_util::{SinkExt, StreamExt};
    use std::{collections::BTreeMap, net::SocketAddr, time::Duration};
    use tokio::net::{TcpListener, TcpStream};
    use tokio_tungstenite::{
        MaybeTlsStream, WebSocketStream, connect_async,
        tungstenite::{Message, client::IntoClientRequest},
    };

    type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
    async fn connect(address: SocketAddr, cookie: &str) -> Socket {
        let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
        request.headers_mut().insert("origin", "http://localhost:8000".parse().unwrap());
        request.headers_mut().insert("cookie", format!("sroster_session={cookie}").parse().unwrap());
        let (mut socket, _) = connect_async(request).await.unwrap();
        let initial = socket.next().await.unwrap().unwrap();
        let roster: Value = serde_json::from_str(initial.to_text().unwrap()).unwrap();
        assert_eq!(roster["type"], "roster");
        socket.send(Message::Text(json!({"type":"subscribe","views":[
            {"topic":"admissions"},{"topic":"admission_review_count"}
        ]}).to_string().into())).await.unwrap();
        socket
    }
    async fn snapshots(socket: &mut Socket, count: usize) -> BTreeMap<String, Value> {
        tokio::time::timeout(Duration::from_secs(3), async {
            let mut views = BTreeMap::new();
            while views.len() < count {
                let message = socket.next().await.expect("admission socket closed").unwrap();
                if let Message::Text(text) = message {
                    let frame: Value = serde_json::from_str(text.as_str()).unwrap();
                    if frame["type"] == "view" {
                        let topic = frame["view"]["topic"].as_str().unwrap();
                        assert!(views.insert(topic.to_owned(), frame["data"].clone()).is_none());
                    }
                }
            }
            views
        }).await.unwrap()
    }

    let (_dir, app, friend) = fixture().await;
    let owner = auth::random();
    let credential = format!("sroster_{}", auth::random());
    let other_credential = format!("sroster_{}", auth::random());
    let owner_hash = auth::digest(&owner);
    let publisher_hash = auth::digest(&credential);
    let other_publisher_hash = auth::digest(&other_credential);
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [owner_hash])?;
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [publisher_hash])?;
        db.execute("INSERT INTO sroster_installation(id,name,credential_digest,created_at,owner_id)
            VALUES(2,'Other PC',?1,CURRENT_TIMESTAMP,2)", [other_publisher_hash])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let path = "/api/admissions";
    let review_path = "/api/admissions/review-count";
    let read = async |who: &str, path: &str| {
        let (status, body) = player(&api, who, "GET", path, Value::Null).await;
        assert_eq!(status, 200);
        body
    };
    assert_eq!(player(&api, &owner, "PUT", path, json!({"ask_first":true})).await.0, 204);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut owner_socket = connect(address, &owner).await;
    assert_eq!(snapshots(&mut owner_socket, 2).await["admission_review_count"], json!({"pending":0}));

    let report = json!({"version":1,"name":"Storage","server":"Legion","level":21,
        "at":chrono::Utc::now().timestamp(),"game_account_id":123,"gold":25000});
    let mut changes = app.view_changes.subscribe();
    assert_eq!(publish(&api, &credential, "/v1/report", report.clone()).await, 403);
    assert!(matches!(changes.try_recv(), Ok(crate::live::Change::Admissions(1))));
    assert_eq!(publish(&api, &credential, "/v1/report", report.clone()).await, 403);
    assert!(matches!(changes.try_recv(), Err(tokio::sync::broadcast::error::TryRecvError::Empty)));
    let pending = snapshots(&mut owner_socket, 2).await;
    assert_eq!(pending["admission_review_count"], json!({"pending":1}));
    assert_eq!(pending["admission_review_count"], read(&owner, review_path).await);
    assert_eq!(pending["admissions"], read(&owner, path).await);
    let row = &pending["admissions"]["characters"][0];
    assert_eq!(row["name"], "Storage");
    assert!(row.get("gold").is_none() && row.get("game_account").is_none());
    let mut friend_socket = connect(address, &friend).await;
    let isolated = snapshots(&mut friend_socket, 2).await;
    assert_eq!(isolated["admission_review_count"], json!({"pending":0}));
    assert_eq!(isolated["admissions"], json!({"ask_first":false,"characters":[]}));
    assert_eq!(player(&api, &friend, "PUT", path, json!({"ask_first":true})).await.0, 204);
    assert_eq!(snapshots(&mut friend_socket, 1).await["admissions"], json!({"ask_first":true,"characters":[]}));
    let mut other_report = report.clone();
    other_report["server"] = json!("Other Realm");
    assert_eq!(publish(&api, &other_credential, "/v1/report", other_report).await, 403);
    let other_pending = snapshots(&mut friend_socket, 2).await;
    assert_eq!(other_pending["admission_review_count"], read(&friend, review_path).await);
    assert_eq!(other_pending["admissions"], read(&friend, path).await);
    assert_eq!(other_pending["admissions"]["characters"].as_array().unwrap().len(), 1);
    assert_eq!(other_pending["admissions"]["characters"][0]["server"], "Other Realm");
    assert_eq!(other_pending["admissions"]["characters"][0]["installation"], "Other PC");
    assert_eq!(read(&owner, path).await, pending["admissions"]);
    let other_decision = format!("{path}/{}", other_pending["admissions"]["characters"][0]["id"].as_str().unwrap());
    assert_eq!(player(&api, &owner, "PUT", &other_decision,
        json!({"expected":"pending","action":"approve"})).await.0, 404);

    let decision = format!("{path}/{}", row["id"].as_str().unwrap());
    assert_eq!(player(&api, &owner, "PUT", &decision, json!({"expected":"pending","action":"approve"})).await.0, 204);
    let approved = snapshots(&mut owner_socket, 2).await;
    assert_eq!(approved["admission_review_count"], json!({"pending":0}));
    assert_eq!(approved["admissions"]["characters"][0]["state"], "approved");
    assert_eq!(publish(&api, &credential, "/v1/report", report).await, 204);
    let admitted = snapshots(&mut owner_socket, 2).await;
    assert_eq!(admitted["admissions"]["characters"], json!([]));
    assert_eq!(admitted["admission_review_count"], json!({"pending":0}));

    let mut waiting = connect(address, &owner).await;
    let restored = snapshots(&mut waiting, 2).await;
    assert_eq!(restored["admissions"], json!({"ask_first":true,"characters":[]}));
    assert_eq!(restored["admission_review_count"], json!({"pending":0}));
    assert_eq!(read(&friend, path).await, other_pending["admissions"]);
    assert_eq!(read(&friend, review_path).await, json!({"pending":1}));
    server.abort();
}

#[tokio::test]
async fn only_reviewed_new_characters_reach_the_roster_and_shared_accounts() {
    let (_dir, app, friend) = fixture().await;
    let api = router(app.clone());
    let owner = auth::random();
    let credential = format!("sroster_{}", auth::random());
    let owner_hash = auth::digest(&owner);
    let publisher_hash = auth::digest(&credential);
    app.db(move |db| {
        db.execute(
            "INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)",
            [owner_hash],
        )?;
        db.execute(
            "UPDATE sroster_installation SET credential_digest=?1",
            [publisher_hash],
        )?;
        db.execute_batch(
            "INSERT INTO sroster_gameaccount VALUES(1,'Legion',123,1);
            UPDATE sroster_character SET account_id=1,reported_at=unixepoch()-20 WHERE id=1;
            INSERT INTO sroster_friendgrant(access,account_id,grantee_id) VALUES('play',1,2);",
        )?;
        Ok(())
    })
    .await
    .unwrap();
    let now = chrono::Utc::now().timestamp();
    let report = |name: &str, account: i64| {
        json!({"version":1,"name":name,"server":"Legion","level":21,"at":now,
        "game_account_id":account,"gold":25000,"inventory":[{"slot":13,"name":"Fixture item"}]})
    };
    let path = "/api/admissions";
    let (_, initial) = player(&api, &owner, "GET", path, Value::Null).await;
    assert_eq!(initial, json!({"ask_first":false,"characters":[]}));
    assert_eq!(
        player(&api, &owner, "PUT", path, json!({"ask_first":true}))
            .await
            .0,
        204
    );
    assert_eq!(
        publish(&api, &credential, "/v1/report", report("Blade", 123)).await,
        204
    );
    for _ in 0..2 {
        assert_eq!(
            publish(&api, &credential, "/v1/report", report("Storage", 456)).await,
            403
        );
    }
    let (_, pending) = player(&api, &owner, "GET", path, Value::Null).await;
    assert_eq!(pending["characters"].as_array().unwrap().len(), 1);
    let info = &pending["characters"][0];
    assert_eq!(info["state"], "pending");
    assert!(info.get("gold").is_none() && info.get("game_account").is_none());
    let old = format!("{path}/{}", info["id"].as_str().unwrap());
    let approve = json!({"expected":"pending","action":"approve"});
    assert_eq!(
        player(&api, &friend, "PUT", &old, approve.clone()).await.0,
        404
    );
    assert_eq!(
        player(&api, &friend, "GET", path, Value::Null).await.1["characters"],
        json!([])
    );
    assert_eq!(
        publish(
            &api,
            &credential,
            "/v1/containers",
            json!({"name":"Storage","server":"Legion","at":now,"containers":{"storage":{"size":8,"items":[]}}})
        )
        .await,
        409
    );
    app.db(|db| {
        assert_eq!(
            db.query_row("SELECT count(*) FROM sroster_gameaccount", [], |r| r
                .get::<_, i64>(0))?,
            1
        );
        assert_eq!(
            db.query_row("SELECT count(*) FROM sroster_character", [], |r| r
                .get::<_, i64>(0))?,
            1
        );
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(
        player(&api, &owner, "PUT", &old, approve.clone()).await.0,
        204
    );
    // The approved source changed Silkroad accounts before sending a fresh report.
    assert_eq!(
        publish(&api, &credential, "/v1/report", report("Storage", 123)).await,
        403
    );
    assert_eq!(
        player(&api, &owner, "PUT", &old, approve.clone()).await.0,
        404
    );
    let (_, pending) = player(&api, &owner, "GET", path, Value::Null).await;
    let new = format!(
        "{path}/{}",
        pending["characters"][0]["id"].as_str().unwrap()
    );
    assert_ne!(old, new);
    let (_, roster) = player(&api, &friend, "GET", "/api/party", Value::Null).await;
    assert_eq!(roster["members"].as_array().unwrap().len(), 1);
    assert_eq!(
        player(
            &api,
            &owner,
            "PUT",
            &new,
            json!({"expected":"pending","action":"ignore"})
        )
        .await
        .0,
        204
    );
    assert_eq!(player(&api, &owner, "PUT", &new, approve).await.0, 409);
    assert_eq!(
        player(&api, &owner, "PUT", path, json!({"ask_first":false}))
            .await
            .0,
        204
    );
    assert_eq!(
        publish(&api, &credential, "/v1/report", report("Storage", 123)).await,
        403
    );
    assert_eq!(
        player(
            &api,
            &owner,
            "PUT",
            &new,
            json!({"expected":"ignored","action":"reconsider"})
        )
        .await
        .0,
        204
    );
    assert_eq!(
        player(&api, &owner, "PUT", path, json!({"ask_first":true}))
            .await
            .0,
        204
    );
    assert_eq!(
        publish(&api, &credential, "/v1/report", report("Storage", 123)).await,
        403
    );
    let (_, waiting) = player(&api, &owner, "GET", path, Value::Null).await;
    let current = format!(
        "{path}/{}",
        waiting["characters"][0]["id"].as_str().unwrap()
    );
    assert_eq!(
        player(
            &api,
            &owner,
            "PUT",
            &current,
            json!({"expected":"pending","action":"approve"})
        )
        .await
        .0,
        204
    );
    assert_eq!(
        publish(&api, &credential, "/v1/report", report("Storage", 123)).await,
        204
    );
    let events = json!({"server":"Legion","name":"Storage","at":now,"events":[
        {"id":uuid::Uuid::new_v4(),"at":now-1,"kind":"death"},
        {"id":uuid::Uuid::new_v4(),"at":now,"kind":"drop","label":"New drop"}]});
    assert_eq!(publish(&api, &credential, "/v1/events", events).await, 204);
    app.db(|db| {
        let kinds = db
            .prepare(
                "SELECT kind FROM character_events e JOIN sroster_character c ON e.character=c.id
            WHERE c.name='Storage' AND kind IN ('death','drop')",
            )?
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        assert_eq!(kinds, vec!["drop"]);
        Ok(())
    })
    .await
    .unwrap();
    let (_, roster) = player(&api, &friend, "GET", "/api/party", Value::Null).await;
    assert_eq!(roster["members"].as_array().unwrap().len(), 2);
    assert_eq!(
        player(&api, &owner, "GET", path, Value::Null).await.1["characters"],
        json!([])
    );
}
