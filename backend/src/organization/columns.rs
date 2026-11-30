use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
};
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use serde::Deserialize;
use serde_json::{Value, json};

use super::repeated;
use crate::{
    auth,
    db::{ApiError, App, Result},
};

const REQUIRED: &[&str] = &["character", "status"];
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
    "botting_seconds",
    "job",
    "job_goods",
    "inventory",
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    revision: i64,
    visible: Vec<String>,
}

fn view(revision: i64, visible: Value) -> Json<Value> {
    Json(
        json!({"revision":revision,"visible":visible,"defaults":DEFAULTS,"required":REQUIRED,"available":AVAILABLE}),
    )
}

pub async fn get(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let user = auth::user(&app, &headers).await?;
    app.db(move |db| {
        let saved: Option<(i64, String)> = db
            .query_row(
                "SELECT revision,visible FROM roster_columns WHERE player=?1",
                [user.id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        match saved {
            None => Ok(view(0, json!(DEFAULTS))),
            Some((revision, value)) => Ok(view(
                revision,
                serde_json::from_str(&value).map_err(|_| {
                    ApiError(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "Column preferences unavailable.",
                    )
                })?,
            )),
        }
    })
    .await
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
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let revision: i64 = tx
            .query_row(
                "SELECT revision FROM roster_columns WHERE player=?1",
                [user.id],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(0);
        if revision != selection.revision {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "Columns changed in another session. Reload to edit.",
            ));
        }
        let visible = json!(selection.visible);
        tx.execute(
            "INSERT INTO roster_columns(player,revision,visible) VALUES(?1,?2,?3)
            ON CONFLICT(player) DO UPDATE SET revision=excluded.revision,visible=excluded.visible",
            params![user.id, revision + 1, visible.to_string()],
        )?;
        tx.commit()?;
        Ok(view(revision + 1, visible))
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
        let put = |revision, columns: Value| {
            Request::put(path)
                .header("cookie", format!("sroster_session={friend}"))
                .header("x-csrf-token", "fixture-csrf")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"revision":revision,"visible":columns}).to_string(),
                ))
                .unwrap()
        };
        for bad in [
            json!(["character"]),
            json!(["character", "status", "secret"]),
            json!(["character", "status", "character"]),
        ] {
            assert_eq!(
                api.clone().oneshot(put(0, bad)).await.unwrap().status(),
                400
            );
        }
        let columns = json!(["character", "status", "gold", "xp_percent", "job_goods"]);
        assert_eq!(
            api.clone()
                .oneshot(put(0, columns.clone()))
                .await
                .unwrap()
                .status(),
            200
        );
        assert_eq!(
            api.clone()
                .oneshot(put(0, columns.clone()))
                .await
                .unwrap()
                .status(),
            409
        );
        for (who, expected) in [(&friend, columns), (&owner, json!(DEFAULTS))] {
            let req = Request::get(path)
                .header("cookie", format!("sroster_session={who}"))
                .body(Body::empty())
                .unwrap();
            let reply = api.clone().oneshot(req).await.unwrap();
            let data: Value =
                serde_json::from_slice(&to_bytes(reply.into_body(), 4096).await.unwrap()).unwrap();
            assert_eq!(data["visible"], expected);
        }
    }
}
