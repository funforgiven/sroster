use super::repeated;
use crate::{
    auth,
    db::{ApiError, App, Result},
    telemetry::label,
};
use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
};
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

#[derive(Clone, Copy, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Today,
    Characters,
    Live,
    Console,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Block {
    kind: Kind,
    width: u8,
    visible: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Devices {
    computer: Vec<Block>,
    phone: Vec<Block>,
}

impl Default for Devices {
    fn default() -> Self {
        let computer: Vec<_> = [Kind::Today, Kind::Characters, Kind::Live, Kind::Console]
            .into_iter()
            .map(|kind| Block {
                kind,
                visible: true,
                width: if kind == Kind::Live { 1 } else { 2 },
            })
            .collect();
        let phone = computer
            .iter()
            .cloned()
            .map(|mut b| {
                b.width = 2;
                b
            })
            .collect();
        Self { computer, phone }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Layout {
    id: Uuid,
    name: String,
    devices: Devices,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    revision: u32,
    selected: Option<Uuid>,
    layouts: Vec<Layout>,
}

fn invalid() -> ApiError {
    ApiError(
        StatusCode::BAD_REQUEST,
        "Invalid layout name, selection or blocks.",
    )
}

impl Settings {
    fn validate(&mut self) -> Result<()> {
        if repeated(self.layouts.iter().map(|l| l.id))
            || self
                .selected
                .is_some_and(|id| !self.layouts.iter().any(|l| l.id == id))
        {
            return Err(invalid());
        }
        for layout in &mut self.layouts {
            layout.name = layout.name.trim().to_string();
            if !label(&layout.name, 80) {
                return Err(invalid());
            }
            for blocks in [&layout.devices.computer, &layout.devices.phone] {
                if blocks.len() != 4
                    || repeated(blocks.iter().map(|b| b.kind))
                    || blocks.iter().any(|b| !(1..=2).contains(&b.width))
                {
                    return Err(invalid());
                }
            }
        }
        Ok(())
    }
    fn response(&self) -> Json<Value> {
        Json(json!({"settings":self,"preset":{"name":"As it comes","devices":Devices::default()}}))
    }
}

pub async fn get(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let player = auth::user(&app, &headers).await?.id;
    app.db(move |db| {
        let stored: Option<String> = db
            .query_row(
                "SELECT settings FROM dashboard_layouts WHERE player=?1",
                [player],
                |r| r.get(0),
            )
            .optional()?;
        let settings: Settings = match stored {
            Some(raw) => serde_json::from_str(&raw).map_err(|_| {
                ApiError(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Layout settings unavailable.",
                )
            })?,
            None => Settings::default(),
        };
        Ok(settings.response())
    })
    .await
}

pub async fn save(
    State(app): State<App>,
    headers: HeaderMap,
    Json(mut edit): Json<Settings>,
) -> Result<Json<Value>> {
    let player = auth::writer(&app, &headers).await?.id;
    edit.validate()?;
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let revision: u32 = tx.query_row(
            "SELECT revision FROM dashboard_layouts WHERE player=?1",
            [player],
            |row| row.get(0),
        ).optional()?.unwrap_or(0);
        if revision != edit.revision {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "Layouts changed in another session. Reload the latest layouts.",
            ));
        }
        edit.revision = revision.checked_add(1).ok_or_else(invalid)?;
        tx.execute(
            "INSERT INTO dashboard_layouts(player,revision,settings) VALUES(?1,?2,?3)
            ON CONFLICT(player) DO UPDATE SET revision=excluded.revision,settings=excluded.settings",
            params![player, edit.revision, json!(&edit).to_string()],
        )?;
        tx.commit()?;
        Ok(edit.response())
    })
    .await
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
    async fn layouts_are_private_and_device_specific_with_an_immutable_preset() {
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
        let call = async |token: &str, edit: Option<Value>| {
            let path = "/api/roster/layouts";
            let request = match edit {
                Some(body) => Request::put(path)
                    .header("cookie", format!("sroster_session={token}"))
                    .header("x-csrf-token", "fixture-csrf")
                    .header("content-type", "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
                None => Request::get(path)
                    .header("cookie", format!("sroster_session={token}"))
                    .body(Body::empty())
                    .unwrap(),
            };
            let reply = api.clone().oneshot(request).await.unwrap();
            let status = reply.status();
            let body =
                serde_json::from_slice::<Value>(&to_bytes(reply.into_body(), 65536).await.unwrap())
                    .unwrap();
            (status, body)
        };
        let (_, initial) = call(&friend, None).await;
        let preset = initial["preset"].clone();
        let id = Uuid::new_v4();
        let mut layout = preset.clone();
        layout["id"] = json!(id);
        layout["name"] = json!("Field");
        layout["devices"]["phone"][0]["visible"] = json!(false);
        let mut settings = json!({"revision":0,"selected":id,"layouts":[layout]});
        for bad in ["width", "kind"] {
            let mut invalid = settings.clone();
            invalid["layouts"][0]["devices"]["computer"][0][bad] = if bad == "kind" {
                json!("console")
            } else {
                json!(3)
            };
            assert_eq!(call(&friend, Some(invalid)).await.0, 400);
        }
        let (status, saved) = call(&friend, Some(settings.clone())).await;
        assert_eq!(status, 200);
        assert_eq!(saved["preset"], preset);
        assert_eq!(
            saved["settings"]["layouts"][0]["devices"]["computer"][0]["visible"],
            true
        );
        assert_eq!(
            saved["settings"]["layouts"][0]["devices"]["phone"][0]["visible"],
            false
        );
        assert_eq!(call(&friend, Some(settings.clone())).await.0, 409);
        assert_eq!(call(&owner, None).await.1, initial);
        settings["layouts"] = json!([]);
        settings["revision"] = json!(1);
        assert_eq!(call(&friend, Some(settings.clone())).await.0, 400);
        settings["selected"] = Value::Null;
        assert_eq!(call(&friend, Some(settings)).await.0, 200);
        assert_eq!(call(&friend, None).await.1["preset"], preset);
    }
}
