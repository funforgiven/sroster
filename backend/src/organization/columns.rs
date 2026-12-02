use std::collections::BTreeMap;

use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::Deserialize;
use serde_json::{Value, json};

use super::repeated;
use crate::{
    auth,
    db::{ApiError, App, Result},
    live::Change,
};

const REQUIRED: &[&str] = &["character", "status"];
const MIN_WIDTH: u16 = 64;
const MAX_WIDTH: u16 = 640;
const DEFAULTS: &[&str] = &[
    "character",
    "server",
    "status",
    "level",
    "hp",
    "xp_rate",
    "camp",
    "last_report",
];
const AVAILABLE: &[&str] = &[
    "character",
    "server",
    "status",
    "level",
    "hp",
    "xp_rate",
    "camp",
    "last_report",
    "zone",
    "vitals",
    "xp_per_hour",
    "xp_percent",
    "level_eta_seconds",
    "gold",
    "gold_per_hour",
    "sp_per_hour",
    "kill_count",
    "kills_per_hour",
    "session_deaths",
    "botting_seconds",
    "job",
    "job_goods",
    "premium",
    "vip",
    "ping",
    "inventory",
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    revision: i64,
    visible: Vec<String>,
    widths: Option<BTreeMap<String, u16>>,
}

struct Preferences {
    revision: i64,
    visible: Vec<String>,
    widths: BTreeMap<String, u16>,
}

impl Preferences {
    fn read(db: &Connection, player: i64) -> Result<Self> {
        let saved: Option<(i64, String, String)> = db
            .query_row(
                "SELECT revision,visible,widths FROM roster_columns WHERE player=?1",
                [player],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let unavailable = |_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Column preferences unavailable.");
        let Some((revision, visible, widths)) = saved else {
            return Ok(Self {
                revision: 0,
                visible: DEFAULTS.iter().map(|column| (*column).to_owned()).collect(),
                widths: BTreeMap::new(),
            });
        };
        Ok(Self {
            revision,
            visible: serde_json::from_str(&visible).map_err(unavailable)?,
            widths: serde_json::from_str(&widths).map_err(unavailable)?,
        })
    }

    fn view(self) -> Value {
        json!({"revision":self.revision,"visible":self.visible,"widths":self.widths,
            "width_limits":{"min":MIN_WIDTH,"max":MAX_WIDTH},"defaults":DEFAULTS,
            "required":REQUIRED,"available":AVAILABLE})
    }
}

pub(crate) fn snapshot(db: &Connection, player: i64) -> Result<Value> {
    Ok(Preferences::read(db, player)?.view())
}

pub async fn get(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let user = auth::user(&app, &headers).await?;
    app.db(move |db| snapshot(db, user.id).map(Json)).await
}

pub async fn save(
    State(app): State<App>,
    headers: HeaderMap,
    Json(selection): Json<Selection>,
) -> Result<Json<Value>> {
    let user = auth::writer(&app, &headers).await?;
    let cols = &selection.visible;
    if repeated(cols)
        || !cols.iter().all(|c| AVAILABLE.contains(&c.as_str()))
        || !REQUIRED.iter().all(|c| cols.iter().any(|s| s == c))
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Choose supported columns and keep Character and Status visible.",
        ));
    }
    if selection.widths.as_ref().is_some_and(|widths| {
        widths.iter().any(|(column, width)| {
            !AVAILABLE.contains(&column.as_str()) || !(MIN_WIDTH..=MAX_WIDTH).contains(width)
        })
    }) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Column widths must be 64 to 640 pixels for supported columns."));
    }
    let player = user.id;
    let saved = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let previous = Preferences::read(&tx, player)?;
        if previous.revision != selection.revision {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "Columns changed in another session. Reload to edit.",
            ));
        }
        let next = Preferences {
            revision: previous.revision + 1,
            visible: selection.visible,
            widths: selection.widths.unwrap_or(previous.widths),
        };
        tx.execute(
            "INSERT INTO roster_columns(player,revision,visible,widths) VALUES(?1,?2,?3,?4)
            ON CONFLICT(player) DO UPDATE SET revision=excluded.revision,visible=excluded.visible,widths=excluded.widths",
            params![player, next.revision, json!(next.visible).to_string(), json!(next.widths).to_string()],
        )?;
        tx.commit()?;
        Ok(next.view())
    })
    .await?;
    let _ = app.view_changes.send(Change::RosterColumns(player));
    Ok(Json(saved))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{router, tests::fixture};
    use axum::{
        body::{Body, to_bytes},
        http::Request,
    };
    use tower::ServiceExt;

    #[tokio::test]
    async fn roster_column_views_follow_committed_revisions_and_keep_hidden_widths() {
        use futures_util::{SinkExt, StreamExt};
        use std::time::Duration;
        use tokio::net::{TcpListener, TcpStream};
        use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async,
            tungstenite::{Message, client::IntoClientRequest}};

        type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
        async fn next_columns(socket: &mut Socket) -> Value {
            while let Some(Ok(message)) = socket.next().await {
                if let Ok(text) = message.to_text() {
                    let frame: Value = serde_json::from_str(text).unwrap();
                    if frame["type"] == "view" {
                        assert_eq!(frame["view"], json!({"topic":"roster_columns"}));
                        return frame["data"].clone();
                    }
                }
            }
            panic!("column subscription ended before an update");
        }

        let (_temp, app, browser) = fixture().await;
        let writer = auth::random();
        let other = auth::random();
        let digests = [auth::digest(&writer), auth::digest(&other)];
        app.db(move |db| {
            db.execute("INSERT INTO web_sessions VALUES(?1,2,'fixture-csrf',unixepoch()+600),
                (?2,1,'fixture-csrf',unixepoch()+600)", digests)?;
            Ok(())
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
            socket.send(Message::Text(json!({"type":"subscribe","views":[{"topic":"roster_columns"}]}).to_string().into()))
                .await.unwrap();
            socket
        };
        let call = async |method: &str, session: &str, value: Value| {
            let response = api.clone().oneshot(Request::builder().method(method).uri("/api/roster/columns")
                .header("cookie", format!("sroster_session={session}"))
                .header("x-csrf-token", "fixture-csrf").header("content-type", "application/json")
                .body(Body::from(value.to_string())).unwrap()).await.unwrap();
            let status = response.status();
            let bytes = to_bytes(response.into_body(), 8192).await.unwrap();
            (status, serde_json::from_slice::<Value>(&bytes).unwrap())
        };
        let expect = async |socket: &mut Socket, session: &str| {
            let projected = tokio::time::timeout(Duration::from_secs(2), next_columns(socket)).await.unwrap();
            assert_eq!(projected, call("GET", session, Value::Null).await.1);
            projected
        };
        let mut watch = open(&browser).await;
        let mut unrelated = open(&other).await;
        assert_eq!(expect(&mut watch, &browser).await["revision"], 0);
        let defaults = expect(&mut unrelated, &other).await;

        let edited = json!({"revision":0,"visible":["character","status","hp"],"widths":{"hp":192}});
        let (status, first) = call("PUT", &writer, edited).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(expect(&mut watch, &browser).await, first);
        let hidden = json!({"revision":1,"visible":["character","status"]});
        let (status, latest) = call("PUT", &writer, hidden).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(latest["widths"], json!({"hp":192}));
        assert_eq!(expect(&mut watch, &browser).await, latest);
        let stale = json!({"revision":1,"visible":first["visible"],"widths":{"hp":230}});
        assert_eq!(call("PUT", &browser, stale).await.0, StatusCode::CONFLICT);
        assert!(tokio::time::timeout(Duration::from_millis(150), next_columns(&mut unrelated)).await.is_err());
        assert_eq!(call("GET", &other, Value::Null).await.1, defaults);

        drop(watch);
        let reset = json!({"revision":2,"visible":["character","status","hp"],"widths":{}});
        let (status, latest) = call("PUT", &writer, reset).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(latest["widths"], json!({}));
        let mut reconnected = open(&browser).await;
        assert_eq!(expect(&mut reconnected, &browser).await, latest);
        server.abort();
    }

    #[tokio::test]
    async fn column_preferences_are_private_versioned_and_keep_required_fields() {
        let (_tmp, app, friend) = fixture().await;
        let owner = auth::random();
        let hash = auth::digest(&owner);
        app.db(move |db| {
            db.execute(
                "INSERT INTO web_sessions VALUES(?1,1,'fixture-csrf',unixepoch()+600)",
                [hash],
            )?;
            Ok(())
        })
        .await
        .unwrap();
        let api = router(app);
        let path = "/api/roster/columns";
        let put = |revision, columns: Value, widths: Option<Value>| {
            let mut request = json!({"revision":revision,"visible":columns});
            if let Some(widths) = widths {
                request["widths"] = widths;
            }
            Request::put(path)
                .header("cookie", format!("sroster_session={friend}"))
                .header("x-csrf-token", "fixture-csrf")
                .header("content-type", "application/json")
                .body(Body::from(request.to_string()))
                .unwrap()
        };
        for bad in [
            json!(["character"]),
            json!(["character", "status", "secret"]),
            json!(["character", "status", "character"]),
        ] {
            assert_eq!(
                api.clone().oneshot(put(0, bad, None)).await.unwrap().status(),
                400
            );
        }
        let columns = json!(["character", "status", "gold", "xp_percent", "job_goods"]);
        for bad in [json!({"secret":200}), json!({"status":63}), json!({"status":641}), json!({"status":100.5})] {
            let reply = api.clone().oneshot(put(0, columns.clone(), Some(bad))).await.unwrap();
            assert!(matches!(reply.status(), StatusCode::BAD_REQUEST | StatusCode::UNPROCESSABLE_ENTITY));
        }
        let widths = json!({"status":64, "gold":640, "camp":210});
        assert_eq!(
            api.clone()
                .oneshot(put(0, columns.clone(), Some(widths.clone())))
                .await
                .unwrap()
                .status(),
            200
        );
        assert_eq!(
            api.clone()
                .oneshot(put(0, columns.clone(), Some(json!({}))))
                .await
                .unwrap()
                .status(),
            409
        );
        let hidden = json!(["character", "status", "job_goods"]);
        assert_eq!(
            api.clone().oneshot(put(1, hidden.clone(), None)).await.unwrap().status(),
            200,
        );
        for (who, expected, expected_widths) in [(&friend, hidden.clone(), widths), (&owner, json!(DEFAULTS), json!({}))] {
            let req = Request::get(path)
                .header("cookie", format!("sroster_session={who}"))
                .body(Body::empty())
                .unwrap();
            let reply = api.clone().oneshot(req).await.unwrap();
            let data: Value =
                serde_json::from_slice(&to_bytes(reply.into_body(), 4096).await.unwrap()).unwrap();
            assert_eq!(data["visible"], expected);
            assert_eq!(data["widths"], expected_widths);
            assert_eq!(data["width_limits"], json!({"min":64,"max":640}));
        }
        let reset = api.oneshot(put(2, hidden.clone(), Some(json!({"camp":210,"status":64})))).await.unwrap();
        assert_eq!(reset.status(), 200);
        let reset: Value = serde_json::from_slice(&to_bytes(reset.into_body(), 4096).await.unwrap()).unwrap();
        assert_eq!(reset["visible"], hidden);
        assert_eq!(reset["widths"], json!({"camp":210,"status":64}));
    }
}
