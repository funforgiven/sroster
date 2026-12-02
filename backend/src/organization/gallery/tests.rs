use crate::{auth, db::App, router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::{Request, StatusCode}};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::{net::{TcpListener, TcpStream}, task::JoinHandle};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{Message, client::IntoClientRequest}};
use tower::ServiceExt;
use uuid::Uuid;

async fn call(app: &App, method: &str, path: &str, session: Option<&str>, payload: Value) -> (StatusCode, Value) {
    scoped_call(app, method, path, session, None, payload).await
}

async fn scoped_call(
    app: &App, method: &str, path: &str, session: Option<&str>, scope: Option<&str>, payload: Value,
) -> (StatusCode, Value) {
    let mut request = Request::builder().method(method).uri(path)
        .header("origin", "http://localhost:8000").header("content-type", "application/json");
    if let Some(session) = session {
        request = request.header("cookie", format!("sroster_session={session}"))
            .header("x-csrf-token", "fixture-csrf");
    }
    if let Some(scope) = scope {
        request = request.header("x-sroster-cache-scope", scope);
    }
    let response = router(app.clone()).oneshot(request.body(Body::from(payload.to_string())).unwrap()).await.unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), 256_000).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

async fn owner_session(app: &App) -> String {
    let session = auth::random();
    let hash = auth::digest(&session);
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)", [hash])?;
        Ok(())
    }).await.unwrap();
    session
}

type LayoutSocket = WebSocketStream<MaybeTlsStream<TcpStream>>;

async fn watch_view(app: &App, session: &str, view: &Value) -> (LayoutSocket, JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = router(app.clone());
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
    request.headers_mut().insert("origin", app.origin.parse().unwrap());
    request.headers_mut().insert("cookie", format!("sroster_session={session}").parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    let subscription = json!({"type":"subscribe","views":[view]});
    socket.send(Message::Text(subscription.to_string().into())).await.unwrap();
    (socket, server)
}

async fn watch_layout(app: &App, session: &str, surface: &str) -> (LayoutSocket, JoinHandle<()>) {
    watch_view(app, session, &json!({"topic":"layout_settings","surface":surface})).await
}

async fn view_frame(socket: &mut LayoutSocket, view: &Value) -> Value {
    tokio::time::timeout(Duration::from_secs(3), async {
        while let Some(Ok(Message::Text(text))) = socket.next().await {
            let frame: Value = serde_json::from_str(text.as_str()).unwrap();
            if frame["type"] == "view" {
                assert_eq!(&frame["view"], view);
                return frame["data"].clone();
            }
        }
        panic!("layout view closed before sending its settings");
    }).await.unwrap()
}

async fn layout_frame(socket: &mut LayoutSocket, surface: &str) -> Value {
    view_frame(socket, &json!({"topic":"layout_settings","surface":surface})).await
}

const GALLERY: &str = "/api/layout-gallery";
const OVERVIEW: &str = "/api/preferences/overview-layouts";
const ROSTER: &str = "/api/roster/layouts";

#[tokio::test]
async fn live_gallery_follows_publication_changes_without_leaking_link_only_cards() {
    async fn frame(socket: &mut LayoutSocket) -> Value {
        let message = tokio::time::timeout(Duration::from_secs(3), socket.next())
            .await.unwrap().unwrap().unwrap();
        serde_json::from_str(message.to_text().unwrap()).unwrap()
    }

    let (_tmp, app, friend) = fixture().await;
    let owner = owner_session(&app).await;
    let preset = call(&app, "GET", OVERVIEW, Some(&owner), Value::Null).await.1["preset"].clone();
    let source = Uuid::new_v4();
    let (status, saved) = call(&app, "PUT", OVERVIEW, Some(&owner), json!({
        "revision":0,"defaults":{"computer":source,"phone":null},"overrides":[],
        "layouts":[{"id":source,"name":"Personal arrangement","devices":preset["devices"]}],
    })).await;
    assert_eq!(status, 200);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = router(app.clone());
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let connect = |path: &str, session: Option<&str>| {
        let mut request = format!("ws://{address}{path}").into_client_request().unwrap();
        request.headers_mut().insert("origin", app.origin.parse().unwrap());
        if let Some(token) = session {
            request.headers_mut().insert("cookie", format!("sroster_session={token}").parse().unwrap());
        }
        connect_async(request)
    };
    let (mut browse, _) = connect(&format!("{GALLERY}/live?surface=overview&device=computer&offset=0"), None).await.unwrap();
    assert_eq!(frame(&mut browse).await, json!({"entries":[],"next_offset":null}));
    let (status, published) = call(&app, "POST", GALLERY, Some(&owner), json!({
        "source":source,"surface":"overview","device":"computer","title":"Shared board",
        "author":"Player","visibility":"public",
    })).await;
    assert_eq!(status, 201);
    let first_page = frame(&mut browse).await;
    assert_eq!(first_page, call(&app, "GET", GALLERY, None, Value::Null).await.1);
    let id = published["id"].as_str().unwrap();
    let path = format!("{GALLERY}/{id}");
    let stream = format!("{GALLERY}/publication/live?id={id}");
    let (mut guest_preview, _) = connect(&stream, None).await.unwrap();
    let (mut friend_preview, _) = connect(&stream, Some(&friend)).await.unwrap();
    assert_eq!(frame(&mut guest_preview).await, first_page["entries"][0]);
    assert_eq!(frame(&mut friend_preview).await, first_page["entries"][0]);

    assert_eq!(call(&app, "PUT", &format!("{path}/like"), Some(&friend), json!({"liked":true})).await.0, 200);
    assert_eq!(frame(&mut browse).await["entries"][0]["likes"], 1);
    assert_eq!(frame(&mut guest_preview).await["liked"], false);
    assert_eq!(frame(&mut friend_preview).await["liked"], true);
    assert_eq!(call(&app, "PUT", &format!("{path}/use"), Some(&friend), Value::Null).await.0, 200);
    assert_eq!(frame(&mut browse).await["entries"][0]["uses"], 1);
    assert_eq!(frame(&mut guest_preview).await["in_use"], false);
    assert_eq!(frame(&mut friend_preview).await["in_use"], true);

    let read_scope = async |session: &str| {
        let session = call(&app, "GET", "/api/session", Some(session), Value::Null).await.1;
        session["cache_scope"].as_str().unwrap().to_owned()
    };
    let friend_scope = read_scope(&friend).await;
    let owner_scope = read_scope(&owner).await;
    let second_owner = owner_session(&app).await;
    let browse_path = format!("{GALLERY}?surface=overview&device=computer");
    let browse_stream = format!("{GALLERY}/live?surface=overview&device=computer");
    for (http, socket) in [(&browse_path, &browse_stream), (&path, &stream)] {
        let guest = call(&app, "GET", http, None, Value::Null).await.1;
        let member = scoped_call(&app, "GET", http, Some(&friend), Some(&friend_scope), Value::Null).await;
        assert_eq!(member.0, StatusCode::OK);
        assert_ne!(guest, member.1);
        let (mut binding, _) = connect(&format!("{socket}&cache_scope={friend_scope}"), Some(&friend)).await.unwrap();
        assert_eq!(frame(&mut binding).await, member.1);
        for cookie in [&owner, &friend] {
            let (mut anonymous, _) = connect(&format!("{socket}&cache_scope=guest"), Some(cookie)).await.unwrap();
            assert_eq!(frame(&mut anonymous).await, guest);
        }
        for (cookie, expected, status) in [
            (Some(owner.as_str()), friend_scope.as_str(), StatusCode::CONFLICT),
            (Some(second_owner.as_str()), owner_scope.as_str(), StatusCode::CONFLICT),
            (None, owner_scope.as_str(), StatusCode::UNAUTHORIZED),
        ] {
            assert_eq!(scoped_call(&app, "GET", http, cookie, Some(expected), Value::Null).await.0, status);
            let error = connect(&format!("{socket}&cache_scope={expected}"), cookie)
                .await.err().expect("scoped gallery handshake rejected");
            assert!(matches!(error, tokio_tungstenite::tungstenite::Error::Http(response)
                if response.status() == status));
        }
    }
    let (_, guest_page) = scoped_call(&app, "GET", &format!("{browse_path}&cache_scope=guest"), Some(&owner),
        None, Value::Null).await;
    assert_eq!(guest_page["entries"][0]["mine"], false);
    assert_eq!(scoped_call(&app, "PUT", &format!("{path}/like"), Some(&friend), Some(&owner_scope),
        json!({"liked":false})).await.0, StatusCode::CONFLICT);
    assert_eq!(call(&app, "GET", &path, Some(&friend), Value::Null).await.1["liked"], true);
    let (mut scoped_preview, _) = connect(&format!("{stream}&cache_scope={friend_scope}"), Some(&friend)).await.unwrap();
    assert_eq!(frame(&mut scoped_preview).await["in_use"], true);

    let mut source_edit = saved["settings"].clone();
    source_edit["layouts"][0]["devices"]["computer"][0]["visible"] = json!(false);
    assert_eq!(call(&app, "PUT", OVERVIEW, Some(&owner), source_edit).await.0, 200);
    let updated = frame(&mut guest_preview).await;
    assert_eq!(updated["board"]["blocks"][0]["visible"], false);
    assert_eq!(frame(&mut browse).await["entries"][0], updated);
    assert_eq!(frame(&mut friend_preview).await["board"], updated["board"]);
    assert_eq!(frame(&mut scoped_preview).await["board"], updated["board"]);

    let friend_hash = auth::digest(&friend);
    app.db(move |db| {
        db.execute("UPDATE web_sessions SET expires=unixepoch() WHERE digest=?1", [friend_hash])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(call(&app, "PUT", &path, Some(&owner), json!({
        "revision":updated["revision"],"title":"Shared board","author":"Player","visibility":"link",
    })).await.0, 200);
    assert_eq!(frame(&mut browse).await["entries"], json!([]));
    let link = frame(&mut guest_preview).await;
    assert_eq!(link["visibility"], "link");
    assert_eq!(link, call(&app, "GET", &path, None, Value::Null).await.1);
    let mut signed_out = frame(&mut friend_preview).await;
    if signed_out["visibility"] == "public" {
        assert_eq!(signed_out["liked"], false);
        assert_eq!(signed_out["in_use"], false);
        signed_out = frame(&mut friend_preview).await;
    }
    assert_eq!(signed_out, link);
    let close = tokio::time::timeout(Duration::from_secs(3), scoped_preview.next())
        .await.unwrap().unwrap().unwrap();
    assert!(matches!(close, Message::Close(Some(close))
        if close.code == tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode::Policy));
    assert_eq!(scoped_call(&app, "GET", &path, Some(&friend), Some(&friend_scope), Value::Null).await.0,
        StatusCode::UNAUTHORIZED);

    assert_eq!(call(&app, "DELETE", &path, Some(&owner), Value::Null).await.0, 204);
    assert_eq!(frame(&mut guest_preview).await, Value::Null);
    assert_eq!(frame(&mut friend_preview).await, Value::Null);
    assert_eq!(call(&app, "GET", &path, None, Value::Null).await.0, 404);
    let (mut reconnect, _) = connect(&stream, None).await.unwrap();
    assert_eq!(frame(&mut reconnect).await, Value::Null);
    server.abort();
}

#[tokio::test]
async fn publication_preview_is_owned_device_specific_and_rejects_a_changed_board() {
    let (_tmp, app, friend) = fixture().await;
    let owner = owner_session(&app).await;
    let preset = call(&app, "GET", OVERVIEW, Some(&owner), Value::Null).await.1["preset"].clone();
    let source = Uuid::new_v4();
    let mut layout = json!({
        "id":source,"name":"Personal layout","devices":preset["devices"],"grid":preset["grid"],
    });
    layout["grid"]["phone"]["mode"] = json!("advanced");
    let (status, saved) = call(&app, "PUT", OVERVIEW, Some(&owner), json!({
        "revision":0,"defaults":{"computer":source,"phone":null},"overrides":[],"layouts":[layout],
    })).await;
    assert_eq!(status, 200);
    let computer_path = format!("{GALLERY}/preview?source={source}&surface=overview&device=computer");
    let phone_path = format!("{GALLERY}/preview?source={source}&surface=overview&device=phone");
    assert_eq!(call(&app, "GET", &phone_path, None, Value::Null).await.0, 401);
    assert_eq!(call(&app, "GET", &phone_path, Some(&friend), Value::Null).await.0, 404);
    let wrong_surface = format!("{GALLERY}/preview?source={source}&surface=roster&device=phone");
    assert_eq!(call(&app, "GET", &wrong_surface, Some(&owner), Value::Null).await.0, 404);
    let (status, computer) = call(&app, "GET", &computer_path, Some(&owner), Value::Null).await;
    assert_eq!(status, 200);
    assert_eq!(computer["board"], json!({"blocks":preset["devices"]["computer"]}));
    let (status, phone) = call(&app, "GET", &phone_path, Some(&owner), Value::Null).await;
    assert_eq!(status, 200);
    assert_eq!(phone["device"], "phone");
    assert_eq!(phone["surface"], "overview");
    assert_eq!(phone["board"]["grid"]["mode"], "advanced");
    assert_ne!(phone["source_version"], computer["source_version"]);
    assert!(!phone.to_string().contains("Personal layout"));
    assert!(phone.get("source").is_none());
    assert_eq!(phone["publication"], Value::Null);
    let view = json!({"topic":"layout_publication_preview","surface":"overview","source":source,"device":"phone"});
    let (mut owner_socket, owner_server) = watch_view(&app, &owner, &view).await;
    let (mut friend_socket, friend_server) = watch_view(&app, &friend, &view).await;
    assert_eq!(view_frame(&mut owner_socket, &view).await, phone);
    assert_eq!(view_frame(&mut friend_socket, &view).await, Value::Null);

    let mut edit = saved["settings"].clone();
    edit["layouts"][0]["devices"]["phone"][0]["visible"] = json!(false);
    assert_eq!(call(&app, "PUT", OVERVIEW, Some(&owner), edit).await.0, 200);
    let changed_preview = view_frame(&mut owner_socket, &view).await;
    assert_ne!(changed_preview["source_version"], phone["source_version"]);
    let publish = |device: &str, version: &Value| json!({
        "source":source,"surface":"overview","device":device,"title":"Shared board","author":"Player",
        "visibility":"public","source_version":version,
    });
    assert_eq!(call(&app, "POST", GALLERY, Some(&owner), publish("phone", &phone["source_version"])).await.0, 409);
    assert_eq!(call(&app, "GET", &format!("{GALLERY}/mine"), Some(&owner), Value::Null).await.1["entries"], json!([]));

    let (status, completed) = call(&app, "POST", GALLERY, Some(&owner),
        publish("computer", &computer["source_version"])).await;
    assert_eq!(status, 201);
    assert_eq!(completed["board"], computer["board"]);
    let refreshed = call(&app, "GET", &phone_path, Some(&owner), Value::Null).await.1;
    assert_ne!(refreshed["source_version"], phone["source_version"]);
    assert_eq!(refreshed["board"]["blocks"][0]["visible"], false);
    let (status, completed) = call(&app, "POST", GALLERY, Some(&owner),
        publish("phone", &refreshed["source_version"])).await;
    assert_eq!(status, 201);
    assert_eq!(completed["board"], refreshed["board"]);
    assert!(completed.get("source_version").is_none());
    let published_preview = view_frame(&mut owner_socket, &view).await;
    assert_eq!(published_preview, call(&app, "GET", &phone_path, Some(&owner), Value::Null).await.1);
    assert_eq!(published_preview["publication"]["id"], completed["id"]);
    let id = completed["id"].as_str().unwrap();
    let public_path = format!("{GALLERY}/{id}");
    let published_revision = published_preview["publication"]["revision"].as_i64().unwrap();
    let (status, _) = call(&app, "PUT", &public_path, Some(&owner), json!({
        "revision":published_revision,"title":"Author's phone layout","author":"Player","visibility":"link",
    })).await;
    assert_eq!(status, 200);
    let newer = view_frame(&mut owner_socket, &view).await;
    assert_eq!(newer["publication"]["visibility"], "link");
    assert_eq!(newer["publication"]["revision"], published_revision + 1);
    let stale_delete = format!("{public_path}?revision={published_revision}");
    assert_eq!(call(&app, "DELETE", &stale_delete, Some(&friend), Value::Null).await.0, 404);
    assert_eq!(call(&app, "DELETE", &stale_delete, Some(&owner), Value::Null).await.0, 409);
    let current_delete = format!("{public_path}?revision={}", published_revision + 1);
    assert_eq!(call(&app, "DELETE", &current_delete, Some(&owner), Value::Null).await.0, 204);
    assert_eq!(view_frame(&mut owner_socket, &view).await["publication"], Value::Null);

    let mut removed = call(&app, "GET", OVERVIEW, Some(&owner), Value::Null).await.1["settings"].clone();
    removed["defaults"]["computer"] = Value::Null;
    removed["layouts"] = json!([]);
    assert_eq!(call(&app, "PUT", OVERVIEW, Some(&owner), removed).await.0, 200);
    assert_eq!(view_frame(&mut owner_socket, &view).await, Value::Null);
    assert_eq!(call(&app, "GET", &phone_path, Some(&owner), Value::Null).await.0, 404);
    owner_server.abort();
    friend_server.abort();
}

#[tokio::test]
async fn overview_publication_follows_the_author_without_exposing_other_settings() {
    let (_tmp, app, friend) = fixture().await;
    let owner = owner_session(&app).await;
    let original = call(&app, "GET", OVERVIEW, Some(&owner), Value::Null).await.1;
    let source = Uuid::new_v4();
    let personal = Uuid::new_v4();
    let mut author = json!({"revision":0,"defaults":{"computer":source,"phone":null},"overrides":[],
        "layouts":[{"id":source,"name":"Private arrangement title","devices":original["preset"]["devices"]}]});
    let other = json!({"revision":0,"defaults":{"computer":personal,"phone":personal},
        "layouts":[{"id":personal,"name":"Personal","devices":original["preset"]["devices"]}],
        "overrides":[{"character_id":1,"device":"phone","layout":personal}]});
    assert_eq!(call(&app,"PUT",OVERVIEW,Some(&owner),author.clone()).await.0, 200);
    assert_eq!(call(&app,"PUT",OVERVIEW,Some(&friend),other).await.0, 200);
    let proposal = json!({"source":source,"surface":"overview","device":"computer","title":"Field layout",
        "author":"Blade fan","visibility":"link"});
    assert_eq!(call(&app,"POST",GALLERY,None,proposal.clone()).await.0, 401);
    assert_eq!(call(&app,"POST",GALLERY,Some(&friend),proposal.clone()).await.0, 404);
    let (status, shared) = call(&app,"POST",GALLERY,Some(&owner),proposal.clone()).await;
    assert_eq!(status, 201);
    let detail = format!("{GALLERY}/{}", shared["id"].as_str().unwrap());
    let use_path = format!("{detail}/use");
    let like_path = format!("{detail}/like");
    assert_eq!(call(&app,"POST",GALLERY,Some(&owner),proposal.clone()).await.0, 409);
    assert_eq!(call(&app,"GET",GALLERY,None,Value::Null).await.1["entries"],json!([]));
    let preview = call(&app,"GET",&detail,None,Value::Null).await.1;
    assert_eq!(preview["board"],json!({"blocks":author["layouts"][0]["devices"]["computer"]}));
    assert!(preview["source"].is_null());
    assert!(!preview.to_string().contains("Private arrangement title"));
    assert_eq!(preview["author"], "Blade fan");
    assert_eq!(preview["mine"], false);
    assert_eq!(call(&app,"GET","/api/layout-gallery/mine",Some(&friend),Value::Null).await.1["entries"],json!([]));
    let change = json!({"revision":shared["revision"],"title":"Field layout","author":"Blade fan","visibility":"public"});
    assert_eq!(call(&app,"PUT",&detail,Some(&friend),change.clone()).await.0, 404);
    assert_eq!(call(&app,"DELETE",&detail,Some(&friend),Value::Null).await.0, 404);
    assert_eq!(call(&app,"PUT",&detail,Some(&owner),change.clone()).await.0, 200);
    assert_eq!(call(&app,"PUT",&detail,Some(&owner),change).await.0, 409);
    let list = call(&app,"GET","/api/layout-gallery?device=computer&sort=newest",None,Value::Null).await.1;
    assert_eq!(list["entries"][0]["id"], shared["id"]);
    assert_eq!(call(&app,"GET","/api/layout-gallery?device=phone",None,Value::Null).await.1["entries"],json!([]));
    assert_eq!(call(&app,"PUT",&use_path,Some(&owner),Value::Null).await.0, 400);
    let missing_csrf = Request::put(like_path.as_str()).header("cookie",format!("sroster_session={friend}"))
        .header("content-type","application/json").body(Body::from(r#"{"liked":true}"#)).unwrap();
    assert_eq!(router(app.clone()).oneshot(missing_csrf).await.unwrap().status(),403);
    let (mut socket, server) = watch_layout(&app, &friend, "overview").await;
    assert_eq!(layout_frame(&mut socket, "overview").await,
        call(&app,"GET",OVERVIEW,Some(&friend),Value::Null).await.1);
    for _ in 0..2 {
        let state = call(&app,"PUT",&use_path,Some(&friend),Value::Null).await.1;
        assert_eq!((state["uses"].as_i64(),state["in_use"].as_bool()),(Some(1),Some(true)));
        let state = call(&app,"PUT",&like_path,Some(&friend),json!({"liked":true})).await.1;
        assert_eq!((state["likes"].as_i64(),state["liked"].as_bool()),(Some(1),Some(true)));
    }
    let friend_layout = call(&app,"GET",OVERVIEW,Some(&friend),Value::Null).await.1;
    assert_eq!(layout_frame(&mut socket, "overview").await, friend_layout);
    assert_eq!(friend_layout["settings"]["defaults"],json!({"computer":null,"phone":personal}));
    assert_eq!(friend_layout["settings"]["overrides"],json!([{"character_id":1,"device":"phone","layout":personal}]));
    assert_eq!(friend_layout["adoptions"]["computer"]["id"],shared["id"]);
    assert!(friend_layout["adoptions"]["phone"].is_null());
    assert_eq!(friend_layout["settings"]["layouts"].as_array().unwrap().len(),1);
    assert_eq!(call(&app,"POST",GALLERY,Some(&friend),json!({
        "source":shared["id"],"surface":"overview","device":"computer","title":"Clone","author":"Peer","visibility":"public",
    })).await.0,404);

    author["revision"] = json!(1);
    author["layouts"][0]["devices"]["computer"][0]["tiles"][0]["visible"] = json!(false);
    assert_eq!(call(&app,"PUT",OVERVIEW,Some(&owner),author.clone()).await.0,200);
    let incoming = call(&app,"GET",OVERVIEW,Some(&friend),Value::Null).await.1;
    assert_eq!(layout_frame(&mut socket, "overview").await, incoming);
    assert_eq!(incoming["adoptions"]["computer"]["board"]["blocks"][0]["tiles"][0]["visible"],false);
    assert_eq!(incoming["adoptions"]["computer"]["revision"],3);
    assert_eq!(incoming["settings"]["revision"],friend_layout["settings"]["revision"]);
    assert_eq!(call(&app,"PUT",&detail,Some(&owner),json!({
        "revision":3,"title":"Field layout","author":"Blade fan","visibility":"link",
    })).await.0,200);
    assert_eq!(layout_frame(&mut socket, "overview").await["adoptions"]["computer"]["revision"], 4);
    assert_eq!(call(&app,"GET",GALLERY,None,Value::Null).await.1["entries"],json!([]));
    assert_eq!(call(&app,"GET",&detail,None,Value::Null).await.1["id"],shared["id"]);
    assert_eq!(call(&app,"PUT",&like_path,Some(&friend),json!({"liked":false})).await.1["likes"],0);
    assert_eq!(call(&app,"DELETE",&use_path,Some(&friend),Value::Null).await.0,204);
    let stopped = call(&app,"GET",OVERVIEW,Some(&friend),Value::Null).await.1;
    assert_eq!(layout_frame(&mut socket, "overview").await, stopped);
    assert!(stopped["adoptions"]["computer"].is_null());
    assert!(stopped["settings"]["defaults"]["computer"].is_null());
    assert_eq!(call(&app,"PUT",&use_path,Some(&friend),Value::Null).await.0,200);
    assert_eq!(layout_frame(&mut socket, "overview").await["adoptions"]["computer"]["id"], shared["id"]);
    assert_eq!(call(&app,"PUT",&like_path,Some(&friend),json!({"liked":true})).await.0,200);
    author["revision"] = json!(2);
    author["layouts"] = json!([]);
    author["defaults"]["computer"] = Value::Null;
    assert_eq!(call(&app,"PUT",OVERVIEW,Some(&owner),author).await.0,200);
    assert_eq!(call(&app,"GET",&detail,None,Value::Null).await.0,404);
    let withdrawn = layout_frame(&mut socket, "overview").await;
    assert!(withdrawn["adoptions"]["computer"].is_null());
    assert_eq!(withdrawn["settings"]["defaults"]["phone"], personal.to_string());
    assert_eq!(withdrawn, call(&app,"GET",OVERVIEW,Some(&friend),Value::Null).await.1);
    app.db(|db| {
        let count: i64 = db.query_row("SELECT count(*) FROM layout_gallery_likes", [], |row| row.get(0))?;
        assert_eq!(count,0);
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    let revoked = layout_frame(&mut socket, "overview").await;
    assert_eq!(revoked["settings"]["overrides"], json!([]));
    assert_eq!(revoked, call(&app,"GET",OVERVIEW,Some(&friend),Value::Null).await.1);
    server.abort();
}

#[tokio::test]
async fn older_overview_publications_keep_tile_order_and_follow_one_devices_source() {
    let (_tmp, app, friend) = fixture().await;
    let owner = owner_session(&app).await;
    let preset = call(&app, "GET", OVERVIEW, Some(&owner), Value::Null).await.1;
    let source = Uuid::new_v4();
    let mut devices = preset["preset"]["devices"].clone();
    let now = devices["computer"][0]["tiles"].as_array_mut().unwrap();
    now.retain(|tile| !matches!(tile["kind"].as_str(), Some("hp_vitals" | "mp_vitals" | "xp_percent" | "gold" | "job")));
    now.reverse();
    now[0]["visible"] = json!(true);
    let old_now = now.clone();
    let pace = devices["computer"][2]["tiles"].as_array_mut().unwrap();
    pace.retain(|tile| !matches!(tile["kind"].as_str(), Some("xp_percent_per_hour" | "level_eta_seconds"
        | "botting_seconds" | "session_deaths" | "gold_today")));
    pace.rotate_right(1);
    pace[0]["visible"] = json!(true);
    let old_pace = pace.clone();
    let legacy = json!({"blocks":devices["computer"]});
    let (status, saved) = call(&app, "PUT", OVERVIEW, Some(&owner), json!({
        "revision":0, "layouts":[{"id":source,"name":"Private board","devices":devices}],
        "defaults":{"computer":source,"phone":source}, "overrides":[],
    })).await;
    assert_eq!(status, 200);
    let canonical = json!({"blocks":saved["settings"]["layouts"][0]["devices"]["computer"]});
    let now = canonical["blocks"][0]["tiles"].as_array().unwrap();
    let pace = canonical["blocks"][2]["tiles"].as_array().unwrap();
    assert_eq!(&now[..old_now.len()], old_now.as_slice());
    assert_eq!(&pace[..old_pace.len()], old_pace.as_slice());
    assert!(now[old_now.len()..].iter().chain(&pace[old_pace.len()..]).all(|tile| tile["visible"] == false));

    let publish = |device: &str| json!({"source":source,"surface":"overview","device":device,
        "title":"Shared Overview","author":"Peer","visibility":"public"});
    let (status, computer) = call(&app, "POST", GALLERY, Some(&owner), publish("computer")).await;
    assert_eq!(status, 201);
    let (status, phone) = call(&app, "POST", GALLERY, Some(&owner), publish("phone")).await;
    assert_eq!(status, 201);
    let id = computer["id"].as_str().unwrap().to_owned();
    let detail = format!("{GALLERY}/{id}");
    let phone_detail = format!("{GALLERY}/{}", phone["id"].as_str().unwrap());
    app.db(move |db| {
        db.execute("UPDATE layout_gallery SET board=?1 WHERE id=?2", [legacy.to_string(), id])?;
        Ok(())
    }).await.unwrap();

    let browse = call(&app, "GET", &format!("{GALLERY}?device=computer"), None, Value::Null).await;
    assert_eq!(browse.0, 200);
    assert_eq!(browse.1["entries"][0]["board"], canonical);
    let guest = call(&app, "GET", &detail, None, Value::Null).await.1;
    assert_eq!(guest["board"], canonical);
    assert_eq!(guest["revision"], computer["revision"]);
    let use_path = format!("{detail}/use");
    assert_eq!(call(&app, "PUT", &use_path, Some(&friend), Value::Null).await.0, 200);
    let adopted = call(&app, "GET", OVERVIEW, Some(&friend), Value::Null).await.1;
    assert_eq!(adopted["adoptions"]["computer"]["board"], canonical);
    assert!(adopted["adoptions"]["phone"].is_null());

    let (status, unchanged) = call(&app, "PUT", OVERVIEW, Some(&owner), saved["settings"].clone()).await;
    assert_eq!(status, 200);
    assert_eq!(call(&app, "GET", &detail, None, Value::Null).await.1["revision"], computer["revision"]);
    let mut edited = unchanged["settings"].clone();
    let blocks = &mut edited["layouts"][0]["devices"]["computer"];
    blocks[0]["tiles"].as_array_mut().unwrap().swap(0, 1);
    blocks[2]["tiles"][0]["visible"] = json!(false);
    let revised_board = json!({"blocks":blocks});
    assert_eq!(call(&app, "PUT", OVERVIEW, Some(&owner), edited).await.0, 200);
    let revised = call(&app, "GET", OVERVIEW, Some(&friend), Value::Null).await.1;
    assert_eq!(revised["adoptions"]["computer"]["board"], revised_board);
    assert_eq!(revised["adoptions"]["computer"]["revision"], json!(computer["revision"].as_i64().unwrap() + 1));
    assert_eq!(revised["settings"], adopted["settings"]);
    let phone_preview = call(&app, "GET", &phone_detail, None, Value::Null).await.1;
    assert_eq!(phone_preview["revision"], phone["revision"]);
    assert_eq!(phone_preview["board"], phone["board"]);
}

#[tokio::test]
async fn advanced_overview_geometry_follows_the_published_device_and_survives_older_writes() {
    fn cell<'a>(board: &'a Value, kind: &str) -> &'a Value {
        board["blocks"].as_array().unwrap().iter().find(|cell| cell["kind"] == kind).unwrap()
    }

    let (_tmp, app, friend) = fixture().await;
    let owner = owner_session(&app).await;
    let preset = call(&app, "GET", OVERVIEW, Some(&owner), Value::Null).await.1["preset"].clone();
    let source = Uuid::new_v4();
    let (status, created) = call(&app, "PUT", OVERVIEW, Some(&owner), json!({
        "revision":0,"defaults":{"computer":source,"phone":null},"overrides":[],
        "layouts":[{"id":source,"name":"My Overview","devices":preset["devices"]}],
    })).await;
    assert_eq!(status, 200);
    let grid = &created["settings"]["layouts"][0]["grid"];
    assert_eq!(grid, &preset["grid"]);
    assert_eq!(cell(&grid["phone"], "now")["width"], 12);
    let mut edit = created["settings"].clone();
    edit["layouts"][0]["grid"]["computer"]["mode"] = json!("advanced");
    let now = &mut edit["layouts"][0]["grid"]["computer"]["blocks"][0];
    assert_eq!(now["kind"], "now");
    now["y"] = json!(8);
    now["height"] = json!(5);
    assert_eq!(call(&app, "PUT", OVERVIEW, Some(&owner), edit.clone()).await.0, 400);
    edit["placement"] = json!({"layout":source,"device":"computer","kind":"now"});
    let (status, placed) = call(&app, "PUT", OVERVIEW, Some(&owner), edit).await;
    assert_eq!(status, 200);
    let grid = &placed["settings"]["layouts"][0]["grid"];
    assert_eq!(cell(&grid["computer"], "now")["y"], 8);
    assert_eq!(cell(&grid["computer"], "map")["y"], 13);
    assert_eq!(grid["phone"], preset["grid"]["phone"]);
    assert!(placed["settings"].get("placement").is_none());

    let (status, publication) = call(&app, "POST", GALLERY, Some(&owner), json!({
        "source":source,"surface":"overview","device":"computer","title":"Wide Overview",
        "author":"Peer","visibility":"public",
    })).await;
    assert_eq!(status, 201);
    assert_eq!(publication["board"]["grid"], grid["computer"]);
    let detail = format!("{GALLERY}/{}", publication["id"].as_str().unwrap());
    assert_eq!(call(&app, "PUT", &format!("{detail}/use"), Some(&friend), Value::Null).await.0, 200);
    let mut legacy_write = placed["settings"].clone();
    let layout = &mut legacy_write["layouts"][0];
    layout.as_object_mut().unwrap().remove("grid");
    layout["devices"]["computer"][0]["visible"] = json!(false);
    let (status, hidden) = call(&app, "PUT", OVERVIEW, Some(&owner), legacy_write).await;
    assert_eq!(status, 200);
    let current = &hidden["settings"]["layouts"][0]["grid"]["computer"];
    assert_eq!(current["mode"], "advanced");
    assert_eq!(cell(current, "now")["visible"], false);
    assert_eq!(cell(current, "now")["height"], 5);
    let adopted = call(&app, "GET", OVERVIEW, Some(&friend), Value::Null).await.1;
    assert_eq!(adopted["adoptions"]["computer"]["board"]["grid"], *current);
    assert!(adopted["adoptions"]["phone"].is_null());
    let guest = call(&app, "GET", &detail, None, Value::Null).await.1;
    assert_eq!(guest["board"], adopted["adoptions"]["computer"]["board"]);
    assert_eq!(guest["revision"], json!(publication["revision"].as_i64().unwrap() + 1));
}

#[tokio::test]
async fn publishing_and_selecting_a_roster_phone_board_has_independent_scope() {
    let (_tmp, app, friend) = fixture().await;
    let owner = owner_session(&app).await;
    let preset = call(&app,"GET",ROSTER,Some(&owner),Value::Null).await.1["preset"].clone();
    let id = Uuid::new_v4();
    let mut owned = json!({"revision":0,"selected":id,"defaults":{"computer":id,"phone":id},
        "live_hidden":{"computer":false,"phone":true},"layouts":[{"id":id,"name":"Personal layout",
        "devices":preset["devices"],"grid":preset["grid"]}]});
    owned["layouts"][0]["grid"]["phone"]["mode"] = json!("advanced");
    assert_eq!(call(&app,"PUT",ROSTER,Some(&owner),owned.clone()).await.0,200);
    let (status, preview) = call(&app, "GET", &format!("{GALLERY}/preview?source={id}&surface=roster&device=phone"),
        Some(&owner), Value::Null).await;
    assert_eq!(status, 200);
    assert_eq!(preview["board"], json!({"blocks":owned["layouts"][0]["devices"]["phone"],
        "grid":owned["layouts"][0]["grid"]["phone"]}));
    let (status, entry) = call(&app,"POST",GALLERY,Some(&owner),json!({
        "source":id,"surface":"roster","device":"phone","title":"Wide roster","author":"Peer","visibility":"public",
        "source_version":preview["source_version"],
    })).await;
    assert_eq!(status,201);
    assert_eq!(entry["board"],json!({"blocks":owned["layouts"][0]["devices"]["phone"],"grid":owned["layouts"][0]["grid"]["phone"]}));
    assert!(entry["board"]["live_hidden"].is_null());
    let detail = format!("{GALLERY}/{}",entry["id"].as_str().unwrap());
    let use_path = format!("{detail}/use");
    let (mut socket, server) = watch_layout(&app, &friend, "roster").await;
    assert!(layout_frame(&mut socket, "roster").await["adoptions"]["phone"].is_null());
    assert_eq!(call(&app,"PUT",&use_path,Some(&friend),Value::Null).await.0,200);
    assert_eq!(call(&app,"GET","/api/layout-gallery?surface=roster&device=phone&sort=used",None,Value::Null)
        .await.1["entries"][0]["uses"],1);
    let receiving = call(&app,"GET",ROSTER,Some(&friend),Value::Null).await.1;
    assert_eq!(layout_frame(&mut socket, "roster").await, receiving);
    assert_eq!(receiving["adoptions"]["phone"]["id"],entry["id"]);
    assert!(receiving["adoptions"]["computer"].is_null());
    assert!(call(&app,"GET",OVERVIEW,Some(&friend),Value::Null).await.1["adoptions"]["phone"].is_null());
    assert_eq!(call(&app,"PUT",&detail,Some(&owner),json!({"revision":entry["revision"],
        "title":"Updated phone title","author":"Peer","visibility":"link"})).await.0,200);
    let renamed = layout_frame(&mut socket, "roster").await;
    assert_eq!(renamed["adoptions"]["phone"]["title"], "Updated phone title");
    assert_eq!(renamed["adoptions"]["phone"]["board"], receiving["adoptions"]["phone"]["board"]);
    let mut replace = receiving["settings"].clone();
    replace["layouts"] = json!([{"id":id,"name":"Peer's own board","devices":preset["devices"],"grid":preset["grid"]}]);
    replace["defaults"]["phone"] = json!(id);
    let replaced = call(&app,"PUT",ROSTER,Some(&friend),replace).await;
    assert_eq!(replaced.0,200);
    assert!(replaced.1["adoptions"]["phone"].is_null());
    assert_eq!(layout_frame(&mut socket, "roster").await, replaced.1);
    assert_eq!(call(&app,"GET",&detail,None,Value::Null).await.1["uses"],0);
    assert_eq!(call(&app,"PUT",&use_path,Some(&friend),Value::Null).await.0,200);
    assert_eq!(layout_frame(&mut socket, "roster").await["adoptions"]["phone"]["id"], entry["id"]);
    assert_eq!(call(&app,"DELETE",&detail,Some(&owner),Value::Null).await.0,204);
    assert_eq!(call(&app,"GET",&detail,None,Value::Null).await.0,404);
    let fallback = layout_frame(&mut socket, "roster").await;
    assert_eq!(fallback["adoptions"]["phone"], Value::Null);
    assert_eq!(fallback["settings"]["defaults"]["phone"], Value::Null);
    assert_eq!(fallback, call(&app,"GET",ROSTER,Some(&friend),Value::Null).await.1);
    server.abort();
}
