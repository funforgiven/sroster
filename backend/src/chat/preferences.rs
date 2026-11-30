use crate::{auth, db::{ApiError, App, Result}};
use axum::{Json, extract::State, http::{HeaderMap, StatusCode}};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashSet;

const CATEGORIES: &[&str] = &[
    "general", "private", "gm", "party", "party_union", "guild", "global", "notice",
    "stall", "union", "academy", "note", "unique", "other",
];

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Preferences {
    revision: i64,
    categories: Vec<String>,
}

fn load(db: &Connection, player: i64) -> Result<Preferences> {
    let row: Option<(i64, String)> = db.query_row(
        "SELECT revision,categories FROM chat_preferences WHERE player=?1", [player],
        |row| Ok((row.get(0)?, row.get(1)?)),
    ).optional()?;
    let Some((revision, raw)) = row else {
        return Ok(Preferences { revision: 0, categories: CATEGORIES.iter().map(|&id| id.to_owned()).collect() });
    };
    let categories = serde_json::from_str(&raw)
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Chat preferences unavailable."))?;
    Ok(Preferences { revision, categories })
}

pub async fn get(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let user = auth::user(&app, &headers).await?;
    let settings = app.db(move |db| load(db, user.id)).await?;
    Ok(Json(json!({"settings":settings,"available":CATEGORIES})))
}

pub async fn save(
    State(app): State<App>, headers: HeaderMap, Json(mut settings): Json<Preferences>,
) -> Result<Json<Value>> {
    let user = auth::writer(&app, &headers).await?;
    let mut seen = HashSet::new();
    if settings.categories.iter().any(|id| !CATEGORIES.contains(&id.as_str()) || !seen.insert(id)) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Unknown or duplicate chat category."));
    }
    let settings = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if load(&tx, user.id)?.revision != settings.revision {
            return Err(ApiError(StatusCode::CONFLICT, "Chat filters changed in another session."));
        }
        settings.revision += 1;
        tx.execute("INSERT INTO chat_preferences(player,revision,categories) VALUES (?1,?2,?3)
            ON CONFLICT(player) DO UPDATE SET revision=excluded.revision,categories=excluded.categories",
            params![user.id,settings.revision,json!(settings.categories).to_string()])?;
        tx.commit()?;
        Ok(settings)
    }).await?;
    Ok(Json(json!({"settings":settings,"available":CATEGORIES})))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{router, tests::fixture};
    use axum::{body::{Body, to_bytes}, http::Request};
    use tower::ServiceExt;

    #[tokio::test]
    async fn categories_persist_privately_with_revision_checks_and_an_empty_selection() {
        let (_temp, app, friend) = fixture().await;
        let api = router(app.clone());
        let request = async |method: &str, include_session: bool, body: Value| {
            let req = Request::builder().method(method).uri("/api/preferences/chat")
                .header("content-type", "application/json").header("x-csrf-token", "fixture-csrf");
            let req = if include_session { req.header("cookie", format!("sroster_session={friend}")) } else { req };
            let result = api.clone().oneshot(req.body(Body::from(body.to_string())).unwrap()).await.unwrap();
            let status = result.status();
            let data: Value = serde_json::from_slice(&to_bytes(result.into_body(), 8000).await.unwrap()).unwrap();
            (status, data)
        };
        assert_eq!(request("GET", false, Value::Null).await.0, 401);
        let initial = request("GET", true, Value::Null).await.1;
        assert_eq!(initial["settings"]["categories"], json!(CATEGORIES));
        assert_eq!(request("PUT", true, json!({"revision":0,"categories":["party","party"]})).await.0, 400);
        assert_eq!(request("PUT", true, json!({"revision":0,"categories":["guild","unique"]})).await.0, 200);
        assert_eq!(request("PUT", true, json!({"revision":0,"categories":[]})).await.0, 409);
        assert_eq!(request("GET", true, Value::Null).await.1["settings"]["categories"], json!(["guild","unique"]));
        assert_eq!(request("PUT", true, json!({"revision":1,"categories":[]})).await.1["settings"]["categories"], json!([]));
        app.db(|db| { assert_eq!(load(db, 1)?.categories.len(), CATEGORIES.len()); Ok(()) }).await.unwrap();
    }
}
