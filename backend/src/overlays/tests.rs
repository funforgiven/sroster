use crate::{auth, router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
    response::Response,
};
use serde_json::{Value, json};
use tower::ServiceExt;

async fn response(reply: Response) -> Value {
    assert_eq!(reply.status(), StatusCode::OK);
    serde_json::from_slice(&to_bytes(reply.into_body(), 8192).await.unwrap()).unwrap()
}

#[tokio::test]
async fn overlay_reorder_updates_panels_and_aliases_at_the_same_addresses() {
    let (_tmp, app, _) = fixture().await;
    let owner = auth::random();
    let digest = auth::digest(&owner);
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'csrf',unixepoch()+600)", [digest])?;
        db.execute("INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES(2,'Blade','Elsewhere',1,1,CURRENT_TIMESTAMP,unixepoch(),'{\"level\":7}','[]')", [])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let manage = async |method: &str, path: &str, body: Value| {
        api.clone().oneshot(Request::builder().method(method).uri(path)
            .header("cookie", format!("sroster_session={owner}")).header("x-csrf-token", "csrf")
            .header("content-type", "application/json").body(Body::from(body.to_string())).unwrap()).await.unwrap()
    };
    let mut settings = json!({"characters":[1,2],"corner":"top_left","hide_names":true,"split":true,
        "panels":true,"level_xp":true,"hp_mp":false,"drops":true,"keep_drops":true,"session_totals":false});
    response(manage("PUT", "/api/overlay", json!({"revision":0,"settings":settings})).await).await;
    let issued = response(manage("POST", "/api/overlay/links", json!({"revision":1})).await).await;
    let read = async |kind: &str| {
        let token = issued[kind].as_str().unwrap().split_once('#').unwrap().1;
        response(api.clone().oneshot(Request::get("/api/public/stream")
            .header("authorization", format!("Bearer {token}")).body(Body::empty()).unwrap()).await.unwrap()).await
    };
    app.db(|db| {
        db.execute("INSERT INTO character_events(character,event_key,kind,label,at)
            VALUES(1,'ordered-drop','drop','Observed equipment',unixepoch())", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read("panel").await["panels"][0]["level"], 114);
    assert_eq!(read("drops").await["drops"][0]["alias_number"], 1);
    settings["characters"] = json!([2,1]);
    response(manage("PUT", "/api/overlay", json!({"revision":2,"settings":settings})).await).await;
    assert_eq!(manage("PUT", "/api/overlay", json!({"revision":2,"settings":settings})).await.status(), 409);
    let current = response(manage("GET", "/api/overlay", Value::Null).await).await;
    assert_eq!(current["source_version"], issued["source_version"]);
    let panel = read("panel").await;
    assert_eq!(panel["panels"][0], json!({"name":"Character 1","alias_number":1,"level":7}));
    assert_eq!(panel["panels"][1]["level"], 114);
    assert_eq!(panel["drops"], json!([]));
    let drops = read("drops").await;
    assert_eq!(drops["panels"], json!([]));
    assert_eq!(drops["drops"][0]["alias_number"], 2);
    let preview = response(manage("GET", "/api/overlay/preview", Value::Null).await).await;
    assert_eq!(preview["panels"], panel["panels"]);
    assert_eq!(preview["drops"], drops["drops"]);
}

#[test]
fn live_job_name_and_progress_follow_the_overlay_settings() {
    use super::{Settings, apply_live_panel_values, panel};

    let mut report = json!({"job_type":"Hunter","job_name":"Original name","job_level":5,
        "job_xp":14,"job_max_xp":100,"hp":15});
    let new_job = json!({"job_type":"Trader","job_name":"Current name","job_level":6,"job_xp":0,"hp":12});
    apply_live_panel_values(report.as_object_mut().unwrap(), new_job.as_object().unwrap());
    let mut settings = Settings { job: true, ..Settings::default() };
    assert_eq!(panel(&settings, "Blade", &report),
        json!({"name":"Blade","job_name":"Current name","job_level":6,"job_xp":0}));
    settings.hide_names = true;
    assert_eq!(panel(&settings, "Character 1", &report), json!({"name":"Character 1","job_level":6,"job_xp":0}));
    settings.job = false;
    settings.hp_mp = true;
    assert_eq!(panel(&settings, "Character 1", &report), json!({"name":"Character 1","hp":12}));
}

#[tokio::test]
async fn session_only_panels_use_one_live_interval_and_clear_it_on_reset() {
    use futures_util::{SinkExt, StreamExt};
    use std::time::Duration;
    use tokio::net::{TcpListener, TcpStream};
    use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async,
        tungstenite::{Message, client::IntoClientRequest}};

    type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
    async fn next_frame(socket: &mut Socket) -> Value {
        tokio::time::timeout(Duration::from_secs(8), async {
            while let Some(Ok(message)) = socket.next().await {
                if let Message::Text(text) = message {
                    let frame: Value = serde_json::from_str(text.as_str()).unwrap();
                    if frame["type"] == "frame" {
                        return frame["data"].clone();
                    }
                }
            }
            panic!("overlay closed");
        }).await.unwrap()
    }

    let (_tmp, app, _) = fixture().await;
    let owner = auth::random();
    let owner_digest = auth::digest(&owner);
    let publisher = format!("sroster_{}", auth::random());
    let digest = auth::digest(&publisher);
    let now = chrono::Utc::now().timestamp();
    let started = now + 20;
    let anchor = started + 1;
    let login = "a".repeat(32);
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'csrf',unixepoch()+600)", [owner_digest])?;
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [digest])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [started - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let manage = async |method: &str, path: &str, body: Value| {
        api.clone().oneshot(Request::builder().method(method).uri(path)
            .header("cookie", format!("sroster_session={owner}")).header("x-csrf-token", "csrf")
            .header("content-type", "application/json").body(Body::from(body.to_string())).unwrap()).await.unwrap()
    };
    let send = async |path: &str, body: Value| {
        let response = api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {publisher}")).header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap();
        assert_eq!(response.status(), 204);
    };
    let full = async |at, level, xp, kills, gold| {
        send("/v1/report", json!({"version":1,"server":"Legion","name":"Blade","at":at,"level":level,
            "xp":xp,"max_xp":100,"kill_count":kills,"gold":gold,"bank_gold":500,
            "game_account_id":17,"game_session":login})).await;
    };
    let deposit = async |at: i64, wallet, bank, amount| {
        send("/v1/report", json!({"version":1,"server":"Legion","name":"Blade","at":at,"level":52,
            "xp":10,"max_xp":100,"kill_count":27,"gold":wallet,"bank_gold":bank,
            "game_account_id":17,"game_session":login,"storage_deposit":{"from_at":at-1,"amount":amount}})).await;
    };
    let live = async |at: i64, sequence, values: Value| {
        send("/v1/telemetry/live", json!({"server":"Legion","name":"Blade","at":at,"game_session":login,
            "sequence":sequence,"observed_at":at+1,"teleport":0,"values":values})).await;
    };

    let settings = json!({"characters":[1],"corner":"top_left","panels":true,"level_xp":false,"hp_mp":false,"job":false,
        "session_totals":true,"hide_names":true,"split":true,"drops":true});
    response(manage("PUT", "/api/overlay", json!({"revision":0,"settings":settings})).await).await;
    let links = response(manage("POST", "/api/overlay/links", json!({"revision":1})).await).await;
    let token = |kind: &str| links[kind].as_str().unwrap().split_once('#').unwrap().1.to_owned();
    full(started, 51, 80, 11, 430).await;
    full(anchor, 51, 95, 20, 400).await;
    let read = async |kind: &str| {
        response(api.clone().oneshot(Request::get("/api/public/stream")
            .header("authorization", format!("Bearer {}", token(kind)))
            .body(Body::empty()).unwrap()).await.unwrap()).await
    };
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let router = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let mut request = format!("ws://{address}/api/public/stream/live").into_client_request().unwrap();
    request.headers_mut().insert("origin", app.origin.parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    socket.send(Message::Text(json!({"token":token("panel")}).to_string().into())).await.unwrap();
    let totals = |frame: &Value| frame["panels"][0]["session"].clone();
    let committed = totals(&next_frame(&mut socket).await);
    assert_eq!(committed["xp_change"], 15.0);
    assert_eq!(committed["kills"], 9);
    assert_eq!(committed["adjusted_gold_change"], -30);

    live(anchor, 1, json!({"level":52,"xp":5,"max_xp":100,"kill_count":23,"gold":300})).await;
    let changed = next_frame(&mut socket).await;
    assert_eq!(changed["panels"][0], json!({"name":"Character 1","alias_number":1,"session":{
        "deaths":0,"drops":0,"xp_change":25.0,"kills":12,"carried_gold_change":-30,"adjusted_gold_change":-30}}));
    assert_eq!(read("panel").await, changed);
    assert_eq!(response(manage("GET", "/api/overlay/preview", Value::Null).await).await["panels"], changed["panels"]);
    assert_eq!(read("drops").await["panels"], json!([]));
    live(anchor, 2, json!({"kill_count":25})).await;
    let sparse = totals(&next_frame(&mut socket).await);
    assert_eq!(sparse["kills"], 14);
    assert_eq!(sparse["xp_change"], 15.0);
    live(anchor, 3, json!({"level":52,"xp":5,"max_xp":100,"kill_count":0})).await;
    assert_eq!(totals(&next_frame(&mut socket).await)["kills"], 9);
    live(anchor, 4, json!({"level":52,"xp":5,"max_xp":100,"kill_count":25})).await;
    assert_eq!(totals(&next_frame(&mut socket).await)["kills"], 14);
    full(anchor + 1, 52, 5, 25, 400).await;
    let settled = totals(&read("panel").await);
    assert_eq!(settled["xp_change"], 25.0);
    assert_eq!(settled["kills"], 14);

    assert_eq!(manage("POST", "/api/overlay/session", json!({"revision":2})).await.status(), 204);
    let reset = totals(&next_frame(&mut socket).await);
    assert_eq!(reset["xp_change"], Value::Null);
    assert_eq!(reset["kills"], Value::Null);
    assert_eq!(reset["adjusted_gold_change"], Value::Null);
    live(anchor + 1, 5, json!({"level":52,"xp":9,"kill_count":26})).await;
    assert_eq!(totals(&read("panel").await), reset);
    let (reset_at, excluded_report): (i64, i64) = app.db(|db| Ok(db.query_row(
        "SELECT o.session_at,r.report_at FROM stream_overlays o JOIN overlay_session_reports r ON r.owner=o.owner
         WHERE o.owner=1 AND r.character=1", [], |r| Ok((r.get(0)?, r.get(1)?)),
    )?)).await.unwrap();
    assert!(reset_at < excluded_report);
    assert_eq!(excluded_report, anchor + 1);
    deposit(excluded_report + 1, 350, 540, 40).await;
    assert_eq!(totals(&read("panel").await), reset);
    live(excluded_report + 1, 6, json!({"level":52,"xp":10,"kill_count":27})).await;
    let zero = totals(&next_frame(&mut socket).await);
    assert_eq!(zero["xp_change"], 0.0);
    assert_eq!(zero["kills"], 0);
    let expired = totals(&next_frame(&mut socket).await);
    assert_eq!(expired["xp_change"], Value::Null);
    assert_eq!(expired["kills"], Value::Null);
    assert_eq!(expired, totals(&read("panel").await));

    deposit(excluded_report + 2, 320, 560, 20).await;
    let frame = next_frame(&mut socket).await;
    assert_eq!(totals(&frame)["carried_gold_change"], -30);
    assert_eq!(totals(&frame)["adjusted_gold_change"], -10);
    assert_eq!(read("panel").await, frame);
    assert_eq!(totals(&response(manage("GET", "/api/overlay/preview", Value::Null).await).await), totals(&frame));
    app.db(move |db| {
        let mut query = db.prepare("SELECT kind,wallet_since FROM character_events
            WHERE kind IN ('gold','storage_deposit') AND at>?1 ORDER BY id")?;
        let intervals = query.query_map([excluded_report], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })?.collect::<rusqlite::Result<Vec<_>>>()?;
        assert_eq!(intervals, vec![
            ("gold".to_owned(), excluded_report), ("storage_deposit".to_owned(), excluded_report),
            ("gold".to_owned(), excluded_report + 1), ("storage_deposit".to_owned(), excluded_report + 1),
        ]);
        Ok(())
    }).await.unwrap();
    server.abort();
}

#[tokio::test]
async fn public_stream_delivers_current_panels_and_drops_without_a_full_report() {
    use futures_util::{SinkExt, StreamExt};
    use std::time::Duration;
    use tokio::net::{TcpListener, TcpStream};
    use tokio_tungstenite::{
        MaybeTlsStream, WebSocketStream, connect_async,
        tungstenite::{Message, client::IntoClientRequest, protocol::frame::coding::CloseCode},
    };

    type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
    async fn next_message(socket: &mut Socket, seconds: u64) -> Message {
        tokio::time::timeout(Duration::from_secs(seconds), socket.next())
            .await.unwrap().unwrap().unwrap()
    }
    async fn next_frame(socket: &mut Socket, seconds: u64) -> Value {
        let message = next_message(socket, seconds).await;
        let frame: Value = serde_json::from_str(message.to_text().unwrap()).unwrap();
        assert_eq!(frame["type"], "frame");
        frame["data"].clone()
    }
    async fn next_view(socket: &mut Socket, seconds: u64, topic: &str) -> Value {
        tokio::time::timeout(Duration::from_secs(seconds), async {
            while let Some(message) = socket.next().await {
                let Message::Text(text) = message.unwrap() else { continue };
                let frame: Value = serde_json::from_str(text.as_str()).unwrap();
                if frame["type"] == "view" && frame["view"]["topic"] == topic {
                    return frame["data"].clone();
                }
            }
            panic!("Dashboard subscription closed: {topic}");
        }).await.unwrap()
    }
    async fn next_preview(socket: &mut Socket, seconds: u64) -> Value {
        next_view(socket, seconds, "overlay_preview").await
    }

    let (_tmp, app, friend) = fixture().await;
    let owner = auth::random();
    let owner_digest = auth::digest(&owner);
    let credential = format!("sroster_{}", auth::random());
    let credential_digest = auth::digest(&credential);
    let anchor = chrono::Utc::now().timestamp();
    let login = "a".repeat(32);
    let bound_login = login.clone();
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'csrf',unixepoch()+600)", [owner_digest])?;
        db.execute("UPDATE sroster_installation SET credential_digest=?1", [credential_digest])?;
        let durable = json!({"level":51,"xp":95,"max_xp":100,"hp":15,"hp_max":20,"mp":19,"mp_max":20,
            "job_type":"Hunter","job_name":"Original job name","job_level":5,"job_xp":14,"job_max_xp":100});
        db.execute("UPDATE sroster_character SET reported_at=?1,latest=?2", rusqlite::params![anchor, durable.to_string()])?;
        crate::social::bind_report(db, 1, 1, None, None, Some(&bound_login))?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let manage = async |method: &str, path: &str, body: Value| {
        api.clone().oneshot(Request::builder().method(method).uri(path)
            .header("cookie", format!("sroster_session={owner}"))
            .header("x-csrf-token", "csrf")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap()
    };
    let read = async |token: &str| {
        api.clone().oneshot(Request::get("/api/public/stream")
            .header("authorization", format!("Bearer {token}"))
            .body(Body::empty()).unwrap()).await.unwrap()
    };
    let settings = json!({"characters":[1],"corner":"top_left","hide_names":true,"split":true,
        "panels":true,"level_xp":true,"hp_mp":true,"job":true,"drops":true,"session_totals":false,"drop_seconds":5});
    response(manage("PUT", "/api/overlay", json!({"revision":0,"settings":settings})).await).await;
    let source = response(manage("POST", "/api/overlay/links", json!({"revision":1})).await).await;
    let token = |source: &Value, kind: &str| source[kind].as_str().unwrap().split_once('#').unwrap().1.to_owned();
    let panel = token(&source, "panel");
    let drops = token(&source, "drops");
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let url = format!("ws://{address}/api/public/stream/live");
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let open = async |origin: &str| {
        let mut request = url.as_str().into_client_request().unwrap();
        request.headers_mut().insert("origin", origin.parse().unwrap());
        connect_async(request).await
    };
    assert!(matches!(open("https://another.example").await, Err(tokio_tungstenite::tungstenite::Error::Http(reply))
        if reply.status() == StatusCode::FORBIDDEN));
    let auth_frame = |token: &str| Message::Text(json!({"token":token}).to_string().into());
    let (mut invalid, _) = open(&app.origin).await.unwrap();
    invalid.send(auth_frame(&auth::random())).await.unwrap();
    assert!(matches!(next_message(&mut invalid, 2).await, Message::Close(Some(frame)) if frame.code == CloseCode::Policy));

    let (mut panel_socket, _) = open(&app.origin).await.unwrap();
    panel_socket.send(auth_frame(&panel)).await.unwrap();
    let panel_frame = next_frame(&mut panel_socket, 2).await;
    assert_eq!(panel_frame, response(read(&panel).await).await);
    assert_eq!(panel_frame["panels"][0]["name"], "Character 1");
    assert_eq!(panel_frame["drops"], json!([]));
    let (mut drop_socket, _) = open(&app.origin).await.unwrap();
    drop_socket.send(auth_frame(&drops)).await.unwrap();
    let empty = next_frame(&mut drop_socket, 2).await;
    assert_eq!(empty, response(read(&drops).await).await);
    assert_eq!(empty["panels"], json!([]));
    assert_eq!(empty["drops"], json!([]));
    assert!(panel_frame.get("selected_characters").is_none());

    let preview_path = "/api/overlay/preview";
    let read_preview = async || response(manage("GET", preview_path, Value::Null).await).await;
    let read_settings = async || response(manage("GET", "/api/overlay", Value::Null).await).await;
    let open_preview = async |session: &str| {
        let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
        request.headers_mut().insert("origin", app.origin.parse().unwrap());
        request.headers_mut().insert("cookie", format!("sroster_session={session}").parse().unwrap());
        let (mut socket, _) = connect_async(request).await.unwrap();
        socket.send(Message::Text(r#"{"type":"subscribe","views":[{"topic":"overlay_preview"},{"topic":"overlay_settings"}]}"#.into())).await.unwrap();
        socket
    };
    let mut owner_socket = open_preview(&owner).await;
    let mut management_socket = open_preview(&owner).await;
    let initial_settings = next_view(&mut management_socket, 2, "overlay_settings").await;
    assert_eq!(initial_settings, read_settings().await);
    assert_eq!(initial_settings["source_version"], source["source_version"]);
    assert_ne!(initial_settings["source_version"].as_str().unwrap(), panel.as_str());
    assert_ne!(initial_settings["source_version"].as_str().unwrap(), auth::digest(&panel).as_str());
    assert!(initial_settings.get("panel").is_none() && initial_settings.get("drops").is_none());
    let initial_preview = next_preview(&mut owner_socket, 2).await;
    assert_eq!(initial_preview, read_preview().await);
    assert_eq!(initial_preview["selected_characters"], json!([1]));
    assert_eq!(initial_preview["live_panels"], false);
    let mut friend_socket = open_preview(&friend).await;
    let mut friend_management = open_preview(&friend).await;
    let friend_settings = next_view(&mut friend_management, 2, "overlay_settings").await;
    assert_eq!(friend_settings["characters"], json!([]));
    assert_eq!(friend_settings["revision"], 0);
    assert!(friend_settings["source_version"].is_null());
    let friend_preview = next_preview(&mut friend_socket, 2).await;
    assert_eq!(friend_preview["selected_characters"], json!([]));
    assert_eq!(friend_preview["panels"], json!([]));

    let measure = async |sequence, session: &str, values: Value| {
        api.clone().oneshot(Request::post("/v1/telemetry/live")
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(json!({"at":anchor,"server":"Legion","name":"Blade","game_session":session,
                "sequence":sequence,"teleport":0,"values":values}).to_string())).unwrap()).await.unwrap().status()
    };
    assert_eq!(measure(1, &"b".repeat(32), json!({"hp":1})).await, StatusCode::CONFLICT);
    assert_eq!(measure(1, &login, json!({"hp":0,"hp_max":21,"mp":13,"mp_max":22,"level":52,"xp":0,
        "max_xp":null,"job_type":"Trader","job_level":6,"job_xp":0,"job_name":"Current job name",
        "gold":12345,"sp":6789})).await, StatusCode::NO_CONTENT);
    let current = next_frame(&mut panel_socket, 2).await;
    assert_eq!(current, response(read(&panel).await).await);
    assert_eq!(current["panels"], json!([{"name":"Character 1","alias_number":1,"hp":0,"hp_max":21,
        "mp":13,"mp_max":22,"level":52,"xp":0,"job_level":6,"job_xp":0}]));
    assert_eq!(response(read(&drops).await).await, empty);
    let owner_preview = next_preview(&mut owner_socket, 2).await;
    assert_eq!(owner_preview, read_preview().await);
    assert_eq!(owner_preview["panels"], current["panels"]);
    assert_eq!(owner_preview["live_panels"], true);
    assert_eq!(measure(2, &login, json!({"hp":6,"hp_max":21,"level":52,"xp":8,"max_xp":500,
        "job_type":null,"job_level":null,"job_xp":null,"job_max_xp":null,"job_name":null})).await, StatusCode::NO_CONTENT);
    let after = next_frame(&mut panel_socket, 2).await;
    assert_eq!(after["panels"][0]["xp"], 8);
    assert_eq!(after["panels"][0]["max_xp"], 500);
    assert!(after["panels"][0].get("job_xp").is_none());
    assert_eq!(next_preview(&mut owner_socket, 2).await["panels"], after["panels"]);
    assert_eq!(measure(1, &login, json!({"hp":0})).await, StatusCode::NO_CONTENT);
    assert_eq!(response(read(&panel).await).await, after);
    assert_eq!(next_frame(&mut panel_socket, 8).await, panel_frame);
    assert_eq!(next_preview(&mut owner_socket, 3).await, initial_preview);

    let at = chrono::Utc::now().timestamp();
    let event = json!({"at":anchor,"server":"Legion","name":"Blade",
        "events":[{"id":uuid::Uuid::new_v4(),"at":at,"kind":"rare_drop","label":"Native blade","amount":19}]});
    let publish = async || {
        api.clone().oneshot(Request::post("/v1/events")
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(event.to_string())).unwrap()).await.unwrap().status()
    };
    assert_eq!(publish().await, StatusCode::NO_CONTENT);
    let with_drop = next_frame(&mut drop_socket, 2).await;
    assert_eq!(with_drop, response(read(&drops).await).await);
    assert_eq!(with_drop["drops"][0]["item"], "Native blade");
    assert_eq!(with_drop["drop_expires_at"], at + 5);
    let preview_drop = next_preview(&mut owner_socket, 2).await;
    assert_eq!(preview_drop, read_preview().await);
    assert_eq!(preview_drop["drops"], with_drop["drops"]);
    assert_eq!(publish().await, StatusCode::NO_CONTENT);
    assert_eq!(next_frame(&mut drop_socket, 6).await, empty);
    assert_eq!(read_preview().await, preview_drop);

    let sample = response(manage("POST", "/api/overlay/preview/samples", json!({"kind":"rare_drop"})).await).await;
    let with_sample = next_preview(&mut owner_socket, 2).await;
    assert_eq!(with_sample, read_preview().await);
    assert_eq!(with_sample["sample_expires_at"], sample["expires_at"]);
    assert_eq!(with_sample["drops"][1]["sample_kind"], "rare_drop");
    assert_eq!(response(read(&drops).await).await, empty);
    assert!(tokio::time::timeout(Duration::from_millis(150), next_preview(&mut friend_socket, 2)).await.is_err());

    let replacement = response(manage("POST", "/api/overlay/links", json!({"revision":2})).await).await;
    let rotated = next_view(&mut management_socket, 2, "overlay_settings").await;
    assert_eq!(rotated, read_settings().await);
    assert_eq!(rotated["source_version"], replacement["source_version"]);
    assert_ne!(rotated["source_version"], initial_settings["source_version"]);
    for socket in [&mut panel_socket, &mut drop_socket] {
        assert!(matches!(next_message(socket, 2).await, Message::Close(Some(frame)) if frame.code == CloseCode::Policy));
    }
    assert_eq!(read(&drops).await.status(), StatusCode::NOT_FOUND);
    assert_eq!(manage("POST", "/api/overlay/session", json!({"revision":3})).await.status(), StatusCode::NO_CONTENT);
    let reset = next_view(&mut management_socket, 2, "overlay_settings").await;
    assert_eq!(reset["revision"], 4);
    assert_eq!(reset["source_version"], rotated["source_version"]);
    let mut edits = reset["settings"].clone();
    edits["scale"] = json!(125);
    assert_eq!(manage("PUT", "/api/overlay", json!({"revision":2,"settings":edits})).await.status(), StatusCode::CONFLICT);
    response(manage("PUT", "/api/overlay", json!({"revision":4,"settings":edits})).await).await;
    let edited = next_view(&mut management_socket, 2, "overlay_settings").await;
    assert_eq!(edited["settings"]["scale"], 125);
    assert_eq!(edited["source_version"], rotated["source_version"]);
    let (mut current, _) = open(&app.origin).await.unwrap();
    let new_drops = token(&replacement, "drops");
    current.send(auth_frame(&new_drops)).await.unwrap();
    assert_eq!(next_frame(&mut current, 2).await, response(read(&new_drops).await).await);
    assert_eq!(manage("POST", "/api/overlay/revoke", json!({"revision":5})).await.status(), StatusCode::NO_CONTENT);
    assert!(matches!(next_message(&mut current, 2).await, Message::Close(Some(frame)) if frame.code == CloseCode::Policy));
    let revoked = next_view(&mut management_socket, 2, "overlay_settings").await;
    assert_eq!(revoked, read_settings().await);
    assert_eq!(revoked["active"], false);
    assert!(revoked["source_version"].is_null());
    assert!(tokio::time::timeout(Duration::from_millis(150), next_view(&mut friend_management, 2, "overlay_settings")).await.is_err());
    server.abort();
}

#[tokio::test]
async fn native_drop_art_follows_the_current_preview_or_public_card() {
    use resvg::tiny_skia::{Color, Pixmap};
    use sha2::{Digest, Sha256};

    let (_tmp, mut app, friend) = fixture().await;
    let assets = tempfile::tempdir().unwrap();
    let mut picture = Pixmap::new(2, 2).unwrap();
    picture.fill(Color::from_rgba8(86, 130, 153, 255));
    let png = picture.encode_png().unwrap();
    let key = format!("{:x}", Sha256::digest(&png));
    std::fs::write(assets.path().join(format!("{key}.png")), &png).unwrap();
    let install = |app: &mut crate::db::App, public: bool| {
        let art = json!({"version":1,"sets":[{"server":"Legion","public":public,
            "items":[{"model":19,"name":"Native blade","code":"ITEM_TEST","file":key}]}]});
        std::fs::write(assets.path().join("manifest.json"), art.to_string()).unwrap();
        app.item_art = Some(crate::item_cards::art::Art::load(assets.path()).unwrap().into());
    };
    install(&mut app, false);
    let owner = auth::random();
    let hash = auth::digest(&owner);
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'csrf',unixepoch()+600)", [hash])?;
        db.execute("INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples)
            VALUES(2,'Other blade','Another server',1,1,CURRENT_TIMESTAMP,unixepoch(),'{}','[]')", [])?;
        Ok(())
    }).await.unwrap();
    let manage = async |app: &crate::db::App, method: &str, path: &str, cookie: &str, body: Value| {
        router(app.clone()).oneshot(Request::builder().method(method).uri(path)
            .header("cookie", format!("sroster_session={cookie}"))
            .header("x-csrf-token", "csrf").header("content-type", "application/json")
            .body(Body::from(body.to_string())).unwrap()).await.unwrap()
    };
    let public = async |app: &crate::db::App, path: &str, token: &str| {
        router(app.clone()).oneshot(Request::get(path).header("authorization", format!("Bearer {token}"))
            .body(Body::empty()).unwrap()).await.unwrap()
    };
    let mut settings = json!({"characters":[1,2],"corner":"top_left","hide_names":true,"split":true,
        "panels":true,"level_xp":false,"hp_mp":false,"drops":true,"session_totals":false,"keep_drops":true});
    let save = |revision, settings: &Value| json!({"revision":revision,"settings":settings});
    assert_eq!(manage(&app, "PUT", "/api/overlay", &owner, save(0, &settings)).await.status(), 200);
    let issued = response(manage(&app, "POST", "/api/overlay/links", &owner, json!({"revision":1})).await).await;
    let panel = issued["panel"].as_str().unwrap().split_once('#').unwrap().1;
    let drops = issued["drops"].as_str().unwrap().split_once('#').unwrap().1;
    app.db(|db| {
        db.execute_batch("INSERT INTO character_events(character,event_key,kind,label,amount,at) VALUES
            (1,'matching','drop','Native blade',19,unixepoch()),
            (1,'wrong-model','rare_drop','Native blade',20,unixepoch()),
            (1,'wrong-name','rare_drop','Another name',19,unixepoch()),
            (2,'wrong-server','rare_drop','Native blade',19,unixepoch());")?;
        Ok(())
    }).await.unwrap();
    let private_icon = format!("/api/overlay/preview/icons/{key}");
    let public_icon = format!("/api/public/stream/icons/{key}");
    let preview = response(manage(&app, "GET", "/api/overlay/preview", &owner, Value::Null).await).await;
    assert_eq!(preview["drops"].as_array().unwrap().iter().filter(|card| card["icon"] == key).count(), 1);
    let private = manage(&app, "GET", &private_icon, &owner, Value::Null).await;
    assert_eq!(private.status(), 200);
    assert_eq!(private.headers()["cache-control"], "no-store");
    assert_eq!(to_bytes(private.into_body(), 65536).await.unwrap().as_ref(), png.as_slice());
    assert_eq!(manage(&app, "GET", &private_icon, &friend, Value::Null).await.status(), 404);
    let source = response(public(&app, "/api/public/stream", drops).await).await;
    assert!(source["drops"].as_array().unwrap().iter().all(|card| card.get("icon").is_none()));
    assert_eq!(public(&app, &public_icon, drops).await.status(), 404);

    install(&mut app, true);
    let source = response(public(&app, "/api/public/stream", drops).await).await;
    assert_eq!(source["drops"][3]["icon"], key);
    assert_eq!(source["drops"][3]["name"], "Character 1");
    assert_eq!(source["drops"][3]["alias_number"], 1);
    assert!(source["drops"][3].get("model").is_none());
    let published = public(&app, &public_icon, drops).await;
    assert_eq!(published.status(), 200);
    assert_eq!(published.headers()["content-type"], "image/png");
    assert_eq!(to_bytes(published.into_body(), 65536).await.unwrap().as_ref(), png.as_slice());
    assert_eq!(public(&app, &public_icon, panel).await.status(), 404);
    assert_eq!(public(&app, &public_icon, "").await.status(), 404);

    settings["drop_filter"] = json!("rare");
    assert_eq!(manage(&app, "PUT", "/api/overlay", &owner, save(2, &settings)).await.status(), 200);
    assert_eq!(public(&app, &public_icon, drops).await.status(), 404);
    settings["drop_filter"] = json!("all");
    assert_eq!(manage(&app, "PUT", "/api/overlay", &owner, save(3, &settings)).await.status(), 200);
    assert_eq!(public(&app, &public_icon, drops).await.status(), 200);
    app.db(|db| {
        db.execute("UPDATE stream_overlays SET session_at=unixepoch()-120 WHERE owner=1", [])?;
        db.execute("UPDATE character_events SET at=unixepoch()-90 WHERE event_key='matching'", [])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(public(&app, &public_icon, drops).await.status(), 200);
    settings["keep_drops"] = json!(false);
    assert_eq!(manage(&app, "PUT", "/api/overlay", &owner, save(4, &settings)).await.status(), 200);
    assert_eq!(public(&app, &public_icon, drops).await.status(), 404);
    settings["keep_drops"] = json!(true);
    assert_eq!(manage(&app, "PUT", "/api/overlay", &owner, save(5, &settings)).await.status(), 200);
    assert_eq!(public(&app, &public_icon, drops).await.status(), 200);
    assert_eq!(manage(&app, "POST", "/api/overlay/revoke", &owner, json!({"revision":6})).await.status(), 204);
    assert_eq!(public(&app, &public_icon, drops).await.status(), 404);
    assert_eq!(manage(&app, "GET", &private_icon, &owner, Value::Null).await.status(), 200);
    assert_eq!(manage(&app, "POST", "/api/overlay/session", &owner, json!({"revision":7})).await.status(), 204);
    assert_eq!(manage(&app, "GET", &private_icon, &owner, Value::Null).await.status(), 404);
}

#[tokio::test]
async fn drop_cards_follow_scope_duration_and_session_in_both_displays() {
    use super::{Settings, View, data};
    let (_temp, app, _) = fixture().await;
    app.db(|db| {
        let now = chrono::Utc::now().timestamp();
        let measurements = crate::live_measurements::Measurements::default();
        for (label,age) in [("earlier",90),("newer",30),("recent",2)] {
            db.execute("INSERT INTO character_events(character,event_key,kind,label,at) VALUES(1,?1,'rare_drop',?1,?2)",
                rusqlite::params![label,now-age])?;
        }
        let legacy = json!({"characters":[1],"corner":"bottom_right","hide_names":true,"split":false,"panels":true,
            "level_xp":false,"hp_mp":false,"job":false,"drops":true,"session_totals":false});
        let mut settings: Settings = serde_json::from_value(legacy).unwrap();
        assert_eq!(settings.scale,100);
        assert_eq!(settings.drop_seconds,15);
        assert_eq!(json!(settings.drop_filter), "all");
        for duration in [5,8,12,15,20] {
            settings.drop_seconds=duration;
            let (frame, _) = data(db, 1, &settings, View::PanelSource, (0, 0), None, &measurements)?;
            assert_eq!(frame["drops"].as_array().unwrap().len(),1);
            assert_eq!(frame["drop_expires_at"],now-2+i64::from(duration));
        }
        db.execute("DELETE FROM character_events WHERE event_key='recent'",[])?;
        assert_eq!(data(db, 1, &settings, View::PanelSource, (0, 0), None, &measurements)?.0["drops"], json!([]));
        let (preview, _) = data(db, 1, &settings, View::Preview, (0, 0), None, &measurements)?;
        assert_eq!(preview["drops"].as_array().unwrap().len(),1);
        assert_eq!(preview["drops"][0]["item"],"newer");
        assert!(preview["drop_expires_at"].is_null());
        settings.keep_drops=true;
        settings.theme=super::Theme::Light;
        settings.scale=150;
        let (frame, _) = data(db, 1, &settings, View::PanelSource, (0, 0), None, &measurements)?;
        assert_eq!(frame["drops"].as_array().unwrap().len(),2);
        assert_eq!(frame["theme"],"light");
        assert_eq!(frame["scale"],150);
        assert_eq!(data(db, 1, &settings, View::Preview, (now - 25, 0), None, &measurements)?.0["drops"], json!([]));
        Ok(())
    }).await.unwrap();
}

#[tokio::test]
async fn overlay_drop_filters_preserve_the_source_and_apply_before_the_card_limit() {
    let (_temp, app, _) = fixture().await;
    let owner = auth::random();
    let hash = auth::digest(&owner);
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'csrf',unixepoch()+600)", [hash])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let call = async |method: &str, path: &str, body: Value| {
        api.clone().oneshot(
            Request::builder().method(method).uri(path)
                .header("cookie", format!("sroster_session={owner}"))
                .header("x-csrf-token", "csrf")
                .header("content-type", "application/json")
                .body(Body::from(body.to_string())).unwrap()
        ).await.unwrap()
    };
    let mut settings = json!({"characters":[1],"corner":"top_left","hide_names":true,"split":false,
        "panels":false,"level_xp":false,"hp_mp":false,"drops":true,"session_totals":false,"keep_drops":true});
    let saved = response(call("PUT", "/api/overlay", json!({"revision":0,"settings":settings})).await).await;
    assert_eq!(saved["revision"], 1);
    let issued = response(call("POST", "/api/overlay/links", json!({"revision":1})).await).await;
    let token = issued["panel"].as_str().unwrap().split_once('#').unwrap().1;
    let read_source = async || {
        let request = Request::get("/api/public/stream")
            .header("authorization", format!("Bearer {token}"))
            .body(Body::empty()).unwrap();
        response(api.clone().oneshot(request).await.unwrap()).await
    };
    app.db(|db| {
        for (label, kind, rare) in [("Catalog rare", "drop", true), ("Callback rare", "rare_drop", false)] {
            db.execute("INSERT INTO character_events(character,event_key,kind,label,at) VALUES(1,?1,?2,?1,unixepoch())",
                rusqlite::params![label, kind])?;
            db.execute("INSERT INTO drop_items(event,source,facts) VALUES(?1,'equipment',?2)",
                rusqlite::params![db.last_insert_rowid(), json!({"rare":rare,"seal_grade":"Seal of Moon"}).to_string()])?;
        }
        db.execute("INSERT INTO character_events(character,event_key,kind,label,at)
            VALUES(1,'blue','drop','Native blue',unixepoch())", [])?;
        db.execute("INSERT INTO drop_items(event,source,facts) VALUES(?1,'equipment',?2)",
            rusqlite::params![db.last_insert_rowid(), json!({"blue_options":3,
                "blue_attributes":[{"id":11,"label":"Str 5 Increase"}],
                "stat_rolls":{"critical":0,"physical_attack":100}}).to_string()])?;
        for number in 1..=10 {
            db.execute("INSERT INTO character_events(character,event_key,kind,label,at) VALUES(1,?1,'drop',?1,unixepoch())",
                [format!("Ordinary {number}")])?;
        }
        db.execute("INSERT INTO drop_items(event,source,facts) VALUES(?1,'equipment','{\"blue_options\":0}')",
            [db.last_insert_rowid()])?;
        Ok(())
    }).await.unwrap();
    let initial = read_source().await;
    let cards = initial["drops"].as_array().unwrap();
    assert_eq!(cards.len(), 8);
    assert!(cards.iter().all(|card| card["rare"] == false));
    assert_eq!(cards[0]["blue_options"], 0);
    assert!(cards[1].get("blue_options").is_none());
    for kind in ["rare_drop", "blue_drop"] {
        response(call("POST", "/api/overlay/preview/samples", json!({"kind":kind})).await).await;
    }
    for (revision, filter, blue_samples) in [(2, "rare", 0), (3, "rare_and_blue", 1)] {
        settings["drop_filter"] = json!(filter);
        let saved = response(call("PUT", "/api/overlay", json!({"revision":revision,"settings":settings})).await).await;
        assert_eq!(saved["revision"], revision + 1);
        let reread = response(call("GET", "/api/overlay", Value::Null).await).await;
        assert_eq!(reread["settings"]["drop_filter"], filter);
        let live = read_source().await;
        let cards = live["drops"].as_array().unwrap();
        assert_eq!(cards.len(), 2 + blue_samples);
        let (blue, rares) = cards.split_at(blue_samples);
        if let Some(card) = blue.first() {
            assert_eq!(card["item"], "Native blue");
            assert_eq!(card["rare"], false);
            assert_eq!(card["blue_options"], 3);
            assert_eq!(card["attributes"], json!(["Str 5 Increase"]));
            assert_eq!(card["stat_rolls"], json!({"critical":0,"physical_attack":100}));
            assert!(card.get("blue_attributes").is_none());
            assert!(card.get("drop_variance").is_none());
        }
        assert_eq!(rares[0]["item"], "Callback rare");
        assert_eq!(rares[1]["item"], "Catalog rare");
        assert!(rares[0].get("seal_grade").is_none());
        assert_eq!(rares[1]["seal_grade"], "Seal of Moon");
        assert!(rares.iter().all(|card| card["rare"] == true));
        assert!(cards.iter().all(|card| card.get("sample").is_none()));
        assert!(rares.iter().all(|card| card.get("attributes").is_none()));
        let preview = response(call("GET", "/api/overlay/preview", Value::Null).await).await;
        assert_eq!(preview["drops"].as_array().unwrap().iter()
            .filter(|card| card["sample"] == true && card["attributes"].is_array()).count(), blue_samples);
    }
    settings["drop_filter"] = json!("blue");
    assert_eq!(call("PUT", "/api/overlay", json!({"revision":4,"settings":settings})).await.status(), 422);
}

#[tokio::test]
async fn public_sources_have_independent_scopes_and_revocation() {
    let (_temp, app, friend) = fixture().await;
    let owner = auth::random();
    let hash = auth::digest(&owner);
    app.db(move|db|{
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)",[hash])?;
        db.execute_batch(r#"
            INSERT INTO sroster_gameaccount(id,server,number,owner_id) VALUES(77,'Legion',77,1),(78,'Legion',78,1);
            UPDATE sroster_character SET account_id=78,
                latest='{"level":114,"xp":123,"hp":120,"chat":"private","location":"private","gold":400,"job_level":4,"job_xp":15,"job_name":"PrivateAlias"}';"#)?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let mutate = |path: &str, session: &str, body: Value| {
        let req = if path == "/api/overlay" {
            Request::put(path)
        } else {
            Request::post(path)
        };
        req.header("cookie", format!("sroster_session={session}"))
            .header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    };
    let get = |url: &str| {
        Request::get("/api/public/stream")
            .header(
                "authorization",
                format!("Bearer {}", url.split('#').nth(1).unwrap()),
            )
            .body(Body::empty())
            .unwrap()
    };
    let mut settings = json!({"characters":[1],"corner":"bottom_left","hide_names":true,"split":true,
        "panels":true,"level_xp":true,"hp_mp":false,"job":true,"drops":true,"session_totals":true});
    let save = |revision: u32, settings: &Value| json!({"revision":revision,"settings":settings});
    assert_eq!(
        api.clone()
            .oneshot(mutate("/api/overlay", &friend, save(0, &settings)))
            .await
            .unwrap()
            .status(),
        404
    );
    let saved = response(
        api.clone()
            .oneshot(mutate("/api/overlay", &owner, save(0, &settings)))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(saved["revision"], 1);
    app.db(|db| {
        db.execute("INSERT INTO character_events(character,account,event_key,kind,at,label)
            VALUES(1,78,'item','rare_drop',unixepoch(),'Elixir')", [])?;
        Ok(())
    }).await.unwrap();
    let links = response(
        api.clone()
            .oneshot(mutate("/api/overlay/links", &owner, json!({"revision":1})))
            .await
            .unwrap(),
    )
    .await;
    let panel = links["panel"].as_str().unwrap();
    let drops = links["drops"].as_str().unwrap();
    for kind in ["characters", "rare_drop", "blue_drop"] {
        let started = response(
            api.clone()
                .oneshot(mutate(
                    "/api/overlay/preview/samples",
                    &owner,
                    json!({"kind":kind}),
                ))
                .await
                .unwrap(),
        )
        .await;
        assert!(started["expires_at"].as_i64().unwrap() > chrono::Utc::now().timestamp());
    }
    let preview = async |session: &str| {
        let req = Request::get("/api/overlay/preview")
            .header("cookie", format!("sroster_session={session}"))
            .body(Body::empty())
            .unwrap();
        response(api.clone().oneshot(req).await.unwrap()).await
    };
    let samples = preview(&owner).await;
    assert_eq!(samples["panels"].as_array().unwrap().len(), 3);
    assert_eq!(samples["drops"].as_array().unwrap().len(), 3);
    assert_eq!(samples["panels"][1]["name"], "Sample character 1");
    assert_eq!(samples["panels"][1]["alias_number"], 1);
    assert_eq!(samples["panels"][1]["sample_slot"], 1);
    assert!(samples["panels"][1].get("hp").is_none());
    assert!(
        samples["drops"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["sample_kind"] == "blue_drop" && d["attributes"].is_array())
    );
    assert_eq!(preview(&friend).await["panels"], json!([]));
    let data = response(api.clone().oneshot(get(panel)).await.unwrap()).await;
    assert_eq!(data["panels"].as_array().unwrap().len(), 1);
    assert_eq!(
        data["panels"][0],
        json!({"name":"Character 1","alias_number":1,"level":114,"xp":123,"job_level":4,"job_xp":15,
            "session":{"deaths":0,"drops":1,"carried_gold_change":null,"adjusted_gold_change":null,"xp_change":null,"kills":null}})
    );
    assert_eq!(data["drops"], json!([]));
    let cards = response(api.clone().oneshot(get(drops)).await.unwrap()).await;
    assert_eq!(cards["drops"].as_array().unwrap().len(), 1);
    assert_eq!(cards["panels"], json!([]));
    assert_eq!(cards["drops"][0]["item"], "Elixir");
    assert!(!cards.to_string().contains("Blade"));
    app.db(|db| {
        db.execute(
            "UPDATE overlay_preview_samples SET started=unixepoch()-20",
            [],
        )?;
        assert_eq!(
            db.query_row("SELECT count(*) FROM character_events", [], |r| r
                .get::<_, i64>(0))?,
            1
        );
        Ok(())
    })
    .await
    .unwrap();
    let expired = preview(&owner).await;
    assert_eq!(expired["panels"].as_array().unwrap().len(), 1);
    assert_eq!(expired["drops"].as_array().unwrap().len(), 1);
    assert!(expired["sample_expires_at"].is_null());

    app.db(|db| {
        db.execute_batch("INSERT INTO character_events(character,account,event_key,at,kind,amount,previous) VALUES
                (1,78,'session-deposit-wallet',unixepoch()+60,'gold',720,1000),
                (1,78,'session-confirmed-deposit',unixepoch()+60,'storage_deposit',300,NULL),
                (1,78,'session-spend',unixepoch()+61,'gold',710,720),
                (1,78,'session-withdraw-wallet',unixepoch()+62,'gold',785,710),
                (1,78,'session-withdrawal',unixepoch()+62,'storage_withdrawal',75,NULL),
                (1,78,'session-guild-wallet',unixepoch()+63,'gold',700,785),
                (1,78,'session-guild-deposit',unixepoch()+63,'guild_storage_deposit',85,NULL),
                (1,78,'session-guild-withdraw-wallet',unixepoch()+64,'gold',730,700),
                (1,78,'session-guild-withdrawal',unixepoch()+64,'guild_storage_withdrawal',30,NULL),
                (1,77,'other-account-deposit',unixepoch()+60,'storage_deposit',400,NULL);")?;
        Ok(())
    }).await.unwrap();
    let before_reset = response(api.clone().oneshot(get(panel)).await.unwrap()).await;
    let totals = &before_reset["panels"][0]["session"];
    assert_eq!(totals["carried_gold_change"], -270);
    assert_eq!(totals["adjusted_gold_change"], 10);
    assert_eq!(&preview(&owner).await["panels"][0]["session"], totals);
    assert_eq!(response(api.clone().oneshot(get(drops)).await.unwrap()).await["panels"], json!([]));

    assert_eq!(
        api.clone()
            .oneshot(mutate(
                "/api/overlay/session",
                &owner,
                json!({"revision":2})
            ))
            .await
            .unwrap()
            .status(),
        204
    );
    let cleared = response(api.clone().oneshot(get(drops)).await.unwrap()).await;
    assert_eq!(cleared["drops"], json!([]));
    let cleared_panel = response(api.clone().oneshot(get(panel)).await.unwrap()).await;
    assert!(cleared_panel["panels"][0]["session"]["adjusted_gold_change"].is_null());
    app.db(|db| {
        // A transfer accepted in the reset second belongs to the new session.
        db.execute_batch("INSERT INTO character_events(character,account,event_key,at,kind,amount,previous)
            SELECT 1,78,'after-reset-wallet',session_at,'gold',610,730 FROM stream_overlays WHERE owner=1
            UNION ALL
            SELECT 1,78,'after-reset-deposit',session_at,'storage_deposit',120,NULL FROM stream_overlays WHERE owner=1;")?;
        Ok(())
    }).await.unwrap();
    let new_session = response(api.clone().oneshot(get(panel)).await.unwrap()).await;
    let totals = &new_session["panels"][0]["session"];
    assert_eq!(totals["carried_gold_change"], -120);
    assert_eq!(totals["adjusted_gold_change"], 0);
    settings["split"] = json!(false);
    settings["session_totals"] = json!(false);
    assert_eq!(
        api.clone()
            .oneshot(mutate("/api/overlay", &owner, save(2, &settings)))
            .await
            .unwrap()
            .status(),
        409
    );
    response(
        api.clone()
            .oneshot(mutate("/api/overlay", &owner, save(3, &settings)))
            .await
            .unwrap(),
    )
    .await;
    for url in [panel, drops] {
        assert_eq!(api.clone().oneshot(get(url)).await.unwrap().status(), 404);
    }
    let next = response(
        api.clone()
            .oneshot(mutate("/api/overlay/links", &owner, json!({"revision":4})))
            .await
            .unwrap(),
    )
    .await;
    assert!(next["drops"].is_null());
    let without_totals = response(api.clone().oneshot(get(next["panel"].as_str().unwrap())).await.unwrap()).await;
    assert!(without_totals["panels"][0].get("session").is_none());
    let replacement = response(
        api.clone()
            .oneshot(mutate("/api/overlay/links", &owner, json!({"revision":5})))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(
        api.clone()
            .oneshot(get(next["panel"].as_str().unwrap()))
            .await
            .unwrap()
            .status(),
        404
    );
    assert_eq!(
        api.clone()
            .oneshot(mutate("/api/overlay/revoke", &owner, json!({"revision":6})))
            .await
            .unwrap()
            .status(),
        204
    );
    assert_eq!(
        api.oneshot(get(replacement["panel"].as_str().unwrap()))
            .await
            .unwrap()
            .status(),
        404
    );
}
