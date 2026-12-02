use crate::{auth, db::App, live::Change, router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::{Method, Request}};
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

async fn subscribe(app: &App, address: std::net::SocketAddr, session: &str, note: Uuid, list_filter: Value) -> Socket {
    let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
    request.headers_mut().insert("origin", app.origin.parse().unwrap());
    request.headers_mut().insert("cookie", format!("sroster_session={session}").parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    let first = socket.next().await.unwrap().unwrap();
    let roster: Value = serde_json::from_str(first.to_text().unwrap()).unwrap();
    assert_eq!(roster["type"], "roster");
    let request = json!({"type":"subscribe","views":[
        {"topic":"note_list","filter":list_filter},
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
    let filter = json!({"q":"shield","done":false,"offset":0});
    let empty_page = json!({"notes":[],"next_offset":null});
    let absent = json!({"note":null});
    let mut editor = subscribe(&app, address, &reader, id, filter.clone()).await;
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
    let writer_scope = call(&writer, Method::GET, "/api/session", Value::Null).await.1["cache_scope"].clone();
    let reader_scope = call(&reader, Method::GET, "/api/session", Value::Null).await.1["cache_scope"].clone();
    let other_scope = call(&other, Method::GET, "/api/session", Value::Null).await.1["cache_scope"].clone();
    assert!(writer_scope.is_string() && reader_scope.is_string() && other_scope.is_string());
    assert_ne!(writer_scope, reader_scope);
    assert_ne!(reader_scope, other_scope);
    assert_eq!(call(&writer, Method::GET, list_path, Value::Null).await.1, page);
    let mut other_editor = subscribe(&app, address, &other, id, filter).await;
    assert_eq!(note_views(&mut other_editor).await, (empty_page.clone(), absent.clone()));
    assert_eq!(call(&other, Method::GET, list_path, Value::Null).await.1, empty_page);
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

#[tokio::test]
async fn filtered_note_pages_recover_after_another_session_changes_the_last_match() {
    let (_temp, app, writer) = fixture().await;
    let reader = auth::random();
    let reader_digest = auth::digest(&reader);
    let last = Uuid::from_u128(1);
    app.db(move |db| {
        let tx = db.transaction()?;
        tx.execute("INSERT INTO web_sessions VALUES(?1,2,'reader-csrf',unixepoch()+600)", [reader_digest])?;
        for index in 0..=100 {
            let id = Uuid::from_u128(index as u128 + 1).to_string();
            let title = if index % 3 == 0 { "Shield repair" } else { "Equipment repair" };
            let body = if index % 3 == 1 { "Check SHIELD durability" } else { "" };
            let todos = if index % 3 == 2 {
                json!([{"id":Uuid::new_v4(),"text":"Buy shield supplies","done":false}])
            } else {
                json!([])
            };
            tx.execute("INSERT INTO notes VALUES(?1,2,?2,?3,0,?4,1,?5)",
                params![id, title, body, todos.to_string(), index])?;
            tx.execute("INSERT INTO note_characters VALUES(?1,1)", [&id])?;
        }
        let excluded = [
            (1, "Shield repair", false, true),
            (2, "Shield repair", true, true),
            (2, "Sword repair", false, true),
            (2, "Shield repair", false, false),
        ];
        for (owner, title, done, linked) in excluded {
            let id = Uuid::new_v4().to_string();
            tx.execute("INSERT INTO notes VALUES(?1,?2,?3,'',?4,'[]',1,1000)", params![id, owner, title, done])?;
            if linked {
                tx.execute("INSERT INTO note_characters VALUES(?1,1)", [&id])?;
            }
        }
        tx.commit()?;
        Ok(())
    }).await.unwrap();

    let api = router(app.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let filter = json!({"q":"shield","done":false,"character":"1","offset":100});
    let mut browser = subscribe(&app, address, &reader, last, filter).await;
    let read = async |offset: u32| {
        let response = api.clone().oneshot(Request::get(format!(
            "/api/notes?q=shield&done=false&character=1&offset={offset}"
        ))
            .header("cookie", format!("sroster_session={reader}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 32_768).await.unwrap()).unwrap()
    };
    let (page, detail) = note_views(&mut browser).await;
    assert_eq!(page, read(100).await);
    assert_eq!(page["notes"], json!([detail["note"]]));
    assert_eq!(page["notes"][0]["id"], last.to_string());
    assert_eq!(page["previous_offset"], 50);
    assert_eq!(read(200).await, json!({"notes":[],"next_offset":null,"previous_offset":100}));

    let response = api.clone().oneshot(Request::patch(format!("/api/notes/{last}"))
        .header("cookie", format!("sroster_session={writer}"))
        .header("x-csrf-token", "fixture-csrf").header("content-type", "application/json")
        .body(Body::from(json!({"revision":1,"done":true}).to_string())).unwrap()).await.unwrap();
    assert_eq!(response.status(), 200);
    let (page, detail) = note_views(&mut browser).await;
    assert_eq!(detail["note"]["done"], true);
    assert_eq!(page, json!({"notes":[],"next_offset":null,"previous_offset":50}));
    assert_eq!(page, read(100).await);
    let recovered = read(50).await;
    assert_eq!(recovered["notes"].as_array().unwrap().len(), 50);
    assert_eq!(recovered["previous_offset"], 0);
    assert_eq!(recovered["next_offset"], Value::Null);

    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    let (page, detail) = note_views(&mut browser).await;
    assert_eq!(detail["note"]["characters"], json!([]));
    assert_eq!(page, json!({"notes":[],"next_offset":null,"previous_offset":0}));
    assert_eq!(page, read(100).await);
    assert_eq!(read(0).await, json!({"notes":[],"next_offset":null}));
    server.abort();
}

#[tokio::test]
async fn clock_reminders_deliver_each_selected_occurrence_once() {
    let (_temp, app, writer) = fixture().await;
    let api = router(app.clone());
    let note = Uuid::new_v4();
    let first = chrono::DateTime::parse_from_rfc3339("2035-11-04T01:30:00-04:00").unwrap().timestamp();
    let second = chrono::DateTime::parse_from_rfc3339("2035-11-04T01:30:00-05:00").unwrap().timestamp();
    let response = api.clone().oneshot(Request::put(format!("/api/notes/{note}"))
        .header("cookie", format!("sroster_session={writer}"))
        .header("x-csrf-token", "fixture-csrf").header("content-type", "application/json")
        .body(Body::from(json!({"revision":0,"title":"Clock change","reminders":[
            {"id":Uuid::new_v4(),"kind":"time","threshold":first},
            {"id":Uuid::new_v4(),"kind":"time","threshold":second}
        ]}).to_string())).unwrap()).await.unwrap();
    assert_eq!(response.status(), 201);
    let inbox = async || {
        let response = api.clone().oneshot(Request::get("/api/notifications")
            .header("cookie", format!("sroster_session={writer}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 32_768).await.unwrap()).unwrap()
    };
    app.db(move |db| {
        assert_eq!(crate::reminders::tick(db, first - 1)?, 0);
        assert_eq!(crate::reminders::tick(db, first)?, 1);
        assert_eq!(crate::reminders::tick(db, second - 1)?, 0);
        Ok(())
    }).await.unwrap();
    let early = inbox().await;
    assert_eq!(early["unread"], 1);
    assert_eq!(early["notifications"][0]["threshold"], first);
    app.db(move |db| {
        assert_eq!(crate::reminders::tick(db, second)?, 1);
        assert_eq!(crate::reminders::tick(db, second + 1)?, 0);
        Ok(())
    }).await.unwrap();
    let both = inbox().await;
    assert_eq!(both["unread"], 2);
    assert_eq!(both["notifications"][0]["threshold"], second);
    assert_eq!(both["notifications"][1]["threshold"], first);
}

#[tokio::test]
async fn offline_reminders_wait_for_a_new_login_after_a_confirmed_disconnect() {
    let (_temp, app, writer) = fixture().await;
    let token = format!("sroster_{}", auth::random());
    let digest = auth::digest(&token);
    let at = chrono::Utc::now().timestamp() - 20;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();

    let api = router(app.clone());
    let publish = async |path: &str, body: Value| {
        api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap().status()
    };
    let create = async |title: &str| {
        let note = Uuid::new_v4();
        let reminder = Uuid::new_v4();
        let reply = api.clone().oneshot(Request::put(format!("/api/notes/{note}"))
            .header("cookie", format!("sroster_session={writer}"))
            .header("x-csrf-token", "fixture-csrf").header("content-type", "application/json")
            .body(Body::from(json!({"revision":0,"title":title,"characters":[1],"reminders":[
                {"id":reminder,"kind":"offline","character":1,"threshold":null}
            ]}).to_string())).unwrap()).await.unwrap();
        assert_eq!(reply.status(), 201);
        note
    };
    let arming = async |note: Uuid| {
        app.db(move |db| {
            Ok(db.query_row("SELECT armed,armed_after FROM note_reminders WHERE note=?1",
                [note.to_string()], |row| Ok((row.get::<_, bool>(0)?, row.get::<_, Option<i64>>(1)?)))?)
        }).await.unwrap()
    };
    let report = |sent, session: &str| json!({"version":1,"server":"Legion","name":"Blade",
        "at":sent,"level":114,"game_session":session,"game_account_id":17});

    let login = "a".repeat(32);
    assert_eq!(publish("/v1/report", report(at, &login)).await, 204);
    app.db(|db| {
        db.execute("UPDATE sroster_character SET received_at=datetime('now','-8 seconds') WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    let before_delivery = create("Report in transit").await;
    let (armed, cutoff) = arming(before_delivery).await;
    assert!(armed);
    assert!(cutoff.is_some_and(|value| value > at + 2));

    // This callback was captured before the first reminder was armed.
    assert_eq!(publish("/v1/events", json!({"server":"Legion","name":"Blade","at":at,"events":[
        {"id":Uuid::new_v4(),"kind":"game_disconnect","at":at+2,"disconnect_session":login}
    ]})).await, 204);
    let while_offline = create("Wait for the next login").await;
    assert_eq!(arming(while_offline).await, (false, None));
    assert_eq!(publish("/v1/report", report(at + 1, &login)).await, 204);
    assert_eq!(arming(while_offline).await, (false, None));
    assert_eq!(app.db(move |db| crate::reminders::tick(db, at + 180)).await.unwrap(), 0);

    assert_eq!(publish("/v1/report", report(at + 3, &"b".repeat(32))).await, 204);
    assert_eq!(arming(while_offline).await, (true, Some(at + 3)));
    app.db(|db| {
        let seen: i64 = db.query_row("SELECT unixepoch(received_at) FROM sroster_character WHERE id=1",
            [], |row| row.get(0))?;
        assert_eq!(crate::reminders::tick(db, seen + 90)?, 0);
        assert_eq!(crate::reminders::tick(db, seen + 91)?, 2);
        assert_eq!(crate::reminders::tick(db, seen + 92)?, 0);
        Ok(())
    }).await.unwrap();

    let reply = api.oneshot(Request::get("/api/notifications")
        .header("cookie", format!("sroster_session={writer}"))
        .body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(reply.status(), 200);
    let inbox: Value = serde_json::from_slice(&to_bytes(reply.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(inbox["unread"], 2);
    let entries = inbox["notifications"].as_array().unwrap();
    for note in [before_delivery, while_offline] {
        assert!(entries.iter().any(|entry| entry["note"] == note.to_string() && entry["cause"] == "report_timeout"));
    }
}
