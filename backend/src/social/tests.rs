use super::*;
use crate::{router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::Request};
use futures_util::{SinkExt, StreamExt};
use std::time::Duration;
use tokio_tungstenite::{connect_async, tungstenite::{Message, client::IntoClientRequest}};
use tower::ServiceExt;

#[tokio::test]
async fn nearby_players_streams_gear_and_departures_for_current_character_access() {
    let (_tmp, app, friend) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let hash = auth::digest(&credential);
    let at = chrono::Utc::now().timestamp() - 3;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let login = "a".repeat(32);
    let send = async |path: &str, payload: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {credential}"))
        .header("content-type", "application/json").body(Body::from(payload.to_string())).unwrap())
        .await.unwrap();
    let get = async |path: &str| {
        let response = api.clone().oneshot(Request::get(path).header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        let status = response.status();
        let data = serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 32_768).await.unwrap()).unwrap();
        (status, data)
    };
    let report = |at, login: &str| json!({"version":1,"server":"Legion","name":"Blade","at":at,
        "level":51,"game_account_id":17,"game_session":login});
    let response = send("/v1/report", report(at, &login)).await;
    assert_eq!(response.status(), 204);
    assert_eq!(response.headers()["x-sroster-live-players"].to_str().unwrap(), "1");
    let routine = json!({"source":"party","rows":[{"name":"Bard","level":34}]});
    assert_eq!(send("/v1/social", json!({"server":"Legion","name":"Blade","at":at,"game_session":login,
        "observations":{"players":routine,"party":[{"name":"Bard"}]}})).await.status(), 204);
    let path = "/api/characters/1/social?players_only=true";
    let before = get(path).await.1;
    assert_eq!(before["observations"]["players"]["source"], "party");
    assert!(before["observations"].get("party").is_none());
    assert_eq!(get("/api/characters/1/social?players_only=true&taxi_only=true").await.0, 400);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut handshake = format!("ws://{address}/api/live").into_client_request().unwrap();
    handshake.headers_mut().insert("origin", app.origin.parse().unwrap());
    handshake.headers_mut().insert("cookie", format!("sroster_session={friend}").parse().unwrap());
    let (mut socket, _) = connect_async(handshake).await.unwrap();
    socket.send(Message::Text(r#"{"type":"subscribe","views":[{"topic":"nearby_players","character":1}]}"#.into())).await.unwrap();
    let mut next = async || {
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                if let Message::Text(text) = socket.next().await.unwrap().unwrap() {
                    let event: Value = serde_json::from_str(text.as_str()).unwrap();
                    if event["type"] == "view" && event["view"]["topic"] == "nearby_players" {
                        return event["data"].clone();
                    }
                }
            }
        }).await.unwrap()
    };
    assert_eq!(next().await["observations"], before["observations"]);

    let fast = |sequence, teleport, players: Value| json!({"server":"Legion","name":"Blade","at":at,"game_session":login,
        "sequence":sequence,"teleport":teleport,"players":{"players":players}});
    let upload = "/v1/telemetry/live";
    let equipped = json!({"source":"spawns","rows":[{"name":"Scout","guild":"Native guild","gear":[
        {"name":"Native blade","model":1203,"plus":0},{"name":"Native blade","model":1203,"plus":5}]}]});
    let mut own = equipped.clone();
    own["rows"][0]["name"] = json!("BLADE");
    assert_eq!(send(upload, fast(1, 0, own)).await.status(), 400);
    assert_eq!(send(upload, fast(1, 0, equipped.clone())).await.status(), 204);
    let observed = next().await;
    assert_eq!(observed["players_live"], true);
    assert_eq!(observed["observations"]["players"]["rows"][0]["gear"][1]["plus"], 5);
    assert_eq!(get(path).await.1["observations"], observed["observations"]);
    assert_eq!(get("/api/characters/1/social").await.1["observations"]["players"]["source"], "party");
    assert!(!get("/api/characters/1").await.1.to_string().contains("Native blade"));

    let mut sparse = fast(2, 0, Value::Null);
    sparse.as_object_mut().unwrap().remove("players");
    sparse["values"] = json!({"hp":42});
    assert_eq!(send(upload, sparse.clone()).await.status(), 204);
    assert_eq!(get(path).await.1["observations"], observed["observations"]);
    sparse["sequence"] = json!(3);
    sparse["teleport"] = json!(1);
    assert_eq!(send(upload, sparse).await.status(), 204);
    assert_eq!(next().await["observations"], before["observations"]);

    assert_eq!(send(upload, fast(4, 1, json!({"source":"spawns","rows":[]}))).await.status(), 204);
    assert_eq!(next().await["observations"]["players"]["rows"], json!([]));
    assert_eq!(send(upload, fast(1, 0, equipped.clone())).await.status(), 204);
    assert_eq!(get(path).await.1["observations"]["players"]["rows"], json!([]));
    assert_eq!(send(upload, fast(5, 1, Value::Null)).await.status(), 204);
    assert!(next().await["observations"]["players"].is_null());

    assert_eq!(send("/v1/report", report(at + 1, &"b".repeat(32))).await.status(), 204);
    assert!(next().await["observations"].is_null());
    let mut retired = fast(6, 1, equipped);
    retired["at"] = json!(at + 1);
    assert_eq!(send(upload, retired).await.status(), 409);
    app.db(|db| { db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?; Ok(()) }).await.unwrap();
    app.notify();
    assert!(next().await.is_null());
    assert_eq!(get(path).await.0, 404);
    server.abort();
}

#[tokio::test]
async fn focused_academy_stream_tracks_private_roster_and_notice_within_the_current_login() {
    let (_tmp, app, friend) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let hash = auth::digest(&credential);
    let at = chrono::Utc::now().timestamp() - 3;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, payload: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {credential}"))
        .header("content-type", "application/json").body(Body::from(payload.to_string())).unwrap())
        .await.unwrap();
    let read = async |path: &str| {
        let reply = api.clone().oneshot(Request::get(path).header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        let status = reply.status();
        let data = serde_json::from_slice::<Value>(&to_bytes(reply.into_body(), 32_768).await.unwrap()).unwrap();
        (status, data)
    };
    let login = "a".repeat(32);
    let report = |time, session: &str| json!({"version":1,"server":"Legion","name":"Blade","at":time,"level":51,
        "game_account_id":17,"game_session":session});
    let accepted = send("/v1/report", report(at, &login)).await;
    assert_eq!(accepted.status(), 204);
    assert_eq!(accepted.headers()["x-sroster-live-academy"].to_str().unwrap(), "1");
    let routine = json!({"game_locale":22,"academy":[{"name":"Blade","member_type":0}],
        "academy_notice":{"title":"First notice","body":"Old snapshot"},"guild":[{"name":"Guild fixture"}]});
    assert_eq!(send("/v1/social", json!({"server":"Legion","name":"Blade","at":at,"game_session":login,
        "observations":routine})).await.status(), 204);
    let compact = "/api/characters/1/social?academy_only=true";
    let prior = read(compact).await.1;
    assert_eq!(prior["observations"]["academy"][0]["role"], "guardian");
    assert_eq!(prior["observations"]["academy_notice"]["title"], "First notice");
    assert!(prior["observations"].get("guild").is_none());
    assert_eq!(read("/api/characters/1/social?academy_only=true&guild_only=true").await.0, 400);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut handshake = format!("ws://{address}/api/live").into_client_request().unwrap();
    handshake.headers_mut().insert("origin", app.origin.parse().unwrap());
    handshake.headers_mut().insert("cookie", format!("sroster_session={friend}").parse().unwrap());
    let (mut socket, _) = connect_async(handshake).await.unwrap();
    socket.send(Message::Text(r#"{"type":"subscribe","views":[{"topic":"academy","character":1}]}"#.into())).await.unwrap();
    let mut next = async || {
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                if let Message::Text(text) = socket.next().await.unwrap().unwrap() {
                    let event: Value = serde_json::from_str(text.as_str()).unwrap();
                    if event["type"] == "view" && event["view"]["topic"] == "academy" {
                        return event["data"].clone();
                    }
                }
            }
        }).await.unwrap()
    };
    assert_eq!(next().await["observations"], prior["observations"]);

    let path = "/v1/telemetry/live";
    let fast = |stamp, sequence, session: &str, academy: Value| json!({"server":"Legion","name":"Blade","at":stamp,
        "game_session":session,"sequence":sequence,"teleport":0,"academy":academy});
    let live_roster = json!({"game_locale":22,"academy":[{"name":"Blade","member_type":0},
        {"name":"Scout","member_type":2,"online":true},{"name":"New class","member_type":15}],
        "academy_notice":{"title":"Résumé","body":"Today\nOutside"}});
    let mut unrelated = live_roster.clone();
    unrelated["academy"][0]["name"] = json!("Different reporter");
    unrelated.as_object_mut().unwrap().remove("academy_notice");
    assert_eq!(send(path, fast(at, 1, &login, unrelated)).await.status(), 400);
    let mut native_id = live_roster.clone();
    native_id["academy_id"] = json!(237);
    assert_eq!(send(path, fast(at, 1, &login, native_id)).await.status(), 422);
    assert_eq!(send(path, fast(at, 1, &login, live_roster.clone())).await.status(), 204);
    let live = next().await;
    assert_eq!(live["academy_live"], true);
    assert_eq!(live["observations"]["academy"][1]["role"], "apprentice");
    assert_eq!(live["observations"]["academy"][1]["online"], true);
    assert_eq!(live["observations"]["academy"][2]["member_type"], 15);
    assert!(live["observations"]["academy"][2].get("role").is_none());
    assert_eq!(live["observations"]["academy_notice"]["body"], "Today\nOutside");
    assert_eq!(read(compact).await.1["observations"], live["observations"]);
    assert_eq!(read("/api/characters/1/social").await.1["observations"]["academy_notice"]["title"], "First notice");
    assert!(!read("/api/telemetry").await.1.to_string().contains("Résumé"));

    let mut positions_only = fast(at, 2, &login, Value::Null);
    positions_only.as_object_mut().unwrap().remove("academy");
    positions_only["values"] = json!({"hp":42});
    assert_eq!(send(path, positions_only).await.status(), 204);
    assert_eq!(read(compact).await.1["observations"], live["observations"]);
    let mut blank = live_roster.clone();
    blank["academy_notice"] = json!({"title":"","body":""});
    assert_eq!(send(path, fast(at, 3, &login, blank)).await.status(), 204);
    assert_eq!(next().await["observations"]["academy_notice"], json!({"title":"","body":""}));
    assert_eq!(send(path, fast(at, 4, &login, json!({"academy":null}))).await.status(), 204);
    assert!(next().await["observations"]["academy"].is_null());
    assert_eq!(send(path, fast(at, 5, &login, json!({"academy":[]}))).await.status(), 204);
    assert_eq!(next().await["observations"]["academy"], json!([]));

    let relog = "b".repeat(32);
    assert_eq!(send("/v1/report", report(at + 1, &relog)).await.status(), 204);
    assert!(next().await["observations"].is_null());
    assert_eq!(send(path, fast(at + 1, 6, &login, live_roster.clone())).await.status(), 409);
    assert_eq!(send(path, fast(at + 1, 7, &relog, live_roster)).await.status(), 204);
    assert_eq!(next().await["academy_live"], true);
    app.db(|db| { db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?; Ok(()) }).await.unwrap();
    app.notify();
    assert!(next().await.is_null());
    assert_eq!(read(compact).await.0, 404);
    server.abort();
}

#[tokio::test]
async fn focused_taxi_stream_delivers_native_time_and_falls_back_with_current_scope() {
    let (_tmp, app, friend) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let hash = auth::digest(&credential);
    let at = chrono::Utc::now().timestamp() - 3;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, payload: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {credential}"))
        .header("content-type", "application/json").body(Body::from(payload.to_string())).unwrap())
        .await.unwrap().status();
    let read = async |path: &str| {
        let reply = api.clone().oneshot(Request::get(path).header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        let status = reply.status();
        let data = serde_json::from_slice::<Value>(&to_bytes(reply.into_body(), 32_768).await.unwrap()).unwrap();
        (status, data)
    };
    let session = "a".repeat(32);
    let report = |time, login: &str| json!({"version":1,"server":"Legion","name":"Blade","at":time,"level":51,
        "game_account_id":17,"game_session":login});
    assert_eq!(send("/v1/report", report(at, &session)).await, 204);
    assert_eq!(send("/v1/social", json!({"server":"Legion","name":"Blade","at":at,"game_session":session,
        "observations":{"taxi":[{"name":"Guest","remaining":120,"party":true,"exchanging":false}],
            "guild":[{"name":"Guild fixture"}]}})).await, 204);
    let full = "/api/characters/1/social";
    let compact = "/api/characters/1/social?taxi_only=true";
    let regular = read(compact).await.1;
    assert_eq!(regular["observations"]["taxi"][0]["remaining"], 120);
    assert!(regular["observations"].get("guild").is_none());

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut handshake = format!("ws://{address}/api/live").into_client_request().unwrap();
    handshake.headers_mut().insert("origin", app.origin.parse().unwrap());
    handshake.headers_mut().insert("cookie", format!("sroster_session={friend}").parse().unwrap());
    let (mut socket, _) = connect_async(handshake).await.unwrap();
    socket.send(Message::Text(r#"{"type":"subscribe","views":[{"topic":"taxi","character":1}]}"#.into())).await.unwrap();
    let mut frame = async || {
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                if let Message::Text(text) = socket.next().await.unwrap().unwrap() {
                    let event: Value = serde_json::from_str(text.as_str()).unwrap();
                    if event["type"] == "view" && event["view"]["topic"] == "taxi" {
                        return event["data"].clone();
                    }
                }
            }
        }).await.unwrap()
    };
    assert_eq!(frame().await["observations"], regular["observations"]);
    let path = "/v1/telemetry/live";
    let fast = |sequence, rows: Value| json!({"server":"Legion","name":"Blade","at":at,"game_session":session,
        "sequence":sequence,"teleport":0,"observed_at":at+1,"taxi":{"rows":rows}});
    let passenger = |remaining, party, exchanging| json!([{"name":"Guest","remaining":remaining,
        "party":party,"exchanging":exchanging}]);
    assert_eq!(send(path, fast(1, passenger(135, true, true))).await, 204);
    let live = frame().await;
    assert_eq!(live["at"], at + 1);
    assert_eq!(live["taxi_live"], true);
    assert_eq!(live["observations"]["taxi"][0]["remaining"], 135);
    assert_eq!(live["observations"]["taxi"][0]["exchanging"], true);
    assert_eq!(live["observations"], read(compact).await.1["observations"]);
    assert_eq!(read(full).await.1["observations"]["taxi"], regular["observations"]["taxi"]);
    assert!(!read("/api/telemetry").await.1.to_string().contains("taxi"));

    assert_eq!(send(path, fast(2, json!([{"name":"Guest","player_id":99}]))).await, 422);
    assert_eq!(send(path, fast(3, passenger(-1, false, false))).await, 204);
    assert_eq!(frame().await["observations"]["taxi"][0]["remaining"], -1);
    assert_eq!(send(path, fast(2, passenger(7, true, false))).await, 204);
    assert_eq!(read(compact).await.1["observations"]["taxi"][0]["remaining"], -1);
    assert_eq!(send(path, fast(4, Value::Null)).await, 204);
    assert!(frame().await["observations"]["taxi"].is_null());
    assert_eq!(send(path, fast(5, json!([]))).await, 204);
    assert_eq!(frame().await["observations"]["taxi"], json!([]));

    let mut older = fast(6, Value::Null);
    older.as_object_mut().unwrap().remove("taxi");
    older["values"] = json!({"hp":100});
    assert_eq!(send(path, older).await, 204);
    assert_eq!(frame().await["observations"], regular["observations"]);
    assert_eq!(send(path, fast(7, passenger(18, true, false))).await, 204);
    assert_eq!(frame().await["taxi_live"], true);
    app.db(|db| { db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?; Ok(()) }).await.unwrap();
    app.notify();
    assert!(frame().await.is_null());
    assert_eq!(read(compact).await.0, 404);
    server.abort();
}

#[tokio::test]
async fn guild_stream_keeps_native_authority_and_presence_bound_to_the_current_guild() {
    let (_tmp, app, friend) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let hash = auth::digest(&credential);
    let at = chrono::Utc::now().timestamp() - 3;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = async |path: &str, payload: Value| api.clone().oneshot(Request::post(path)
        .header("authorization", format!("Bearer {credential}"))
        .header("content-type", "application/json").body(Body::from(payload.to_string())).unwrap())
        .await.unwrap();
    let read = async |path: &str| {
        let reply = api.clone().oneshot(Request::get(path).header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        let status = reply.status();
        let data = serde_json::from_slice::<Value>(&to_bytes(reply.into_body(), 32_768).await.unwrap()).unwrap();
        (status, data)
    };
    let login = "a".repeat(32);
    let report = |time, guild: &str| json!({"version":1,"server":"Legion","name":"Blade","at":time,"level":51,
        "guild":guild,"game_account_id":17,"game_session":login});
    let accepted = send("/v1/report", report(at, "North")).await;
    assert_eq!(accepted.status(), 204);
    assert_eq!(accepted.headers()["x-sroster-live-guild"].to_str().unwrap(), "1");
    let observations = |guild: &str, online, union: Value| json!({"game_locale":22,
        "guild":[{"name":"Blade","authority":1,"member_class":0,"level":51,"online":true},
                 {"name":format!("{guild} Member"),"authority":4,"member_class":5,"online":online}],
        "guild_union":union});
    let legacy = observations("North", false, json!([]));
    assert_eq!(send("/v1/social", json!({"server":"Legion","name":"Blade","at":at,"game_session":login,
        "observations":legacy})).await.status(), 204);
    let guild_path = "/api/characters/1/social?guild_only=true";
    let initial = read(guild_path).await.1;
    assert_eq!(initial["guild_name"], "North");
    assert_eq!(initial["observations"]["guild"][1]["role"], "staff");
    assert_eq!(initial["observations"]["guild"][1]["authorities"]["union"], true);
    assert!(initial["observations"].get("game_locale").is_none());
    assert!(initial["observations"].get("party").is_none());

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut handshake = format!("ws://{address}/api/live").into_client_request().unwrap();
    handshake.headers_mut().insert("origin", app.origin.parse().unwrap());
    handshake.headers_mut().insert("cookie", format!("sroster_session={friend}").parse().unwrap());
    let (mut socket, _) = connect_async(handshake).await.unwrap();
    socket.send(Message::Text(r#"{"type":"subscribe","views":[{"topic":"guild_roster","character":1}]}"#.into())).await.unwrap();
    let mut next = async || {
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                if let Message::Text(text) = socket.next().await.unwrap().unwrap() {
                    let event: Value = serde_json::from_str(text.as_str()).unwrap();
                    if event["type"] == "view" && event["view"]["topic"] == "guild_roster" {
                        return event["data"].clone();
                    }
                }
            }
        }).await.unwrap()
    };
    assert_eq!(next().await["observations"], initial["observations"]);
    let path = "/v1/telemetry/live";
    let fast = |report_at, sequence, name: Option<&str>, roster: Value| json!({"server":"Legion","name":"Blade","at":report_at,
        "game_session":login,"sequence":sequence,"teleport":0,"guild":{"name":name,"observations":roster}});
    let mut roster = observations("North", true, json!([{"name":"North","count":2,"master":"Blade"}]));
    roster["guild"][1]["region"] = json!(25000);
    roster["guild"][1]["zone"] = json!("Native town");
    assert_eq!(send(path, fast(at, 1, Some("North"), roster)).await.status(), 204);
    let live = next().await;
    assert_eq!(live["guild_live"], true);
    assert_eq!(live["observations"]["guild"][1]["online"], true);
    assert_eq!(live["observations"]["guild"][1]["zone"], "Native town");
    assert_eq!(live["observations"]["guild_union"][0]["count"], 2);
    assert_eq!(live["observations"], read(guild_path).await.1["observations"]);
    assert_eq!(read("/api/characters/1/social").await.1["observations"]["guild"], initial["observations"]["guild"]);
    assert!(!read("/api/telemetry").await.1.to_string().contains("North Member"));

    let mut renewal = fast(at, 2, Some("North"), Value::Null);
    renewal.as_object_mut().unwrap().remove("guild");
    renewal["values"] = json!({"hp":42});
    assert_eq!(send(path, renewal).await.status(), 204);
    assert_eq!(send(path, fast(at, 1, Some("North"), legacy)).await.status(), 204);
    assert_eq!(read(guild_path).await.1["observations"], live["observations"]);
    let wrong_union = observations("North", true, json!([{"name":"Wrong Guild"}]));
    assert_eq!(send(path, fast(at, 3, Some("North"), wrong_union)).await.status(), 400);
    let unavailable = json!({"guild":null,"guild_union":[]});
    assert_eq!(send(path, fast(at, 3, Some("North"), unavailable)).await.status(), 204);
    let partial = next().await;
    assert!(partial["observations"]["guild"].is_null());
    assert_eq!(partial["observations"]["guild_union"], json!([]));

    let south = observations("South", true, json!([]));
    assert_eq!(send(path, fast(at, 4, Some("South"), south.clone())).await.status(), 204);
    let transitioning = next().await;
    assert!(transitioning["guild_name"].is_null());
    assert!(transitioning["observations"].is_null());
    assert_eq!(transitioning["fresh"], false);
    assert_eq!(send("/v1/report", report(at + 1, "South")).await.status(), 204);
    assert_eq!(next().await["guild_name"], "South");
    assert_eq!(send(path, fast(at, 5, Some("South"), south.clone())).await.status(), 409);
    assert_eq!(send(path, fast(at + 1, 6, Some("South"), south)).await.status(), 204);
    assert_eq!(next().await["observations"]["guild"][1]["name"], "South Member");
    app.db(|db| { db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1", [])?; Ok(()) }).await.unwrap();
    app.notify();
    assert!(next().await.is_null());
    assert_eq!(read(guild_path).await.0, 404);
    server.abort();
}

#[tokio::test]
async fn social_frames_require_a_matching_report_and_follow_current_grants() {
    let (_temp, app, friend) = fixture().await;
    let credential = format!("sroster_{}", auth::random());
    let hash = auth::digest(&credential);
    let at = chrono::Utc::now().timestamp();
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1",[hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1",[at-10])?;
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let send = |req: Request<Body>| {
        let api = api.clone();
        async move {
            let reply = api.oneshot(req).await.unwrap();
            let status = reply.status();
            let bytes = to_bytes(reply.into_body(),80_000).await.unwrap();
            (status, serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null))
        }
    };
    let read = |path: &str| Request::get(path).header("cookie",format!("sroster_session={friend}"))
        .body(Body::empty()).unwrap();
    let publish = |route: &str, body: Value| Request::post(route)
        .header("authorization",format!("Bearer {credential}"))
        .header("content-type","application/json").body(Body::from(body.to_string())).unwrap();
    let session = "a".repeat(32);
    let base = |time, game_session: &str, guild: &str| publish("/v1/report",json!({
        "version":1,"server":"Legion","name":"Blade","level":50,"at":time,
        "game_account_id":17,"game_session":game_session,"guild":guild,"game_locale":22,
    }));
    let observations = json!({
        "game_locale":22,
        "party":[{"name":"Bard","level":51,"hp":3,"mp":10,"nearby":false,"remote_region":32769,"zone":"Donwhang Stone Cave"},
            {"name":"Cleric","nearby":true,"position":{"region":32769,"x":14,"y":-52},"zone":"Donwhang Stone Cave","distance":0},
            {"name":"Mage","nearby":true,"position":{"region":25000,"x":14,"y":-52}}],
        "guild":[{"name":"Bard","level":51,"online":true,"region":32769,"zone":"Donwhang Stone Cave"},
            {"name":"Cleric","level":53,"online":false,"authority":0},
            {"name":"Mage","online":true,"region":25000,"authority":u32::MAX},
            {"name":"Scout","online":false,"authority":0x8000_0015u32}],
        "guild_union":[{"name":"Guild A","level":5,"count":23,"master":"Bard"},
            {"name":"Partner guild","master":"Mage"}],
        "academy":[{"name":"Blade","member_type":0},{"name":"Scout","member_type":1},
            {"name":"Cleric","member_type":2},{"name":"Bard","member_type":7},{"name":"Mage"}],
        "academy_notice":{"title":"Practice this week","body":"Bring supplies.\nMeet at the gate."},
        "players":{"source":"spawns","rows":[{"name":"Visitor","guild":"Fixture","level":66,
            "position":{"region":23943,"x":14,"y":210,"estimated":true},
            "gear":[{"name":"Test ring","model":1,"level":66,"degree":8,"plus":0}]},
            {"name":"Unarmed","gear":[]},{"name":"Unobserved","gear":null}]},
        "taxi":[{"name":"Guest","level":30,"remaining":0,"party":true,"exchanging":false},
            {"name":"Pending","remaining":-1,"party":false}],
    });
    let side = |time, game_session: &str, values: Value| publish("/v1/social",json!({
        "server":"Legion","name":"Blade","at":time,"game_session":game_session,"observations":values,
    }));
    let path = "/api/characters/1/social";
    assert_eq!(send(Request::get(path).body(Body::empty()).unwrap()).await.0,StatusCode::UNAUTHORIZED);
    assert_eq!(send(read(path)).await.1["observations"],Value::Null);
    assert_eq!(send(side(at,&session,observations.clone())).await.0,StatusCode::CONFLICT);
    assert_eq!(send(base(at,&session,"Guild A")).await.0,StatusCode::NO_CONTENT);
    assert_eq!(send(side(at,&"b".repeat(32),observations.clone())).await.0,StatusCode::CONFLICT);
    let mut invalid = observations.clone();
    invalid["party"][0]["hp"] = json!(11);
    assert_eq!(send(side(at,&session,invalid)).await.0,StatusCode::BAD_REQUEST);
    let mut invalid = observations.clone();
    invalid["party"][0]["position"] = json!({"region":22,"x":3,"y":5});
    assert_eq!(send(side(at,&session,invalid)).await.0,StatusCode::BAD_REQUEST);
    let mut invalid = observations.clone();
    invalid["party"][0].as_object_mut().unwrap().remove("remote_region");
    assert_eq!(send(side(at,&session,invalid)).await.0,StatusCode::BAD_REQUEST);
    let mut invalid = observations.clone();
    invalid["party"][1]["position"]["region"] = Value::Null;
    assert_eq!(send(side(at,&session,invalid)).await.0,StatusCode::BAD_REQUEST);
    let mut invalid = observations.clone();
    invalid["party"][1]["distance"] = json!(-1);
    assert_eq!(send(side(at,&session,invalid)).await.0,StatusCode::BAD_REQUEST);
    let mut invalid = observations.clone();
    invalid["guild"][1]["zone"] = json!("Private zone");
    assert_eq!(send(side(at,&session,invalid)).await.0,StatusCode::BAD_REQUEST);
    let mut invalid = observations.clone();
    invalid["guild"][0]["region"] = json!(0);
    assert_eq!(send(side(at,&session,invalid)).await.0,StatusCode::BAD_REQUEST);
    let mut invalid = observations.clone();
    invalid["guild"][2]["role"] = json!("master");
    assert_eq!(send(side(at,&session,invalid)).await.0,StatusCode::BAD_REQUEST);
    let mut invalid = observations.clone();
    invalid["guild"][0]["authorities"] = json!({"join":true,"withdraw":true,"union":true,"storage":true,"notice":true});
    assert_eq!(send(side(at,&session,invalid)).await.0,StatusCode::BAD_REQUEST);
    let mut invalid = observations.clone();
    invalid["academy"][1]["role"] = json!("guardian");
    assert_eq!(send(side(at,&session,invalid)).await.0,StatusCode::BAD_REQUEST);
    let mut invalid = observations.clone();
    invalid["academy"][0]["name"] = json!("blade");
    assert_eq!(send(side(at,&session,invalid)).await.0,StatusCode::BAD_REQUEST);
    let mut invalid = observations.clone();
    invalid["academy_notice"]["title"] = json!("x".repeat(129));
    assert_eq!(send(side(at,&session,invalid)).await.0,StatusCode::BAD_REQUEST);
    let mut invalid = observations.clone();
    invalid["game_locale"] = json!(18);
    assert_eq!(send(side(at,&session,invalid)).await.0,StatusCode::BAD_REQUEST);
    let mut invalid = observations.clone();
    invalid["players"]["source"] = json!("party");
    assert_eq!(send(side(at,&session,invalid)).await.0,StatusCode::BAD_REQUEST);
    let mut invalid = observations.clone();
    invalid["players"]["source"] = json!("nearby");
    assert_eq!(send(side(at,&session,invalid)).await.0,StatusCode::BAD_REQUEST);
    let mut invalid = observations.clone();
    invalid["players"]["rows"][0]["gear"][0]["instance_id"] = json!(17);
    assert_eq!(send(side(at,&session,invalid)).await.0,StatusCode::UNPROCESSABLE_ENTITY);
    let mut invalid = observations.clone();
    invalid["taxi"][1]["name"] = json!("guest");
    assert_eq!(send(side(at,&session,invalid)).await.0,StatusCode::BAD_REQUEST);
    let mut invalid = observations.clone();
    invalid["taxi"][0]["player_id"] = json!(114);
    assert_eq!(send(side(at,&session,invalid)).await.0,StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(send(side(at,&session,observations)).await.0,StatusCode::NO_CONTENT);
    assert_eq!(send(side(at,&session,json!({"party":[]}))).await.0,StatusCode::NO_CONTENT);
    let accepted = send(read(path)).await.1;
    assert_eq!(accepted["observations"]["party"][0]["hp"],3);
    assert_eq!(accepted["observations"]["party"][0]["remote_region"],32769);
    assert_eq!(accepted["observations"]["party"][0]["zone"],"Donwhang Stone Cave");
    assert!(accepted["observations"]["party"][0]["position"].is_null());
    assert_eq!(accepted["observations"]["party"][1]["zone"],"Donwhang Stone Cave");
    assert_eq!(accepted["observations"]["party"][1]["distance"].as_f64(),Some(0.0));
    assert!(accepted["observations"]["party"][2].get("zone").is_none());
    assert!(accepted["observations"]["party"][2].get("distance").is_none());
    assert_eq!(accepted["observations"]["guild"][0]["region"],32769);
    assert_eq!(accepted["observations"]["guild"][0]["zone"],"Donwhang Stone Cave");
    assert_eq!(accepted["observations"]["guild"][0]["role"],"master");
    assert!(accepted["observations"]["guild"][0].get("authorities").is_none());
    assert!(accepted["observations"]["guild"][1].get("zone").is_none());
    assert_eq!(accepted["observations"]["guild"][1]["role"],"member");
    assert_eq!(accepted["observations"]["guild"][1]["authorities"],
        json!({"join":false,"withdraw":false,"union":false,"storage":false,"notice":false}));
    assert_eq!(accepted["observations"]["guild"][2]["region"],25000);
    assert!(accepted["observations"]["guild"][2].get("zone").is_none());
    assert_eq!(accepted["observations"]["guild"][2]["role"],"member");
    assert_eq!(accepted["observations"]["guild"][2]["authority"],json!(u32::MAX));
    assert_eq!(accepted["observations"]["guild"][2]["authorities"],
        json!({"join":true,"withdraw":true,"union":true,"storage":true,"notice":true}));
    assert_eq!(accepted["observations"]["guild"][3]["authority"],json!(0x8000_0015u32));
    assert_eq!(accepted["observations"]["guild"][3]["authorities"],
        json!({"join":true,"withdraw":false,"union":true,"storage":false,"notice":true}));
    assert!(accepted["observations"].get("game_locale").is_none());
    let academy = accepted["observations"]["academy"].as_array().unwrap();
    assert_eq!(academy[0]["role"],"guardian");
    assert_eq!(academy[1]["role"],"assistant");
    assert_eq!(academy[2]["role"],"apprentice");
    assert_eq!(academy[3]["member_type"],7);
    assert!(academy[3].get("role").is_none());
    assert!(academy[4].get("role").is_none());
    assert_eq!(accepted["observations"]["academy_notice"],
        json!({"title":"Practice this week","body":"Bring supplies.\nMeet at the gate."}));
    assert_eq!(accepted["observations"]["players"]["source"],"spawns");
    assert_eq!(accepted["observations"]["players"]["rows"][0]["position"]["estimated"],true);
    assert_eq!(accepted["observations"]["players"]["rows"][0]["gear"][0]["plus"],0);
    assert_eq!(accepted["observations"]["players"]["rows"][1]["gear"],json!([]));
    assert!(accepted["observations"]["players"]["rows"][2]["gear"].is_null());
    assert_eq!(accepted["observations"]["taxi"][0]["remaining"],0);
    assert_eq!(accepted["observations"]["taxi"][1]["remaining"],-1);
    assert_eq!(accepted["observations"]["taxi"][1]["party"],false);
    assert!(accepted["observations"]["taxi"][1]["level"].is_null());
    assert!(accepted["now"].as_i64().unwrap() >= accepted["received_at"].as_i64().unwrap());
    assert!(accepted.get("game_session").is_none());
    assert!(send(read("/api/characters/1")).await.1["character"].get("observations").is_none());

    assert_eq!(send(base(at+1,&session,"Guild A")).await.0,StatusCode::NO_CONTENT);
    assert_eq!(send(read(path)).await.1["at"],at);
    app.db(|db| { db.execute("UPDATE social_frames SET received=unixepoch()-91 WHERE character=1",[])?; Ok(()) }).await.unwrap();
    assert_eq!(send(read(path)).await.1["fresh"],false);
    assert_eq!(send(base(at+2,&session,"Guild B")).await.0,StatusCode::NO_CONTENT);
    assert_eq!(send(read(path)).await.1["observations"],Value::Null);
    let other_guild = json!({"game_locale":18,"party":[],"guild":[{"name":"Bard","authority":31}],"guild_union":[
        {"name":"Guild A","master":"Bard"},{"name":"Guild B","master":"Absent player"},
    ],"academy":[{"name":"Blade","member_type":1}]});
    assert_eq!(send(side(at+2,&session,other_guild)).await.0,StatusCode::NO_CONTENT);
    let changed_guild = send(read(path)).await.1;
    assert!(changed_guild["observations"]["guild"][0].get("role").is_none());
    assert!(changed_guild["observations"]["guild"][0].get("authorities").is_none());
    assert_eq!(changed_guild["observations"]["guild"][0]["authority"],31);
    assert!(changed_guild["observations"]["academy"][0].get("role").is_none());
    assert!(changed_guild["observations"].get("academy_notice").is_none());
    assert!(changed_guild["observations"]["players"].is_null());
    assert!(changed_guild["observations"]["taxi"].is_null());
    assert_eq!(send(base(at+3,&"c".repeat(32),"Guild B")).await.0,StatusCode::NO_CONTENT);
    assert_eq!(send(read(path)).await.1["observations"],Value::Null);
    assert_eq!(send(side(at+2,&session,json!({"party":[]}))).await.0,StatusCode::CONFLICT);
    let next_session = "c".repeat(32);
    let new_values = json!({"game_locale":22,"guild":[],"players":{"source":"party","rows":[]},"taxi":[],
        "academy":[{"name":"Blade","member_type":2}],"academy_notice":{"title":"","body":""}});
    assert_eq!(send(side(at+3,&next_session,new_values)).await.0,StatusCode::NO_CONTENT);
    assert_eq!(send(read(path)).await.1["observations"]["guild"],json!([]));
    assert_eq!(send(read(path)).await.1["observations"]["players"]["rows"],json!([]));
    assert_eq!(send(read(path)).await.1["observations"]["taxi"],json!([]));
    assert_eq!(send(read(path)).await.1["observations"]["academy_notice"],json!({"title":"","body":""}));

    assert_eq!(send(base(at+4,&next_session,"Guild B")).await.0,StatusCode::NO_CONTENT);
    let ranked = json!({"game_locale":22,"guild":[
        {"name":"Blade","member_class":0,"authority":1},
        {"name":"Bard","member_class":5,"authority":u32::MAX},
        {"name":"Mage","member_class":10},
        {"name":"Other","member_class":17},
    ],"guild_union":[],"players":{"source":"party","rows":[]},"taxi":[]});
    for (index, key, invalid_value) in [(0usize, "name", json!("Other reporter")),
        (1, "member_class", Value::Null), (1, "member_class", json!(0))] {
        let mut invalid = ranked.clone();
        invalid["guild"][index][key] = invalid_value;
        assert_eq!(send(side(at+4,&next_session,invalid)).await.0,StatusCode::BAD_REQUEST);
    }
    let mut invalid = ranked.clone();
    invalid["game_locale"] = json!(18);
    assert_eq!(send(side(at+4,&next_session,invalid)).await.0,StatusCode::BAD_REQUEST);
    assert_eq!(send(side(at+4,&next_session,ranked)).await.0,StatusCode::NO_CONTENT);
    let ranked = send(read(path)).await.1;
    let guild = &ranked["observations"]["guild"];
    assert_eq!(guild[0]["role"], "master");
    assert_eq!(guild[0]["authorities"]["storage"], false);
    assert_eq!(guild[1]["role"], "staff");
    assert_eq!(guild[2]["role"], "member");
    assert_eq!(guild[3]["member_class"], 17);
    assert!(guild[3].get("role").is_none());
    app.db(|db| {
        db.execute("UPDATE sroster_installation SET revoked_at=CURRENT_TIMESTAMP WHERE id=1", [])?;
        Ok(())
    }).await.unwrap();
    assert!(send(read(path)).await.1["observations"]["players"].is_null());
    assert!(send(read(path)).await.1["observations"]["taxi"].is_null());
    app.db(|db| { db.execute("DELETE FROM sroster_friendgrant",[])?; Ok(()) }).await.unwrap();
    assert_eq!(send(read(path)).await.0,StatusCode::NOT_FOUND);
}
