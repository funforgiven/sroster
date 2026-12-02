use crate::{auth, router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{Message, client::IntoClientRequest},
};
use tower::ServiceExt;

#[tokio::test]
async fn route_requests_check_the_initiating_browser_session() {
    let (_tmp, app, first) = fixture().await;
    let second = auth::random();
    let digest = auth::digest(&second);
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,2,'fixture-csrf',unixepoch()+600)", [digest])?;
        Ok(())
    }).await.unwrap();
    let api = router(app);
    let request = async |method, path: &str, cookie: &str, scope: Option<&str>, body: Option<Value>| {
        let mut request = Request::builder()
            .method(method).uri(path)
            .header("cookie", format!("sroster_session={cookie}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json");
        if let Some(scope) = scope {
            request = request.header("x-sroster-cache-scope", scope);
        }
        api.clone().oneshot(request.body(body.map_or_else(Body::empty, |value| Body::from(value.to_string())))
            .unwrap()).await.unwrap()
    };
    let session = request("GET", "/api/session", &first, None, None).await;
    assert_eq!(session.status(), 200);
    let session: Value = serde_json::from_slice(&to_bytes(session.into_body(), 8192).await.unwrap()).unwrap();
    let scope = session["cache_scope"].as_str();
    assert!(scope.is_some());
    let script = "walk,0,0,0\nwalk,3,4,0";
    let library = "/api/characters/1/routes";
    let draft = json!({"name":"Rally","script":script});
    let saved = request("POST", library, &first, scope, Some(draft.clone())).await;
    assert_eq!(saved.status(), 200);
    let entry: Value = serde_json::from_slice(&to_bytes(saved.into_body(), 8192).await.unwrap()).unwrap();
    let detail = format!("{library}/{}", entry["id"].as_i64().unwrap());
    let receipt = uuid::Uuid::new_v4();
    let endpoints = [
        ("GET", library.to_owned(), None),
        ("GET", detail.clone(), None),
        ("GET", format!("{library}/capabilities"), None),
        ("GET", format!("{library}/calculations/{receipt}"), None),
        ("POST", library.to_owned(), Some(draft)),
        ("POST", format!("{library}/preview"), Some(json!({"script":script}))),
        ("POST", format!("{library}/draft"), Some(json!({"region":25000,"points":[{"x":0,"y":0,"z":0},{"x":3,"y":4,"z":0}]}))),
        ("POST", format!("{library}/reverse"), Some(json!({"script":script}))),
        ("POST", format!("{library}/calculate"), Some(json!({"request_id":receipt,"mode":"walking",
            "destination":{"region":25000,"x":3,"y":4,"z":0}}))),
        ("DELETE", detail.clone(), None),
    ];
    for (method, path, body) in endpoints {
        let response = request(method, &path, &second, scope, body).await;
        assert_eq!(response.status(), 409, "{method} {path}");
        let error: Value = serde_json::from_slice(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap();
        assert_eq!(error["error"], "The browser session changed. Try again.");
    }
    assert_eq!(request("GET", &detail, &first, scope, None).await.status(), 200);
}

#[tokio::test]
async fn script_libraries_follow_the_player_and_server_and_recheck_each_grant() {
    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let hash = auth::digest(&owner);
    app.db(move |db|{
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'csrf',unixepoch()+600)",[hash])?;
        db.execute_batch("INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES(2,'Second','Legion',1,1,CURRENT_TIMESTAMP,0,'{}','[]'),(3,'Blade','Elsewhere',1,1,CURRENT_TIMESTAMP,0,'{}','[]');")?;
        Ok(())
    }).await.unwrap();
    let service = router(app.clone());
    let call = async |method: &str, path: &str, token: &str, csrf: &str, body: Value| {
        let req = Request::builder()
            .method(method)
            .uri(format!("/api/characters/{path}"))
            .header("cookie", format!("sroster_session={token}"))
            .header("x-csrf-token", csrf)
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let resp = service.clone().oneshot(req).await.unwrap();
        let status = resp.status();
        let bytes = to_bytes(resp.into_body(), 131072).await.unwrap();
        (
            status,
            serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null),
        )
    };
    let draft = json!({"name":"Rally","script":"walk,0,0,0\r\nwait,5000\r\nwalk,30,40,0\r\n"});
    let (a, b) = tokio::join!(
        call("POST", "1/routes", &owner, "csrf", draft.clone()),
        call("POST", "2/routes", &owner, "csrf", draft.clone())
    );
    assert_eq!(a, b);
    assert_eq!(a.0, 200);
    let id = a.1["id"].as_i64().unwrap();
    let path = |c| format!("{c}/routes/{id}");
    assert_eq!(
        call("GET", &path(2), &owner, "", Value::Null).await.1["script"],
        draft["script"]
    );
    for (c, session) in [(3, &owner), (1, &friend), (2, &friend)] {
        assert_eq!(call("GET", &path(c), session, "", Value::Null).await.0, 404);
    }
    let other = call("GET", "1/routes", &friend, "", Value::Null).await;
    assert_eq!(other.1, json!({"server":"Legion","scripts":[]}));
    assert_eq!(
        call("GET", "3/routes", &owner, "", Value::Null).await.1["scripts"],
        json!([])
    );
    let list = call("GET", "2/routes", &owner, "", Value::Null).await.1;
    assert_eq!(list["scripts"][0]["name"], "Rally");
    assert!(list["scripts"][0].get("script").is_none());
    assert_eq!(
        call(
            "POST",
            "1/routes",
            &owner,
            "csrf",
            json!({"name":"Rally","script":"walk,1,2,3"})
        )
        .await
        .0,
        409
    );
    assert_eq!(
        call(
            "POST",
            "1/routes",
            &owner,
            "csrf",
            json!({"name":"Bad","script":"wait,1"})
        )
        .await
        .0,
        400
    );
    assert_eq!(
        call("DELETE", &path(1), &owner, "wrong", Value::Null)
            .await
            .0,
        403
    );
    assert_eq!(
        call("DELETE", &path(1), &friend, "fixture-csrf", Value::Null)
            .await
            .0,
        404
    );
    let (status, entry) = call("POST", "1/routes", &friend, "fixture-csrf", draft.clone()).await;
    assert_eq!(status, 200);
    let personal = format!("1/routes/{}", entry["id"]);
    app.db(|db| {
        db.execute(
            "INSERT INTO dashboard_pins(player,encoded) VALUES(2,'fixture')",
            [],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(
        call("GET", &personal, &friend, "", Value::Null).await.0,
        200
    );
    assert_eq!(
        call("DELETE", &personal, &friend, "fixture-csrf", Value::Null)
            .await
            .0,
        423
    );
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(
        call("GET", &personal, &friend, "", Value::Null).await.0,
        404
    );
    assert_eq!(
        call("GET", "1/routes", &friend, "", Value::Null).await.0,
        404
    );
    assert_eq!(
        call("DELETE", &path(2), &owner, "csrf", Value::Null)
            .await
            .0,
        204
    );
    let replacement = call("POST", "1/routes", &owner, "csrf", draft).await.1;
    assert_ne!(replacement["id"], id);
    assert_eq!(
        call("DELETE", &path(2), &owner, "csrf", Value::Null)
            .await
            .0,
        404
    );
    assert_eq!(call("GET", "1/routes", "", "", Value::Null).await.0, 401);
}

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

async fn route_view(socket: &mut Socket) -> Value {
    while let Some(message) = socket.next().await {
        let Message::Text(text) = message.unwrap() else { continue };
        let frame: Value = serde_json::from_str(text.as_str()).unwrap();
        if frame["view"]["topic"] == "route_library" {
            return frame;
        }
    }
    panic!("Route library subscription closed");
}

#[tokio::test]
async fn live_route_libraries_follow_committed_changes_and_current_character_access() {
    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let reader = auth::random();
    let sessions = [auth::digest(&owner), auth::digest(&reader)];
    let grant = app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'owner-csrf',unixepoch()+600),
            (?2,1,'reader-csrf',unixepoch()+600)", sessions)?;
        db.execute_batch("INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES(2,'Second','Legion',1,1,CURRENT_TIMESTAMP,0,'{}','[]'),
                  (3,'Blade','Elsewhere',1,1,CURRENT_TIMESTAMP,0,'{}','[]');")?;
        Ok(db.query_row("SELECT id FROM sroster_friendgrant WHERE character_id=1 AND grantee_id=2",
            [], |row| row.get::<_, i64>(0))?)
    }).await.unwrap();
    let api = router(app.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let subscribe = async |token: &str, characters: &[i64]| {
        let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
        request.headers_mut().insert("origin", app.origin.parse().unwrap());
        request.headers_mut().insert("cookie", format!("sroster_session={token}").parse().unwrap());
        let (mut socket, _) = connect_async(request).await.unwrap();
        let first = tokio::time::timeout(Duration::from_secs(3), socket.next()).await.unwrap().unwrap().unwrap();
        let roster: Value = serde_json::from_str(first.to_text().unwrap()).unwrap();
        assert_eq!(roster["type"], "roster");
        let views: Vec<_> = characters.iter()
            .map(|id| json!({"topic":"route_library","character":id})).collect();
        socket.send(Message::Text(json!({"type":"subscribe","views":views}).to_string().into()))
            .await.unwrap();
        socket
    };
    let call = async |method: &str, path: &str, token: &str, csrf: &str, body: Value| {
        let response = api.clone().oneshot(Request::builder().method(method).uri(path)
            .header("cookie", format!("sroster_session={token}"))
            .header("x-csrf-token", csrf)
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap();
        let status = response.status().as_u16();
        let body = to_bytes(response.into_body(), 32768).await.unwrap();
        (status, serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null))
    };
    let next = async |socket: &mut Socket| {
        tokio::time::timeout(Duration::from_secs(3), route_view(socket)).await.unwrap()
    };
    let draft = json!({"name":"Rally","script":"walk,0,0,0\nwalk,30,40,0"});
    let empty = json!({"server":"Legion","scripts":[]});
    let mut owner_view = subscribe(&reader, &[2, 3]).await;
    let mut friend_view = subscribe(&friend, &[1]).await;
    assert_eq!(next(&mut owner_view).await["data"], empty);
    assert_eq!(next(&mut owner_view).await["data"], json!({"server":"Elsewhere","scripts":[]}));
    assert_eq!(next(&mut friend_view).await["data"], empty);

    let saved = call("POST", "/api/characters/1/routes", &owner, "owner-csrf", draft.clone()).await;
    assert_eq!(saved.0, 200);
    let updated = next(&mut owner_view).await;
    assert_eq!(updated["view"]["character"], 2);
    let listed = call("GET", "/api/characters/2/routes", &reader, "", Value::Null).await;
    assert_eq!(listed, (200, json!({"server":"Legion","scripts":[saved.1.clone()]})));
    assert_eq!(updated["data"], listed.1);
    assert_eq!(call("POST", "/api/characters/1/routes", &owner, "owner-csrf", draft.clone()).await, saved);
    assert!(tokio::time::timeout(Duration::from_millis(250), route_view(&mut owner_view)).await.is_err());
    assert!(tokio::time::timeout(Duration::from_millis(250), route_view(&mut friend_view)).await.is_err());

    let personal = call("POST", "/api/characters/1/routes", &friend, "fixture-csrf", draft).await;
    assert_eq!(personal.0, 200);
    let personal_id = personal.1["id"].as_i64().unwrap();
    assert_eq!(next(&mut friend_view).await["data"]["scripts"], json!([personal.1]));
    assert!(tokio::time::timeout(Duration::from_millis(250), route_view(&mut owner_view)).await.is_err());
    let old_id = saved.1["id"].as_i64().unwrap();
    let delete = format!("/api/characters/1/routes/{old_id}");
    assert_eq!(call("DELETE", &delete, &owner, "owner-csrf", Value::Null).await.0, 204);
    assert_eq!(next(&mut owner_view).await["data"], empty);

    let stale_detail = format!("/api/characters/2/routes/{old_id}");
    assert_eq!(call("GET", &stale_detail, &reader, "", Value::Null).await.0, 404);
    let new_script = "walk,0,0,0\r\nwait,1000\r\nwalk,12,16,0\r\n";
    let replacement = call("POST", "/api/characters/1/routes", &owner, "owner-csrf",
        json!({"name":"Rally","script":new_script})).await;
    assert_eq!(replacement.0, 200);
    let replacement_id = replacement.1["id"].as_i64().unwrap();
    assert_ne!(replacement_id, old_id);
    assert_eq!(next(&mut owner_view).await["data"]["scripts"], json!([replacement.1]));
    assert_eq!(call("GET", &stale_detail, &reader, "", Value::Null).await.0, 404);
    let detail = format!("/api/characters/2/routes/{replacement_id}");
    let loaded = call("GET", &detail, &reader, "", Value::Null).await;
    assert_eq!(loaded.0, 200);
    assert_eq!(loaded.1["script"], new_script);

    let revoke = format!("/api/grants/{grant}/revoke");
    assert_eq!(call("POST", &revoke, &owner, "owner-csrf", Value::Null).await.0, 204);
    assert_eq!(next(&mut friend_view).await["data"], Value::Null);
    assert_eq!(call("GET", "/api/characters/1/routes", &friend, "", Value::Null).await.0, 404);
    let personal_detail = format!("/api/characters/1/routes/{personal_id}");
    assert_eq!(call("GET", &personal_detail, &friend, "", Value::Null).await.0, 404);
    server.abort();
}
