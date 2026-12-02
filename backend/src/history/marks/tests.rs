use crate::{auth, router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::{Method, Request},
};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{Message, client::IntoClientRequest}};
use tower::ServiceExt;
use uuid::Uuid;

async fn mark_list(socket: &mut WebSocketStream<MaybeTlsStream<TcpStream>>) -> Value {
    tokio::time::timeout(Duration::from_secs(3), async {
        while let Some(message) = socket.next().await {
            let Message::Text(text) = message.unwrap() else { continue; };
            let frame: Value = serde_json::from_str(text.as_str()).unwrap();
            if frame["view"]["topic"] == "history_marks" {
                return frame["data"].clone();
            }
        }
        panic!("History mark subscription closed");
    }).await.unwrap()
}

#[tokio::test]
async fn history_marks_refresh_other_sessions_with_current_membership() {
    let (_tmp, app, writer) = fixture().await;
    let reader = auth::random();
    let owner = auth::random();
    let reader_hash = auth::digest(&reader);
    let owner_hash = auth::digest(&owner);
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,2,'reader-csrf',unixepoch()+600),
            (?2,1,'owner-csrf',unixepoch()+600)", [reader_hash, owner_hash])?;
        db.execute_batch("INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES(2,'Wizard','Legion',1,1,CURRENT_TIMESTAMP,unixepoch(),'{\"level\":114}','[]');
            INSERT INTO sroster_friendgrant(access,character_id,grantee_id) VALUES('read',2,2)")?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let connect = async |session: &str| {
        let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
        request.headers_mut().insert("origin", app.origin.parse().unwrap());
        request.headers_mut().insert("cookie", format!("sroster_session={session}").parse().unwrap());
        let (mut socket, _) = connect_async(request).await.unwrap();
        socket.send(Message::Text(json!({"type":"subscribe","views":[{"topic":"history_marks"}]}).to_string().into()))
            .await.unwrap();
        assert_eq!(mark_list(&mut socket).await, json!({"marks":[]}));
        socket
    };
    let mut other_browser = connect(&reader).await;
    let mut owner_browser = connect(&owner).await;
    let call = async |session: &str, method: Method, path: &str, body: Value| {
        let response = api.clone().oneshot(Request::builder().method(method).uri(path)
            .header("cookie", format!("sroster_session={session}"))
            .header("x-csrf-token", "fixture-csrf").header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap();
        let status = response.status().as_u16();
        let bytes = to_bytes(response.into_body(), 100_000).await.unwrap();
        (status, if bytes.is_empty() { Value::Null } else { serde_json::from_slice::<Value>(&bytes).unwrap() })
    };
    let id = Uuid::new_v4();
    let mark = json!({"id":id,"name":"Evening hunt","characters":[1,2]});
    let route = "/api/history/marks";
    assert_eq!(call(&writer, Method::POST, route, mark.clone()).await.0, 201);
    let visible = mark_list(&mut other_browser).await;
    assert_eq!(visible, call(&reader, Method::GET, route, Value::Null).await.1);
    assert_eq!(visible["marks"][0]["characters"].as_array().unwrap().len(), 2);
    assert!(tokio::time::timeout(Duration::from_millis(125), mark_list(&mut owner_browser)).await.is_err());
    assert_eq!(call(&owner, Method::GET, route, Value::Null).await.1, json!({"marks":[]}));
    assert_eq!(call(&writer, Method::POST, route, mark).await.0, 200);
    assert!(tokio::time::timeout(Duration::from_millis(125), mark_list(&mut other_browser)).await.is_err());

    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2 AND character_id=1", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    let reduced = mark_list(&mut other_browser).await;
    assert_eq!(reduced["marks"][0]["characters"], json!([{"id":2,"name":"Wizard","server":"Legion"}]));
    let stale_id = Uuid::new_v4();
    let stale = json!({"id":stale_id,"name":"After access changed","characters":[1,2]});
    assert_eq!(call(&writer, Method::POST, route, stale).await.0, 404);
    assert_eq!(call(&reader, Method::GET, route, Value::Null).await.1, reduced);
    assert_eq!(call(&writer, Method::DELETE, &format!("{route}/{stale_id}"), Value::Null).await.0, 404);
    assert_eq!(call(&reader, Method::GET, &format!("/api/characters/1/statistics?mark={id}"), Value::Null).await.0, 404);
    assert_eq!(call(&reader, Method::GET, &format!("/api/characters/2/statistics?mark={id}"), Value::Null).await.0, 200);

    assert_eq!(call(&writer, Method::DELETE, &format!("{route}/{id}"), Value::Null).await.0, 204);
    assert_eq!(mark_list(&mut other_browser).await, json!({"marks":[]}));
    assert_eq!(call(&reader, Method::GET, &format!("/api/characters/2/statistics?mark={id}"), Value::Null).await.0, 404);
    server.abort();
}

#[tokio::test]
async fn private_marks_pin_accounts_events_and_direct_access() {
    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let hash = auth::digest(&owner);
    app.db(move |db| {
        db.execute(
            "INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)",
            [hash],
        )?;
        db.execute_batch(
            "INSERT INTO character_events(character,event_key,at,kind,label)
            VALUES(1,'early',unixepoch()+75,'drop','Already received');",
        )?;
        Ok(())
    })
    .await
    .unwrap();
    let api = router(app.clone());
    let call = async |session: &str, method: Method, path: &str, body: Option<Value>| {
        let req = Request::builder()
            .method(method)
            .uri(path)
            .header("cookie", format!("sroster_session={session}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(body.map(|v| v.to_string()).unwrap_or_default()))
            .unwrap();
        let reply = api.clone().oneshot(req).await.unwrap();
        let status = reply.status();
        let body = to_bytes(reply.into_body(), 16384).await.unwrap();
        let data: Value = if body.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&body).unwrap()
        };
        (status, data)
    };
    let route = "/api/history/marks";
    let id = Uuid::new_v4();
    let mark = json!({"id":id,"name":"Hunt","characters":[1]});
    let mut invalid = mark.clone();
    invalid["characters"] = json!([1, 999]);
    assert_eq!(
        call(&friend, Method::POST, route, Some(invalid)).await.0,
        404
    );
    assert_eq!(
        call(&friend, Method::GET, route, None).await.1["marks"],
        json!([])
    );
    let (status, made) = call(&friend, Method::POST, route, Some(mark.clone())).await;
    assert_eq!(status, 201);
    assert_eq!(
        call(&friend, Method::POST, route, Some(mark.clone())).await,
        (200u16.try_into().unwrap(), made.clone())
    );
    let at = made["at"].as_i64().unwrap();
    app.db(move |db| {
        db.execute(
            "INSERT INTO character_events(character,event_key,at,kind,label)
          VALUES(1,'same',?1,'rare_drop','After marking'),
                (1,'delayed',?1-1,'drop','Before marking'),
                (1,'other',?1,'death',null)",
            [at],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    let url = format!("/api/history?mark={id}&kind=drops");
    let path = format!("{route}/{id}");
    let (_, events) = call(&friend, Method::GET, &url, None).await;
    assert_eq!(events["events"].as_array().unwrap().len(), 1);
    assert_eq!(events["events"][0]["label"], "After marking");
    assert_eq!(call(&owner, Method::GET, &url, None).await.0, 404);
    assert_eq!(call(&owner, Method::DELETE, &path, None).await.0, 404);
    assert_eq!(
        call(&friend, Method::GET, route, None).await.1["marks"][0]["characters"][0]["id"],
        1
    );
    app.db(|db| {
        db.execute_batch(
            "INSERT INTO sroster_gameaccount VALUES(7,'Legion',22,1);
        UPDATE sroster_character SET account_id=7 WHERE id=1;",
        )?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(call(&friend, Method::GET, &url, None).await.0, 404);
    assert_eq!(
        call(&friend, Method::GET, route, None).await.1["marks"],
        json!([])
    );
    assert_eq!(call(&friend, Method::DELETE, &path, None).await.0, 204);
    let (_, all) = call(
        &owner,
        Method::GET,
        "/api/history?range=all&kind=drops",
        None,
    )
    .await;
    assert_eq!(all["events"].as_array().unwrap().len(), 3);
}
