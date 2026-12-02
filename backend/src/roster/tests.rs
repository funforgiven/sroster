use super::snapshot;
use crate::{router, tests::fixture};
use axum::{body::{Body, to_bytes}, http::Request};
use futures_util::StreamExt;
use serde_json::{Value, json};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{Message, client::IntoClientRequest},
};
use tower::ServiceExt;

async fn next_roster(socket: &mut WebSocketStream<MaybeTlsStream<TcpStream>>) -> Value {
    tokio::time::timeout(Duration::from_secs(3), async {
        while let Some(message) = socket.next().await {
            let Message::Text(text) = message.unwrap() else { continue; };
            let frame: Value = serde_json::from_str(text.as_str()).unwrap();
            if frame["type"] == "roster" {
                return frame["data"].clone();
            }
        }
        panic!("Roster subscription closed");
    }).await.unwrap()
}

#[tokio::test]
async fn training_summary_uses_only_fresh_visible_reports_and_matches_the_live_roster() {
    let (_tmp, app, viewer) = fixture().await;
    let now = chrono::Utc::now().timestamp();
    app.db(move |db| {
        db.execute(r#"UPDATE sroster_character SET received_at=datetime(?1,'unixepoch'), reported_at=?1,
            latest='{"level":114,"zone":"Cave","camp":"West camp","xp_rate":100,"mobs":["Shade","Bat","Wolf","Owl"]}' WHERE id=1"#, [now])?;
        db.execute(r#"INSERT INTO sroster_character(id,name,server,owner_id,installation_id,received_at,reported_at,latest,xp_samples) VALUES
            (2,'Wizard','Legion',1,1,datetime(?1,'unixepoch'),?1,'{"level":114,"camp":"Ridge","xp_rate":200,"mobs":["Owl","Wolf","Shade"]}','[]'),
            (3,'Bard','Legion',1,1,datetime(?1-91,'unixepoch'),?1-91,'{"level":114,"zone":"Stale land","mobs":["Stale mob"]}','[]'),
            (4,'Cleric','Legion',1,1,datetime(?1,'unixepoch'),?1,'{"level":114,"zone":"Disconnected land","mobs":["Disconnected mob"]}','[]'),
            (5,'Warrior','Legion',1,1,datetime(?1,'unixepoch'),?1,'{"level":114,"zone":"Hidden land","mobs":["Hidden mob"]}','[]')"#, [now])?;
        db.execute("INSERT INTO sroster_friendgrant(access,character_id,grantee_id) VALUES ('read',2,2),('read',3,2),('read',4,2)", [])?;
        db.execute("INSERT INTO social_frames(character,installation,session,game_disconnected_at) VALUES (4,1,'disconnected',?1)", [now])?;
        let at_boundary = snapshot(db, 2, now + 90)?;
        assert_eq!(at_boundary["online"], 2);
        let after_boundary = snapshot(db, 2, now + 91)?;
        assert_eq!(after_boundary["online"], 0);
        assert!(after_boundary["mean_rate"].is_null());
        assert_eq!(after_boundary["training"], json!({"areas":[],"nearby_monsters":[]}));
        Ok(())
    }).await.unwrap();
    let api = router(app.clone());
    let read = async || {
        let response = api.clone().oneshot(Request::get("/api/party")
            .header("cookie", format!("sroster_session={viewer}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 32_768).await.unwrap()).unwrap()
    };
    let expected = json!({"areas":["Cave","Ridge"],"nearby_monsters":["Shade","Wolf","Owl"]});
    let first = read().await;
    assert_eq!(first["training"], expected);
    assert_eq!(first["online"], 2);
    assert_eq!(first["mean_rate"].as_f64(), Some(150.0));

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = api.clone();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let mut request = format!("ws://{address}/api/live").into_client_request().unwrap();
    request.headers_mut().insert("origin", app.origin.parse().unwrap());
    request.headers_mut().insert("cookie", format!("sroster_session={viewer}").parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    assert_eq!(next_roster(&mut socket).await["training"], expected);

    app.db(|db| {
        db.execute("UPDATE sroster_character SET latest=json_remove(json_set(latest,'$.zone','Cave'),'$.xp_rate') WHERE id=2", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    let current = next_roster(&mut socket).await;
    assert_eq!(current["training"]["areas"], json!(["Cave"]));
    assert!(current["mean_rate"].is_null());

    app.db(|db| {
        db.execute("DELETE FROM sroster_friendgrant WHERE character_id=2 AND grantee_id=2", [])?;
        Ok(())
    }).await.unwrap();
    app.notify();
    let after = next_roster(&mut socket).await;
    assert_eq!(after["training"], json!({"areas":["Cave"],"nearby_monsters":["Shade","Bat","Wolf"]}));
    assert_eq!(after["training"], read().await["training"]);
    assert_eq!(after["mean_rate"].as_f64(), Some(100.0));
    server.abort();
}
