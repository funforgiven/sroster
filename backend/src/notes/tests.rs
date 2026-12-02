use crate::{auth, db::App, live::Change, router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::{Method, Request}};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{Message, client::IntoClientRequest},
};
use tower::ServiceExt;
use uuid::Uuid;

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

async fn note_views(socket: &mut Socket) -> (Value, Value) {
    tokio::time::timeout(Duration::from_secs(3), async {
        let (mut list, mut detail) = (None, None);
        while let Some(message) = socket.next().await {
            let Message::Text(text) = message.unwrap() else { continue; };
            let frame: Value = serde_json::from_str(text.as_str()).unwrap();
            match frame["view"]["topic"].as_str() {
                Some("note_list") => list = Some(frame["data"].clone()),
                Some("note_detail") => detail = Some(frame["data"].clone()),
                _ => continue,
            }
            if let (Some(list), Some(detail)) = (&list, &detail) {
                return (list.clone(), detail.clone());
            }
        }
        panic!("Note subscriptions closed");
    }).await.unwrap()
}

async fn subscribe(app: &App, address: std::net::SocketAddr, session: &str, note: Uuid) -> Socket {
    let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
    request.headers_mut().insert("origin", app.origin.parse().unwrap());
    request.headers_mut().insert("cookie", format!("sroster_session={session}").parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    let first = socket.next().await.unwrap().unwrap();
    let roster: Value = serde_json::from_str(first.to_text().unwrap()).unwrap();
    assert_eq!(roster["type"], "roster");
    let request = json!({"type":"subscribe","views":[
        {"topic":"note_list","filter":{"q":"shield","done":false,"offset":0}},
        {"topic":"note_detail","note":note},
        {"topic":"note_characters"}
    ]});
    socket.send(Message::Text(request.to_string().into())).await.unwrap();
    socket
}

#[tokio::test]
async fn live_notes_follow_saved_revisions_and_reminders_across_private_sessions() {
    let (_temp, app, writer) = fixture().await;
    let reader = auth::random();
    let other = auth::random();
    let sessions = [auth::digest(&reader), auth::digest(&other)];
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,2,'reader-csrf',unixepoch()+600),
            (?2,1,'other-csrf',unixepoch()+600)", sessions)?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let id = Uuid::new_v4();
    let detail_path = format!("/api/notes/{id}");
    let list_path = "/api/notes?q=shield&done=false&offset=0";
    let empty_page = json!({"notes":[],"next_offset":null});
    let absent = json!({"note":null});
    let mut editor = subscribe(&app, address, &reader, id).await;
    assert_eq!(note_views(&mut editor).await, (empty_page.clone(), absent.clone()));
    let call = async |session: &str, method: Method, path: &str, body: Value| {
        let response = api.clone().oneshot(Request::builder().method(method).uri(path)
            .header("cookie", format!("sroster_session={session}"))
            .header("x-csrf-token", "fixture-csrf").header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap();
        let status = response.status().as_u16();
        let bytes = to_bytes(response.into_body(), 32_768).await.unwrap();
        (status, if bytes.is_empty() { Value::Null } else { serde_json::from_slice(&bytes).unwrap() })
    };

    let due = chrono::Utc::now().timestamp() + 60;
    let (status, created) = call(&writer, Method::PUT, &detail_path, json!({
        "revision":0,"title":"Shield repair","characters":[1],
        "reminders":[{"id":Uuid::new_v4(),"kind":"time","threshold":due}]
    })).await;
    assert_eq!(status, 201);
    let (page, detail) = note_views(&mut editor).await;
    assert_eq!(detail, json!({"note":created}));
    assert_eq!(page, call(&reader, Method::GET, list_path, Value::Null).await.1);
    let mut other_editor = subscribe(&app, address, &other, id).await;
    assert_eq!(note_views(&mut other_editor).await, (empty_page.clone(), absent.clone()));
    assert_eq!(call(&other, Method::GET, &detail_path, Value::Null).await.0, 404);

    assert_eq!(app.db(move |db| crate::reminders::tick(db, due)).await.unwrap(), 1);
    let _ = app.view_changes.send(Change::ReminderInbox(None));
    let (page, detail) = note_views(&mut editor).await;
    assert_eq!(detail["note"]["revision"], 1);
    assert_eq!(detail["note"]["reminders"][0]["fired"], due);
    assert_eq!(page["notes"][0], detail["note"]);

    let (status, changed) = call(&writer, Method::PATCH, &detail_path, json!({"revision":1,"done":true})).await;
    assert_eq!(status, 200);
    assert_eq!(note_views(&mut editor).await, (empty_page.clone(), json!({"note":changed})));
    assert_eq!(call(&writer, Method::DELETE, &format!("{detail_path}?revision=1"), Value::Null).await.0, 409);
    assert_eq!(call(&writer, Method::PATCH, &detail_path, json!({"revision":2,"done":false})).await.0, 200);
    let (page, detail) = note_views(&mut editor).await;
    assert_eq!(detail["note"]["revision"], 3);
    assert_eq!(page["notes"][0]["reminders"][0]["fired"], due);

    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    let (page, detail) = note_views(&mut editor).await;
    assert_eq!(detail["note"]["characters"], json!([]));
    assert_eq!(page["notes"][0]["title"], "Shield repair");
    let targets = tokio::time::timeout(Duration::from_secs(3), async {
        while let Some(message) = editor.next().await {
            let Message::Text(text) = message.unwrap() else { continue; };
            let frame: Value = serde_json::from_str(text.as_str()).unwrap();
            if frame["view"]["topic"] == "note_characters" {
                return frame["data"].clone();
            }
        }
        panic!("Note character subscription closed");
    }).await.unwrap();
    assert_eq!(targets, json!({"characters":[]}));
    assert_eq!(targets, call(&reader, Method::GET, "/api/notes/characters", Value::Null).await.1);

    assert_eq!(call(&writer, Method::DELETE, &format!("{detail_path}?revision=3"), Value::Null).await.0, 204);
    assert_eq!(note_views(&mut editor).await, (empty_page, absent));
    assert_eq!(call(&reader, Method::GET, &detail_path, Value::Null).await.0, 404);
    let inbox = call(&reader, Method::GET, "/api/notifications", Value::Null).await;
    assert_eq!(inbox.1, json!({"unread":0,"notifications":[]}));
    server.abort();
}
