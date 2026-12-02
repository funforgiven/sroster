use crate::{router, tests::fixture};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::Request,
};
use serde_json::{Value, json};
use tower::ServiceExt;

async fn grants(router: &Router, token: &str) -> Vec<Value> {
    let response = router
        .clone()
        .oneshot(
            Request::get("/api/grants/received")
                .header("cookie", format!("sroster_session={token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let body: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap();
    body["grants"].as_array().unwrap().clone()
}

#[tokio::test]
async fn open_sharing_lists_follow_empty_grants_inheritance_expiry_and_renames() {
    use crate::auth;
    use futures_util::{SinkExt, StreamExt};
    use std::{net::SocketAddr, time::Duration};
    use tokio::net::{TcpListener, TcpStream};
    use tokio_tungstenite::{
        MaybeTlsStream, WebSocketStream, connect_async,
        tungstenite::{Message, client::IntoClientRequest},
    };

    type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
    async fn connect(address: SocketAddr, token: &str, topic: &str) -> Socket {
        let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
        request.headers_mut().insert("origin", "http://localhost:8000".parse().unwrap());
        request.headers_mut().insert("cookie", format!("sroster_session={token}").parse().unwrap());
        let (mut socket, _) = connect_async(request).await.unwrap();
        let initial = socket.next().await.unwrap().unwrap();
        let roster: Value = serde_json::from_str(initial.to_text().unwrap()).unwrap();
        assert!(roster["view_topics"].as_array().unwrap().contains(&json!(topic)));
        let body = json!({"type":"subscribe","views":[{"topic":topic}]});
        socket.send(Message::Text(body.to_string().into())).await.unwrap();
        socket
    }
    async fn view(socket: &mut Socket, topic: &str) -> Value {
        tokio::time::timeout(Duration::from_secs(7), async {
            while let Some(message) = socket.next().await {
                if let Message::Text(text) = message.unwrap() {
                    let frame: Value = serde_json::from_str(text.as_str()).unwrap();
                    if frame["type"] == "view" {
                        assert_eq!(frame["view"]["topic"], topic);
                        return frame["data"].clone();
                    }
                }
            }
            panic!("sharing subscription closed");
        }).await.unwrap()
    }

    let (_temp, app, friend) = fixture().await;
    let owner = auth::random();
    let stranger = auth::random();
    let credential = format!("sroster_{}", auth::random());
    let code = uuid::Uuid::new_v4().simple().to_string();
    let native_code = code.clone();
    let owner_digest = auth::digest(&owner);
    let stranger_digest = auth::digest(&stranger);
    let installation_digest = auth::digest(&credential);
    app.db(move |db| {
        db.execute_batch("INSERT INTO sroster_player VALUES(3,'issuer','third','Stranger','third-code');
            INSERT INTO sroster_gameaccount VALUES(1,'Legion',101,1),(2,'Legion',102,1);
            UPDATE sroster_character SET account_id=1 WHERE id=1;")?;
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600),
            (?2,3,'fixture-csrf',unixepoch()+600)", rusqlite::params![owner_digest, stranger_digest])?;
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [installation_digest])?;
        db.execute("UPDATE sroster_player SET friend_code=?1 WHERE id=2", [native_code])?;
        Ok(())
    }).await.unwrap();

    let api = router(app.clone());
    let call = async |token: &str, method: &str, path: &str, data: Value| {
        api.clone().oneshot(Request::builder().method(method).uri(path)
            .header("cookie", format!("sroster_session={token}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(data.to_string())).unwrap()).await.unwrap()
    };
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let given = "grants_given";
    let received = "grants_received";
    let mut owner_socket = connect(address, &owner, given).await;
    let mut friend_socket = connect(address, &friend, received).await;
    assert_eq!(view(&mut owner_socket, given).await["grants"].as_array().unwrap().len(), 1);
    assert_eq!(view(&mut friend_socket, received).await["grants"].as_array().unwrap().len(), 1);

    let create = json!({"scope":"account","access":"read","friend_code":code,"targets":[1,2]});
    assert_eq!(call(&owner, "POST", "/api/grants", create).await.status(), 204);
    let outgoing = view(&mut owner_socket, given).await;
    let incoming = view(&mut friend_socket, received).await;
    assert_eq!(outgoing["grants"].as_array().unwrap().len(), 3);
    let given_read = call(&owner, "GET", "/api/grants", Value::Null).await;
    assert_eq!(given_read.status(), 200);
    assert_eq!(outgoing, serde_json::from_slice::<Value>(&to_bytes(given_read.into_body(), 8192).await.unwrap()).unwrap());
    assert_eq!(incoming["grants"], json!(grants(&api, &friend).await));
    assert!(grants(&api, &stranger).await.is_empty());
    let empty_grant = outgoing["grants"][2]["id"].as_i64().unwrap();
    assert_eq!(incoming["grants"][2]["id"], empty_grant);
    assert_eq!(incoming["grants"][2]["characters"], json!([]));

    let nickname = json!({"nickname":"Guild lead","expected":""});
    assert_eq!(call(&owner, "PUT", "/api/account/profile", nickname).await.status(), 200);
    assert_eq!(view(&mut friend_socket, received).await["grants"][1]["owner"], "Guild lead");
    let nickname = json!({"nickname":"Trusted friend","expected":""});
    assert_eq!(call(&friend, "PUT", "/api/account/profile", nickname).await.status(), 200);
    assert_eq!(view(&mut owner_socket, given).await["grants"][1]["recipient"], "Trusted friend");

    let report = json!({"version":1,"level":15,"at":chrono::Utc::now().timestamp(),
        "name":"Future","server":"Legion","game_account_id":102});
    let published = api.clone().oneshot(Request::post("/v1/report")
        .header("authorization", format!("Bearer {credential}"))
        .header("content-type", "application/json")
        .body(Body::from(report.to_string())).unwrap()).await.unwrap();
    assert_eq!(published.status(), 204);
    assert_eq!(view(&mut owner_socket, given).await["accounts"][1]["characters"], json!(["Future"]));
    assert_eq!(view(&mut friend_socket, received).await["grants"][2]["characters"][0]["name"], "Future");

    let revoke = format!("/api/grants/{empty_grant}/revoke");
    assert_eq!(call(&friend, "POST", &revoke, json!({})).await.status(), 404);
    assert_eq!(call(&owner, "POST", &revoke, json!({})).await.status(), 204);
    assert_eq!(view(&mut owner_socket, given).await["grants"].as_array().unwrap().len(), 2);
    assert_eq!(view(&mut friend_socket, received).await["grants"].as_array().unwrap().len(), 2);

    let timed = json!({"scope":"account","access":"read","friend_code":code,"targets":[1],"duration_seconds":3});
    assert_eq!(call(&owner, "POST", "/api/grants", timed).await.status(), 204);
    let deadline = view(&mut owner_socket, given).await["grants"][1]["expires_at"].as_i64().unwrap();
    assert_eq!(view(&mut friend_socket, received).await["grants"][1]["expires_at"], deadline);
    assert_eq!(view(&mut owner_socket, given).await["grants"][1]["expired"], true);
    let remaining = view(&mut friend_socket, received).await;
    assert_eq!(remaining["grants"].as_array().unwrap().len(), 1);
    assert_eq!(remaining["grants"][0]["scope"], "character");
    let roster = call(&friend, "GET", "/api/party", Value::Null).await;
    let roster: Value = serde_json::from_slice(&to_bytes(roster.into_body(), 8192).await.unwrap()).unwrap();
    assert_eq!(roster["members"][0]["name"], "Blade");
    assert_eq!(remaining["grants"], json!(grants(&api, &friend).await));
    server.abort();
}

#[tokio::test]
async fn recipients_see_each_active_scope_with_its_current_characters() {
    let (_temp, app, friend) = fixture().await;
    let api = router(app.clone());
    app.db(|db|{
        db.execute_batch("INSERT INTO player_nicknames VALUES(1,'Shared name');
            INSERT INTO sroster_gameaccount VALUES(1,'Legion',10001,1),(2,'Other',10002,1);
            UPDATE sroster_character SET account_id=1 WHERE id=1;
            INSERT INTO sroster_friendgrant(access,grantee_id,account_id) VALUES('play',2,1),('read',2,2);")?;
        Ok(())
    }).await.unwrap();
    let first = grants(&api, &friend).await;
    assert_eq!(first.len(), 3);
    assert_eq!(
        first[0],
        json!({"id":1,"owner":"Shared name","access":"read","scope":"character","server":"Legion",
        "expires_at":null,"permissions":[],"characters":[{"id":1,"name":"Blade"}]})
    );
    assert_eq!(first[1]["scope"], "account");
    assert_eq!(first[1]["access"], "play");
    assert_eq!(first[1]["characters"], first[0]["characters"]);
    assert_eq!(first[2]["server"], "Other");
    assert_eq!(first[2]["characters"], json!([]));
    app.db(|db|{
        db.execute_batch("INSERT INTO sroster_character(owner_id,installation_id,account_id,name,server,received_at,reported_at,latest,xp_samples)
            VALUES(1,1,1,'New arrival','Legion',CURRENT_TIMESTAMP,unixepoch(),'{}','[]'),
            (1,1,NULL,'Outside','Legion',CURRENT_TIMESTAMP,unixepoch(),'{}','[]');")?;
        Ok(())
    }).await.unwrap();
    let after = grants(&api, &friend).await;
    assert_eq!(
        after[1]["characters"],
        json!([{"id":1,"name":"Blade"},{"id":2,"name":"New arrival"}])
    );
    app.db(|db| {
        db.execute(
            "INSERT INTO friend_grant_expirations VALUES(2,unixepoch())",
            [],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    let expired = grants(&api, &friend).await;
    assert_eq!(expired, vec![first[0].clone(), first[2].clone()]);
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE id=1", [])?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(grants(&api, &friend).await, vec![first[2].clone()]);
}
