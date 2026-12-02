use super::*;
use crate::{router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use serde_json::{Value, json};
use tower::ServiceExt;

#[tokio::test]
async fn roster_grouping_stream_matches_the_current_private_http_scope() {
    use futures_util::{SinkExt, StreamExt};
    use std::time::Duration;
    use tokio::net::{TcpListener, TcpStream};
    use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async,
        tungstenite::{Message, client::IntoClientRequest}};

    type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
    async fn next_organization(socket: &mut Socket) -> Value {
        while let Some(Ok(message)) = socket.next().await {
            if let Ok(text) = message.to_text() {
                let frame: Value = serde_json::from_str(text).unwrap();
                if frame["type"] == "view" {
                    assert_eq!(frame["view"], json!({"topic":"roster_organization"}));
                    return frame["data"].clone();
                }
            }
        }
        panic!("roster organization subscription ended without an update");
    }
    let (_temp, app, viewer) = fixture().await;
    let owner = auth::random();
    let peer = auth::random();
    let digests = [auth::digest(&owner), auth::digest(&peer)];
    let grant = app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600),
            (?2,2,'fixture-csrf',unixepoch()+600)", digests)?;
        Ok(db.query_row("SELECT id FROM sroster_friendgrant WHERE character_id=1 AND grantee_id=2",
            [], |row| row.get::<_, i64>(0))?)
    }).await.unwrap();
    let api = router(app.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let open = async |session: &str| {
        let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
        request.headers_mut().insert("origin", app.origin.parse().unwrap());
        request.headers_mut().insert("cookie", format!("sroster_session={session}").parse().unwrap());
        let (mut socket, _) = connect_async(request).await.unwrap();
        socket.send(Message::Text(json!({"type":"subscribe","views":[{"topic":"roster_organization"}]}).to_string().into()))
            .await.unwrap();
        socket
    };
    let path = "/api/roster/organization";
    let call = async |method: &str, path: &str, session: &str, data: Value| {
        let reply = api.clone().oneshot(Request::builder().method(method).uri(path)
            .header("cookie", format!("sroster_session={session}"))
            .header("x-csrf-token", "fixture-csrf").header("content-type", "application/json")
            .body(Body::from(data.to_string())).unwrap()).await.unwrap();
        let status = reply.status().as_u16();
        let bytes = to_bytes(reply.into_body(), 8192).await.unwrap();
        (status, serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null))
    };
    let expect = async |socket: &mut Socket, session: &str| {
        let projected = tokio::time::timeout(Duration::from_secs(2), next_organization(socket)).await.unwrap();
        assert_eq!(projected, call("GET", path, session, Value::Null).await.1);
        projected
    };
    let mut watch = open(&viewer).await;
    let mut unrelated = open(&owner).await;
    assert_eq!(expect(&mut watch, &viewer).await["revision"], 0);
    assert_eq!(expect(&mut unrelated, &owner).await["groups"], json!([]));

    let group = Uuid::new_v4();
    let draft = json!({"revision":0,"order":[1],"groups":[{"id":group,"name":"Party","members":[1],"collapsed":false}]});
    assert_eq!(call("PUT", path, &peer, draft).await.0, 200);
    let first = expect(&mut watch, &viewer).await;
    let mut edit = first.clone();
    edit["groups"][0]["name"] = json!("Camp");
    edit["groups"][0]["collapsed"] = json!(true);
    edit["groups"][0]["members"] = json!([]);
    edit["groups"].as_array_mut().unwrap()
        .push(json!({"id":Uuid::new_v4(),"name":"Reserve","members":[1],"collapsed":false}));
    assert_eq!(call("PUT", path, &peer, edit).await.0, 200);
    let current = expect(&mut watch, &viewer).await;
    assert_eq!(current["groups"][0]["name"], "Camp");
    assert_eq!(current["groups"][0]["collapsed"], true);
    assert_eq!(current["groups"][0]["members"], json!([]));
    assert_eq!(current["groups"][1]["members"], json!([1]));
    let stale_remove = json!({"revision":first["revision"],"order":[1],"groups":[]});
    assert_eq!(call("PUT", path, &viewer, stale_remove).await.0, 409);
    assert!(tokio::time::timeout(Duration::from_millis(150), next_organization(&mut unrelated)).await.is_err());

    assert_eq!(call("POST", &format!("/api/grants/{grant}/revoke"), &owner, json!({})).await.0, 204);
    let revoked = expect(&mut watch, &viewer).await;
    assert_eq!(revoked["revision"], current["revision"]);
    assert_eq!(revoked["groups"][1]["members"], json!([]));
    assert_eq!(revoked["order"], json!([]));
    let mut replay = open(&viewer).await;
    assert_eq!(expect(&mut replay, &viewer).await, revoked);
    let removed = json!({"revision":revoked["revision"],"order":[],"groups":[]});
    assert_eq!(call("PUT", path, &peer, removed).await.0, 200);
    assert_eq!(expect(&mut watch, &viewer).await["groups"], json!([]));
    assert_eq!(expect(&mut replay, &viewer).await["groups"], json!([]));
    server.abort();
}

#[tokio::test]
async fn advanced_layout_previews_are_private_and_match_saved_placements() {
    let (_tmp, app, editor) = fixture().await;
    let other = auth::random();
    let hash = auth::digest(&other);
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [hash])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |method: &str, path: &str, token: &str, csrf: &str, data: Value| {
        let request = Request::builder().method(method).uri(path)
            .header("cookie", format!("sroster_session={token}"))
            .header("x-csrf-token", csrf)
            .header("content-type", "application/json")
            .body(Body::from(data.to_string())).unwrap();
        let reply = api.clone().oneshot(request).await.unwrap();
        let status = reply.status();
        let body = to_bytes(reply.into_body(), 80_000).await.unwrap();
        (status, serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null))
    };
    let csrf = "fixture-csrf";
    for (path, anchor, neighbor) in [
        ("/api/roster/layouts", "today", "characters"),
        ("/api/preferences/overview-layouts", "now", "map"),
    ] {
        let initial = send("GET", path, &editor, csrf, Value::Null).await.1;
        let mut settings = initial["settings"].clone();
        let mut layout = initial["preset"].clone();
        let id = Uuid::new_v4();
        layout["id"] = json!(id);
        layout["name"] = json!("Preview fixture");
        layout["grid"]["computer"]["mode"] = json!("advanced");
        layout["devices"]["computer"].as_array_mut().unwrap().iter_mut()
            .find(|part| part["kind"] == "console").unwrap()["visible"] = json!(false);
        layout["grid"]["computer"]["blocks"].as_array_mut().unwrap().iter_mut()
            .find(|part| part["kind"] == "console").unwrap()["visible"] = json!(false);
        settings["layouts"] = json!([layout]);
        let (status, created) = send("PUT", path, &editor, csrf, settings).await;
        assert_eq!(status, StatusCode::OK);
        let settings = &created["settings"];
        let computer = &settings["layouts"][0]["grid"]["computer"];
        let blocks = computer["blocks"].as_array().unwrap();
        let at = blocks.iter().find(|part| part["kind"] == neighbor).unwrap()["y"].as_u64().unwrap();
        let request = json!({"layout":id,"device":"computer","revision":settings["revision"],
            "kind":anchor,"x":0,"y":at,"width":9,"height":5});
        let preview_path = format!("{path}/placement-preview");
        assert_eq!(send("POST", &preview_path, "", csrf, request.clone()).await.0, StatusCode::UNAUTHORIZED);
        assert_eq!(send("POST", &preview_path, &editor, "wrong-csrf", request.clone()).await.0, StatusCode::FORBIDDEN);
        let mut foreign = request.clone();
        foreign["revision"] = json!(0);
        assert_eq!(send("POST", &preview_path, &other, csrf, foreign).await.0, StatusCode::NOT_FOUND);
        for (key, value) in [("device", json!("phone")), ("kind", json!("console")), ("height", json!(512))] {
            let mut invalid = request.clone();
            invalid[key] = value;
            assert_eq!(send("POST", &preview_path, &editor, csrf, invalid).await.0, StatusCode::BAD_REQUEST);
        }

        let mut earlier = request.clone();
        earlier["x"] = json!(1);
        let (status, earlier_preview) = send("POST", &preview_path, &editor, csrf, earlier).await;
        assert_eq!(status, StatusCode::OK);
        let (status, preview) = send("POST", &preview_path, &editor, csrf, request.clone()).await;
        assert_eq!(status, StatusCode::OK);
        assert_ne!(preview, earlier_preview);
        let moved = preview["blocks"].as_array().unwrap();
        assert_eq!(moved.iter().find(|part| part["kind"] == anchor).unwrap()["y"], at);
        assert_eq!(moved.iter().find(|part| part["kind"] == neighbor).unwrap()["y"], at + 5);
        assert_eq!(moved.iter().find(|part| part["kind"] == "console"), blocks.iter().find(|part| part["kind"] == "console"));
        assert_eq!(send("GET", path, &editor, csrf, Value::Null).await.1["settings"], *settings);

        let mut edit = settings.clone();
        edit["placement"] = json!({"layout":id,"device":"computer","kind":anchor});
        let part = edit["layouts"][0]["grid"]["computer"]["blocks"].as_array_mut().unwrap().iter_mut()
            .find(|part| part["kind"] == anchor).unwrap();
        for field in ["x", "y", "width", "height"] {
            part[field] = request[field].clone();
        }
        let (status, saved) = send("PUT", path, &editor, csrf, edit).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(saved["settings"]["layouts"][0]["grid"]["computer"], preview);
        assert_eq!(saved["settings"]["layouts"][0]["grid"]["phone"], settings["layouts"][0]["grid"]["phone"]);
        assert_eq!(send("POST", &preview_path, &editor, csrf, request.clone()).await.0, StatusCode::CONFLICT);

        app.db(|db| { db.execute("INSERT INTO dashboard_pins(player,encoded) VALUES(2,'fixture')", [])?; Ok(()) }).await.unwrap();
        let mut locked = request;
        locked["revision"] = saved["settings"]["revision"].clone();
        assert_eq!(send("POST", &preview_path, &editor, csrf, locked).await.0, StatusCode::LOCKED);
        app.db(|db| { db.execute("DELETE FROM dashboard_pins WHERE player=2", [])?; Ok(()) }).await.unwrap();
    }
}

#[tokio::test]
async fn personal_grouping_preserves_order_without_expanding_access() {
    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let hash = auth::digest(&owner);
    app.db(move|db|{
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)",[hash])?;
        db.execute_batch("INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES(2,'Bard','Legion',1,1,CURRENT_TIMESTAMP,unixepoch(),'{}','[]')")?;
        Ok(())}).await.unwrap();
    let api = router(app.clone());
    let path = "/api/roster/organization";
    let put = |token: &str, data: &Value| {
        Request::put(path)
            .header("content-type", "application/json")
            .header("cookie", format!("sroster_session={token}"))
            .header("x-csrf-token", "fixture-csrf")
            .body(Body::from(data.to_string()))
            .unwrap()
    };
    let get = |token: &str| {
        Request::get(path)
            .header("cookie", format!("sroster_session={token}"))
            .body(Body::empty())
            .unwrap()
    };
    async fn body(r: axum::response::Response) -> Value {
        serde_json::from_slice(&to_bytes(r.into_body(), 4096).await.unwrap()).unwrap()
    }
    let group = Uuid::new_v4();
    let mut org = json!({"revision":0,"order":[2,1],"groups":[{"id":group,"name":" Camp ","members":[1,2],"collapsed":false}]});
    assert_eq!(
        api.clone()
            .oneshot(put(&friend, &org))
            .await
            .unwrap()
            .status(),
        404
    );
    let saved = body(api.clone().oneshot(put(&owner, &org)).await.unwrap()).await;
    assert_eq!(saved["groups"][0]["name"], "Camp");
    assert_eq!(saved["order"], json!([2, 1]));
    assert_eq!(
        api.clone()
            .oneshot(put(&owner, &org))
            .await
            .unwrap()
            .status(),
        409
    );
    assert_eq!(
        body(api.clone().oneshot(get(&owner)).await.unwrap()).await,
        saved
    );
    assert_eq!(
        body(api.clone().oneshot(get(&friend)).await.unwrap()).await["groups"],
        json!([])
    );
    org["order"] = json!([1]);
    org["groups"][0]["members"] = json!([1]);
    org["groups"][0]["name"] = json!("Friend's group");
    org["groups"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":Uuid::new_v4(),"name":"Other","members":[1],"collapsed":false}));
    assert_eq!(
        api.clone()
            .oneshot(put(&friend, &org))
            .await
            .unwrap()
            .status(),
        400
    );
    org["groups"][1]["members"] = json!([]);
    assert_eq!(
        api.clone()
            .oneshot(put(&friend, &org))
            .await
            .unwrap()
            .status(),
        200
    );
    let friend_view = body(api.clone().oneshot(get(&friend)).await.unwrap()).await;
    assert_eq!(friend_view["groups"][0]["name"], "Friend's group");
    assert_eq!(friend_view["groups"][0]["members"], json!([1]));
    assert_eq!(body(api.clone().oneshot(get(&owner)).await.unwrap()).await, saved);
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant", [])?;
        Ok(())
    })
    .await
    .unwrap();
    let revoked = body(api.clone().oneshot(get(&friend)).await.unwrap()).await;
    assert_eq!(revoked["order"], json!([]));
    assert_eq!(revoked["groups"][0]["members"], json!([]));
    let deleted = json!({"revision":1,"order":[],"groups":[]});
    assert_eq!(
        api.clone()
            .oneshot(put(&owner, &deleted))
            .await
            .unwrap()
            .status(),
        200
    );
    let party = body(
        api.oneshot(
            Request::get("/api/party")
                .header("cookie", format!("sroster_session={owner}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap(),
    )
    .await;
    assert_eq!(party["members"].as_array().unwrap().len(), 2);
}
