use crate::{auth, router, tests::fixture};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use futures_util::{SinkExt, StreamExt};
use rusqlite::params;
use serde_json::{Value, json};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{Message, client::IntoClientRequest}};
use tower::ServiceExt;

async fn guild_frame(socket: &mut WebSocketStream<MaybeTlsStream<TcpStream>>) -> Value {
    tokio::time::timeout(Duration::from_secs(3), async {
        while let Some(message) = socket.next().await {
            if let Message::Text(text) = message.unwrap() {
                let wire: Value = serde_json::from_str(text.as_str()).unwrap();
                if wire["type"] == "view" {
                    assert_eq!(wire["view"], json!({"topic":"guild_storage","character":1,"same_guild":true}));
                    return wire["data"].clone();
                }
            }
        }
        panic!("Guild storage subscription closed");
    }).await.unwrap()
}

#[tokio::test]
async fn guild_evidence_tracks_stock_observers_and_current_character_grants() {
    let (_temp, app, friend) = fixture().await;
    let api = router(app.clone());
    let publisher = format!("sroster_{}", auth::random());
    let hash = auth::digest(&publisher);
    let owner = auth::random();
    let owner_hash = auth::digest(&owner);
    let now = chrono::Utc::now().timestamp() - 12;
    app.db(move |db| {
        db.execute("INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)",[owner_hash])?;
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1",[hash])?;
        db.execute("UPDATE sroster_character SET latest=?1,reported_at=?2 WHERE id=1",params![json!({"level":10,"guild":"Birch"}).to_string(),now])?;
        db.execute("INSERT INTO sroster_character(id,name,server,reported_at,received_at,latest,xp_samples,owner_id,installation_id)
                    SELECT 2,'Bard',server,reported_at,received_at,latest,xp_samples,owner_id,installation_id FROM sroster_character WHERE id=1",[])?;
        db.execute("INSERT INTO sroster_gameaccount(owner_id,server,number) VALUES(1,'Legion',77)", [])?;
        db.execute("UPDATE sroster_character SET account_id=last_insert_rowid() WHERE id=1", [])?;
        db.execute("INSERT INTO social_frames(character,installation,account,session,guild)
                    SELECT id,installation_id,account_id,?1,'Birch' FROM sroster_character WHERE id=1", ["a".repeat(32)])?;
        Ok(())
    }).await.unwrap();
    let send = async |id: i64, name: &str, delta: i64, store: Value| {
        app.db(move |db| {
            db.execute(
                "UPDATE sroster_character SET reported_at=?2 WHERE id=?1",
                params![id, now + delta],
            )?;
            Ok(())
        })
        .await
        .unwrap();
        api.clone().oneshot(Request::post("/v1/containers").header("authorization",format!("Bearer {publisher}")).header("content-type","application/json")
            .body(Body::from(json!({"at":now+delta,"name":name,"server":"Legion","containers":{"guild":store}}).to_string())).unwrap()).await.unwrap().status()
    };
    let read = async |session: &str, suffix: &str| {
        let response = api
            .clone()
            .oneshot(
                Request::get(format!("/api/history/guild-storage{suffix}"))
                    .header("cookie", format!("sroster_session={session}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        let body: Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10_000).await.unwrap()).unwrap();
        (status, body)
    };
    let unknown = json!({"size":4,"items":[],"gold":0});
    assert_eq!(send(1, "Blade", 0, unknown.clone()).await, 204);
    assert_eq!(read(&owner, "").await.1["guilds"], json!([]));
    assert_eq!(read("", "").await.0, 401);
    assert_eq!(read(&owner, "?same_guild=true").await.0, 400);

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
    request.headers_mut().insert("origin", app.origin.parse().unwrap());
    request.headers_mut().insert("cookie", format!("sroster_session={friend}").parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    socket.send(Message::Text(json!({"type":"subscribe","views":[
        {"topic":"guild_storage","character":1,"same_guild":true}
    ]}).to_string().into())).await.unwrap();
    assert_eq!(guild_frame(&mut socket).await["guilds"], json!([]));
    let populated = json!({"size":4,"items":[
        {"slot":1,"name":"Willow","quantity":4},
        {"slot":2,"name":"Shield","quantity":1,"model":41,"plus":7,"roll_source":{"family":4,"variance":31 << 15}}
    ],"gold":42,"observed":true});
    assert_eq!(send(1, "Blade", 1, populated.clone()).await, 204);
    let blade_storage = guild_frame(&mut socket).await;
    assert_eq!(blade_storage, read(&friend, "?character=1&same_guild=true").await.1);
    assert_eq!(read(&owner, "?character=2").await.1["guilds"], json!([]));
    assert_eq!(read(&owner, "?character=2&same_guild=true").await.1, blade_storage);
    assert_eq!(read(&friend, "?character=2&same_guild=true").await.0, 404);
    assert_eq!(
        send(
            2,
            "Bard",
            2,
            json!({"size":4,"items":[{"slot":1,"name":"Birch leaf","quantity":2}]})
        )
        .await,
        204
    );
    let initial = read(&owner, "").await.1;
    assert_eq!(initial["guilds"].as_array().unwrap().len(), 1);
    let group = &initial["guilds"][0];
    assert_eq!(group["guild"], "Birch");
    assert_eq!(group["observers"][0]["character"], "Bard");
    assert!(group["observers"][0]["contents"].get("gold").is_none());
    assert_eq!(group["observers"][1]["character"], "Blade");
    assert_eq!(group["observers"][1]["contents"]["gold"], 42);
    assert!(group["observers"][1]["contents"].get("observed").is_none());
    let shield = &group["observers"][1]["contents"]["items"][1];
    assert_eq!(shield["stat_rolls"]["block_rate"], 100);
    assert!(shield.get("roll_source").is_none());
    let friend_view = read(&friend, "").await.1;
    assert_eq!(read(&friend, "?character=1&same_guild=true").await.1, blade_storage);
    assert_eq!(read(&owner, "?character=1&same_guild=true").await.1, initial);
    assert_eq!(
        friend_view["guilds"][0]["observers"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        friend_view["guilds"][0]["observers"][0]["character"],
        "Blade"
    );
    assert_eq!(read(&friend, "?character=2").await.0, 404);
    assert_eq!(
        read(&owner, "?character=2").await.1["guilds"][0]["observers"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(send(1, "Blade", 3, populated.clone()).await, 204);
    let repeat = read(&friend, "").await.1;
    assert_eq!(guild_frame(&mut socket).await, repeat);
    assert_eq!(repeat["guilds"][0]["observers"][0]["changed_at"], now + 1);
    assert_eq!(repeat["guilds"][0]["observers"][0]["at"], now + 3);
    assert_eq!(send(1, "Blade", 4, Value::Null).await, 204);
    let unavailable = read(&friend, "").await.1;
    assert_eq!(guild_frame(&mut socket).await, unavailable);
    assert_eq!(unavailable["guilds"][0]["observers"][0]["available"], false);
    assert_eq!(
        unavailable["guilds"][0]["observers"][0]["contents"]["gold"],
        42
    );
    assert_eq!(send(1, "Blade", 5, unknown).await, 204);
    assert_eq!(read(&friend, "").await.1, unavailable);
    assert_eq!(
        send(
            1,
            "Blade",
            6,
            json!({"size":4,"items":[],"observed":true,"gold":0})
        )
        .await,
        204
    );
    let cleared = read(&friend, "").await.1;
    assert_eq!(guild_frame(&mut socket).await, cleared);
    assert_eq!(
        cleared["guilds"][0]["observers"][0]["contents"]["items"],
        json!([])
    );
    assert_eq!(cleared["guilds"][0]["observers"][0]["changed_at"], now + 6);
    assert_eq!(cleared["guilds"][0]["observers"][0]["available"], true);
    app.db(|db| {db.execute_batch("DELETE FROM sroster_friendgrant; UPDATE sroster_character SET latest=json_set(latest,'$.guild','Other') WHERE id=1;
        UPDATE sroster_character SET latest=json_set(latest,'$.guild','Birch') WHERE id=1")?;Ok(())}).await.unwrap();
    app.notify();
    assert!(guild_frame(&mut socket).await.is_null());
    assert_eq!(read(&friend, "").await.1["guilds"], json!([]));
    assert_eq!(read(&owner, "?character=1").await.1["guilds"], json!([]));

    // An independently owned reporter in the same named guild retains its own evidence.
    app.db(|db| {
        db.execute_batch("INSERT INTO sroster_installation VALUES(2,'other','other-fixture',CURRENT_TIMESTAMP,NULL,2);
            INSERT INTO sroster_character(id,name,server,reported_at,received_at,latest,xp_samples,owner_id,installation_id)
              SELECT 3,'Other owner',server,reported_at,received_at,latest,xp_samples,2,2 FROM sroster_character WHERE id=2;
            INSERT INTO sroster_friendgrant(access,character_id,grantee_id) VALUES('read',2,2);
            INSERT INTO guild_store_observations SELECT 3,2,NULL,guild,at,changed_at,contents FROM guild_store_observations WHERE character=2;")?;
        let old_guild_rows:i64=db.query_row("SELECT count(*) FROM inventory_containers WHERE character=1 AND kind='guild'",[],|r|r.get(0))?;
        assert_eq!(old_guild_rows,0);
        Ok(())
    }).await.unwrap();
    let independent = read(&friend, "").await.1;
    assert_eq!(independent["guilds"].as_array().unwrap().len(), 2);
    assert!(
        independent["guilds"]
            .as_array()
            .unwrap()
            .iter()
            .all(|g| g["observers"].as_array().unwrap().len() == 1)
    );
    let bard = read(&friend, "?character=2&same_guild=true").await.1;
    assert_eq!(bard["guilds"].as_array().unwrap().len(), 1);
    assert_eq!(bard["guilds"][0]["observers"][0]["character"], "Bard");
    assert_eq!(bard["guilds"][0]["observers"].as_array().unwrap().len(), 1);
    assert_eq!(
        read(&owner, "").await.1["guilds"].as_array().unwrap().len(),
        1
    );
    app.db(|db| {
        db.execute_batch("INSERT INTO sroster_character(id,name,server,reported_at,received_at,latest,xp_samples,owner_id,installation_id)
              SELECT 4,'Other server','Second',reported_at,received_at,latest,xp_samples,owner_id,installation_id FROM sroster_character WHERE id=2;
            INSERT INTO guild_store_observations SELECT 4,1,NULL,guild,at,changed_at,contents FROM guild_store_observations WHERE character=2;")?;
        Ok(())
    }).await.unwrap();
    assert_eq!(read(&owner, "?character=2&same_guild=true").await.1, bard);
    assert_eq!(read(&owner, "").await.1["guilds"].as_array().unwrap().len(), 2);
    server.abort();
}

#[tokio::test]
async fn live_storage_updates_private_views_and_keeps_only_the_newest_observation() {
    let (_temp, app, friend) = fixture().await;
    let api = router(app.clone());
    let publisher = format!("sroster_{}", auth::random());
    let hash = auth::digest(&publisher);
    let at = chrono::Utc::now().timestamp() - 12;
    app.db(move |db| {
        db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [hash])?;
        db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [at - 1])?;
        Ok(())
    }).await.unwrap();
    let send = async |path: &str, body: Value| {
        api.clone().oneshot(Request::post(path).header("authorization", format!("Bearer {publisher}"))
            .header("content-type", "application/json").body(Body::from(body.to_string())).unwrap()).await.unwrap()
    };
    let read = async |path: &str| {
        let reply = api.clone().oneshot(Request::get(path).header("cookie", format!("sroster_session={friend}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(reply.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(reply.into_body(), 16_000).await.unwrap()).unwrap()
    };
    let old = "a".repeat(32);
    let new = "b".repeat(32);
    let report = |at, login: &str| json!({"server":"Legion","name":"Blade","at":at,"version":1,"level":114,
        "game_account_id":77,"game_session":login,"guild":"Birch"});
    let regular = |at, containers: Value| json!({"server":"Legion","name":"Blade","at":at,"containers":containers});
    let live = |anchor, observed, login: &str, guild: &str, contents| {
        let mut frame = regular(anchor, contents);
        frame["storage_observation"] = json!({"at":observed,"game_session":login,"guild":guild});
        frame
    };
    let stock = json!({"storage":{"size":4,"items":[{"slot":1,"name":"Personal blade","quantity":1}]},
        "guild":{"size":4,"items":[{"slot":2,"name":"Guild elixir","quantity":3}],"observed":true,"gold":42}});
    let unavailable = json!({"storage":null,"guild":null});
    let containers = "/api/characters/1/containers";
    let history = "/api/history/guild-storage?character=1&same_guild=true";

    let accepted = send("/v1/report", report(at, &old)).await;
    assert_eq!(accepted.status(), 204);
    assert_eq!(accepted.headers()["x-sroster-live-storage"], "1");
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
    request.headers_mut().insert("origin", app.origin.parse().unwrap());
    request.headers_mut().insert("cookie", format!("sroster_session={friend}").parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    socket.send(Message::Text(r#"{"type":"subscribe","views":[{"topic":"guild_storage","character":1,"same_guild":true}]}"#.into())).await.unwrap();
    assert_eq!(guild_frame(&mut socket).await["guilds"], json!([]));

    let upload = "/v1/containers";
    assert_eq!(send(upload, live(at, at, &old, "Birch", stock.clone())).await.status(), 400);
    assert_eq!(send(upload, live(at, at+2, &new, "Birch", stock.clone())).await.status(), 409);
    assert_eq!(send(upload, live(at, at+2, &old, "Different guild", stock.clone())).await.status(), 409);
    assert_eq!(send(upload, live(at, at+2, &old, "Birch", stock.clone())).await.status(), 204);
    let first = guild_frame(&mut socket).await;
    assert_eq!(first, read(history).await);
    assert_eq!(first["guilds"][0]["observers"][0]["contents"]["gold"], 42);
    assert_eq!(read(containers).await["containers"]["storage"]["at"], at + 2);
    assert_eq!(read("/api/items?source=storage").await["items"][0]["item"]["name"], "Personal blade");
    assert_eq!(read("/api/items?source=guild").await["items"][0]["item"]["name"], "Guild elixir");

    assert_eq!(send(upload, live(at, at+2, &old, "Birch", unavailable.clone())).await.status(), 204);
    assert_eq!(send("/v1/report", report(at+1, &old)).await.status(), 204);
    assert_eq!(send(upload, regular(at+1, unavailable.clone())).await.status(), 204);
    assert_eq!(read(history).await, first);
    assert_eq!(read(containers).await["containers"]["storage"]["changed_at"], at+2);

    let observed_empty = json!({"storage":{"size":4,"items":[]},
        "guild":{"size":4,"items":[],"observed":true,"gold":0}});
    assert_eq!(send(upload, live(at+1, at+3, &old, "Birch", observed_empty)).await.status(), 204);
    let empty = guild_frame(&mut socket).await;
    let observer = &empty["guilds"][0]["observers"][0];
    assert_eq!(observer["changed_at"], at+3);
    assert_eq!(observer["available"], true);
    assert_eq!(observer["contents"]["gold"], 0);
    assert_eq!(read(containers).await["containers"]["storage"]["contents"]["items"], json!([]));
    assert_eq!(read("/api/items?source=guild").await["items"], json!([]));

    assert_eq!(send("/v1/events", json!({"server":"Legion","name":"Blade","at":at+1,"events":[{
        "id":uuid::Uuid::new_v4(),"kind":"game_disconnect","at":at+4,"disconnect_session":old
    }]})).await.status(), 204);
    assert_eq!(guild_frame(&mut socket).await["guilds"][0]["observers"][0]["available"], false);
    assert_eq!(send(upload, live(at+1, at+4, &old, "Birch", stock.clone())).await.status(), 409);
    assert_eq!(send("/v1/report", report(at+5, &new)).await.status(), 204);
    assert_eq!(read(containers).await["containers"]["storage"], Value::Null);
    assert_eq!(read(history).await["guilds"][0]["observers"][0]["available"], false);
    assert_eq!(send(upload, live(at+5, at+6, &new, "Birch", stock)).await.status(), 204);
    assert_eq!(guild_frame(&mut socket).await["guilds"][0]["observers"][0]["available"], true);
    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    assert!(guild_frame(&mut socket).await.is_null());
    server.abort();
}
