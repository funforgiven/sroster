use crate::{
    combat, console, containers,
    db::{ApiError, App, Result},
    live_measurements, telemetry,
};
use axum::{
    Json, Router,
    body::Body,
    extract::{
        State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    http::{HeaderMap, HeaderValue, Request, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::{json, value::RawValue};
use std::time::Duration;
use tokio::time::timeout;
use tower::ServiceExt;

const INVENTORY_LIMIT: usize = 262_144;
const FRAME_LIMIT: usize = INVENTORY_LIMIT + 256;
const SNAPSHOT_CAPABILITY: &str = "x-sroster-socket-snapshots";

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Measurements,
    Inventory,
    Console,
    Combat,
    Snapshot,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Upload<'a> {
    kind: Kind,
    route: Option<&'a str>,
    #[serde(borrow)]
    payload: &'a RawValue,
}

pub(crate) async fn upgrade(
    State(app): State<App>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Result<Response> {
    // This channel accepts installation credentials only and has no browser protocol.
    if headers.contains_key(header::ORIGIN) {
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "Publisher WebSocket origin rejected.",
        ));
    }
    let hash = telemetry::installation_hash(&headers)?;
    // A pending replacement can submit its activation report. Each upload
    // still checks the credential against its own route's current scope.
    app.db(move |db| {
        crate::installations::Publisher::for_report(db, &hash, chrono::Utc::now().timestamp()).map(|_| ())
    }).await.map_err(|error| {
        if error.0 == StatusCode::UNAUTHORIZED {
            ApiError(StatusCode::UNAUTHORIZED, "Installation unavailable.")
        } else {
            error
        }
    })?;
    let posts = crate::publisher_posts().with_state(app.clone());
    let mut response = ws
        .max_message_size(FRAME_LIMIT)
        .max_frame_size(FRAME_LIMIT)
        .on_upgrade(move |socket| stream(socket, app, headers, posts))
        .into_response();
    response.headers_mut().insert(SNAPSHOT_CAPABILITY, HeaderValue::from_static("1"));
    Ok(response)
}

async fn stream(mut socket: WebSocket, app: App, headers: HeaderMap, posts: Router) {
    while let Ok(Some(Ok(message))) = timeout(Duration::from_secs(30), socket.recv()).await {
        let (status, capabilities) = match message {
            Message::Text(text) => {
                let result = match serde_json::from_str::<Upload<'_>>(text.as_str()) {
                    Ok(Upload { kind: Kind::Snapshot, route: Some(route), payload }) => {
                        snapshot(&posts, &headers, route, payload.get()).await
                    }
                    Ok(upload) if upload.route.is_none() => {
                        ingest(app.clone(), headers.clone(), upload).await.map(|status| (status, None))
                    }
                    Ok(_) => Err(ApiError(StatusCode::BAD_REQUEST, "Unexpected publisher route.")),
                    Err(_) => Err(ApiError(
                        StatusCode::BAD_REQUEST,
                        "Invalid publisher frame.",
                    )),
                };
                result.unwrap_or_else(|error| (error.0, None))
            }
            Message::Ping(_) | Message::Pong(_) => continue,
            _ => break,
        };
        let response = match capabilities {
            Some(capabilities) => json!({"status": status.as_u16(), "capabilities": capabilities}),
            None => json!({"status": status.as_u16()}),
        }.to_string();
        if !super::send(&mut socket, Message::Text(response.into())).await
            || status == StatusCode::UNAUTHORIZED
            || status == StatusCode::FORBIDDEN
        {
            break;
        }
    }
}

async fn snapshot(posts: &Router, headers: &HeaderMap, route: &str, body: &str)
    -> Result<(StatusCode, Option<Vec<String>>)>
{
    // A lost acknowledgement may replay this POST over HTTPS. Claims, command
    // authorization, and asset transfers use their existing HTTP routes.
    if !matches!(route, "report" | "containers" | "telemetry/consignment" | "telemetry/stall"
        | "map" | "events" | "social" | "protection" | "attack" | "town" | "town-buy"
        | "pick_filter" | "pick-rules" | "pick-rules/shared" | "party" | "training"
        | "trace" | "auto_configure" | "bot_notifications" | "pet" | "quest_options"
        | "trade_options" | "stall_options" | "exchange" | "academy" | "guild"
        | "stall-rules" | "trade-items" | "quest-catalog" | "quest-rules" | "chat/messages")
    {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Unsupported publisher snapshot."));
    }
    let authorization = headers.get(header::AUTHORIZATION).ok_or_else(crate::auth::unauthenticated)?;
    let request = Request::post(format!("/v1/{route}"))
        .header(header::AUTHORIZATION, authorization.clone())
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_owned()))
        .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "Invalid publisher request."))?;
    let response = match posts.clone().oneshot(request).await {
        Ok(response) => response,
        Err(never) => match never {},
    };
    let status = response.status();
    let capabilities = (route == "report" && status == StatusCode::NO_CONTENT).then(|| {
        response.headers().iter()
            .filter(|(name, value)| name.as_str().starts_with("x-sroster-") && value.as_bytes() == b"1")
            .map(|(name, _)| name.as_str().to_owned())
            .collect()
    });
    Ok((status, capabilities))
}

async fn ingest(app: App, headers: HeaderMap, upload: Upload<'_>) -> Result<StatusCode> {
    let body = upload.payload.get();
    let limit = match upload.kind {
        Kind::Measurements | Kind::Console => 32 * 1024,
        Kind::Inventory => INVENTORY_LIMIT,
        Kind::Combat => combat::PAYLOAD_LIMIT,
        Kind::Snapshot => return Err(ApiError(StatusCode::BAD_REQUEST, "Missing publisher snapshot route.")),
    };
    if body.len() > limit {
        return Err(ApiError(
            StatusCode::PAYLOAD_TOO_LARGE,
            "Publisher payload is too large.",
        ));
    }
    match upload.kind {
        Kind::Measurements => live_measurements::ingest(State(app), headers, payload(body)?).await,
        Kind::Inventory => containers::live::ingest(State(app), headers, payload(body)?).await,
        Kind::Console => console::native_log::ingest(State(app), headers, payload(body)?).await,
        Kind::Combat => combat::ingest(State(app), headers, payload(body)?).await,
        Kind::Snapshot => unreachable!("snapshot kind is handled before payload validation"),
    }
}

fn payload<T: serde::de::DeserializeOwned>(body: &str) -> Result<Json<T>> {
    serde_json::from_str(body).map(Json).map_err(|_| {
        ApiError(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Invalid publisher payload.",
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::{SinkExt, StreamExt};
    use serde_json::Value;
    use tokio::net::TcpStream;
    use tokio_tungstenite::{
        MaybeTlsStream, WebSocketStream, connect_async,
        tungstenite::{Message, client::IntoClientRequest},
    };

    async fn exchange(socket: &mut WebSocketStream<MaybeTlsStream<TcpStream>>, frame: Value) -> Value {
        socket.send(Message::Text(frame.to_string().into())).await.unwrap();
        let ack = timeout(Duration::from_secs(2), socket.next()).await.unwrap().unwrap().unwrap();
        serde_json::from_str(ack.to_text().unwrap()).unwrap()
    }

    #[tokio::test]
    async fn publisher_socket_enforces_the_existing_scope_and_credential_rotation() {
        let (_temp, app, _viewer) = crate::tests::fixture().await;
        let credential = format!("sroster_{}", crate::auth::random());
        let digest = crate::auth::digest(&credential);
        let at = chrono::Utc::now().timestamp();
        let session = "a".repeat(32);
        let linked = session.clone();
        app.db(move |db| {
            db.execute(
                "UPDATE sroster_installation SET credential_digest=?1",
                [digest],
            )?;
            db.execute("UPDATE sroster_character SET reported_at=?1", [at])?;
            crate::social::bind_report(db, 1, 1, None, None, Some(&linked))?;
            Ok(())
        })
        .await
        .unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let serving = app.clone();
        let server =
            tokio::spawn(
                async move { axum::serve(listener, crate::router(serving)).await.unwrap() },
            );
        let url = format!("ws://{address}/v1/telemetry/socket");
        assert!(connect_async(url.as_str()).await.is_err());
        let mut request = url.into_client_request().unwrap();
        request.headers_mut().insert(
            header::AUTHORIZATION,
            format!("Bearer {credential}").parse().unwrap(),
        );
        let (mut socket, upgrade) = connect_async(request).await.unwrap();
        assert_eq!(upgrade.headers()[SNAPSHOT_CAPABILITY], "1");
        let frame = |kind: &str, session: &str, sequence: u64| {
            json!({"kind":kind,"payload":{
                "server":"Legion","name":"Blade","at":at,"game_session":session,"sequence":sequence,
                "teleport":0,"observed_at":at,"values":{"hp":13}, "carried":{"size":16,"items":[]},
                "equipment":{"size":13,"items":[]}
            }})
        };
        for (payload, status) in [
            (frame("measurements", &session, 1), 204),
            (frame("inventory", &session, 2), 204),
            (json!({"kind":"inventory","payload":{"server":"Legion","name":"Blade","at":at,
                "game_session":session,"sequence":3,"observed_at":at+1,"renew_sequence":2}}), 204),
            (frame("measurements", &"b".repeat(32), 3), 409),
            (frame("unexpected", &session, 4), 400),
            (json!({"kind":"snapshot","route":"commands/next","payload":{}}), 400),
            (json!({"kind":"snapshot","route":"../api/party","payload":{}}), 400),
            (json!({"kind":"snapshot","route":"report","payload":{"version":1}}), 400),
        ] {
            socket
                .send(Message::Text(payload.to_string().into()))
                .await
                .unwrap();
            let ack = timeout(Duration::from_secs(2), socket.next())
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            assert_eq!(
                serde_json::from_str::<Value>(ack.to_text().unwrap()).unwrap(),
                json!({"status":status})
            );
        }
        let snapshot = json!({"kind":"snapshot","route":"report","payload":{
            "version":1,"server":"Legion","name":"Blade","at":at + 1,"level":12,"game_session":session
        }});
        for _ in 0..2 {
            socket.send(Message::Text(snapshot.to_string().into())).await.unwrap();
            let ack = timeout(Duration::from_secs(2), socket.next()).await.unwrap().unwrap().unwrap();
            let receipt: Value = serde_json::from_str(ack.to_text().unwrap()).unwrap();
            assert_eq!(receipt["status"], 204);
            assert!(receipt["capabilities"].as_array().unwrap().iter()
                .any(|capability| capability == "x-sroster-live-combat"));
        }
        app.db(|db| {
            db.execute(
                "UPDATE sroster_installation SET credential_digest='rotated'",
                [],
            )?;
            Ok(())
        })
        .await
        .unwrap();
        socket
            .send(Message::Text(
                frame("measurements", &session, 5).to_string().into(),
            ))
            .await
            .unwrap();
        let ack = timeout(Duration::from_secs(2), socket.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(ack.to_text().unwrap()).unwrap(),
            json!({"status":401})
        );
        server.abort();
    }

    #[tokio::test]
    async fn pending_installation_rotates_on_the_first_fresh_socket_report() {
        let (_temp, app, _viewer) = crate::tests::fixture().await;
        let original = format!("sroster_{}", crate::auth::random());
        let expiring = format!("sroster_{}", crate::auth::random());
        let replacement = format!("sroster_{}", crate::auth::random());
        let original_digest = crate::auth::digest(&original);
        let expiring_digest = crate::auth::digest(&expiring);
        let replacement_digest = crate::auth::digest(&replacement);
        let now = chrono::Utc::now().timestamp();
        let session = "c".repeat(32);
        app.db(move |db| {
            db.execute("UPDATE sroster_installation SET credential_digest=?1 WHERE id=1", [&original_digest])?;
            db.execute("UPDATE sroster_character SET reported_at=?1 WHERE id=1", [now])?;
            db.execute("INSERT INTO installation_rotations(installation,pending_digest,expires)
                VALUES(1,?1,unixepoch()+900)", [expiring_digest])?;
            Ok(())
        }).await.unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let api = crate::router(app.clone());
        let server = tokio::spawn(async move { axum::serve(listener, api).await.unwrap() });
        let request = |credential: &str| {
            let mut request = format!("ws://{address}/v1/telemetry/socket").into_client_request().unwrap();
            request.headers_mut().insert(header::AUTHORIZATION, format!("Bearer {credential}").parse().unwrap());
            request
        };
        let report = |at| json!({"kind":"snapshot","route":"report","payload":{
            "version":1,"server":"Legion","name":"Blade","at":at,"level":114,"game_session":session
        }});
        let measurements = |at, sequence| json!({"kind":"measurements","payload":{
            "server":"Legion","name":"Blade","at":at,"game_session":session,"sequence":sequence,
            "teleport":0,"values":{"hp":13}
        }});
        let (mut old_socket, _) = connect_async(request(&original)).await.unwrap();
        let (mut pending_socket, upgrade) = connect_async(request(&expiring)).await.unwrap();
        assert_eq!(upgrade.headers()[SNAPSHOT_CAPABILITY], "1");
        assert_eq!(exchange(&mut pending_socket, measurements(now, 1)).await["status"], 401);

        let (mut expired_socket, _) = connect_async(request(&expiring)).await.unwrap();
        app.db(move |db| {
            db.execute("UPDATE installation_rotations SET expires=unixepoch() WHERE installation=1", [])?;
            Ok(())
        }).await.unwrap();
        assert_eq!(exchange(&mut expired_socket, report(now + 1)).await["status"], 401);
        assert!(connect_async(request(&expiring)).await.is_err());

        app.db(move |db| {
            db.execute("UPDATE installation_rotations SET pending_digest=?1,expires=unixepoch()+900 WHERE installation=1",
                [replacement_digest])?;
            Ok(())
        }).await.unwrap();
        let (mut socket, _) = connect_async(request(&replacement)).await.unwrap();
        assert_eq!(exchange(&mut socket, report(now)).await, json!({"status":409}));
        assert_eq!(exchange(&mut old_socket, report(now + 1)).await["status"], 204);
        let accepted = exchange(&mut socket, report(now + 2)).await;
        assert_eq!(accepted["status"], 204);
        assert!(accepted["capabilities"].as_array().unwrap().iter().any(|name| name == "x-sroster-live-combat"));
        assert_eq!(exchange(&mut socket, report(now + 2)).await, accepted);
        assert_eq!(exchange(&mut socket, measurements(now + 2, 2)).await["status"], 204);
        assert_eq!(exchange(&mut old_socket, report(now + 3)).await["status"], 401);
        assert!(connect_async(request(&original)).await.is_err());
        app.db(move |db| {
            let (installation, completed) = db.query_row(
                "SELECT c.installation_id,r.completed FROM sroster_character c
                 JOIN installation_rotations r ON r.installation=c.installation_id
                 WHERE c.id=1 AND r.pending_digest IS NULL",
                [], |row| Ok((row.get::<_,i64>(0)?,row.get::<_,i64>(1)?))
            )?;
            assert_eq!(installation, 1);
            assert!(completed >= now);
            Ok(())
        }).await.unwrap();
        server.abort();
    }
}
