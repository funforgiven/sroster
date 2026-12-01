use super::{native, routes::{FareQuote, FareSource, parse, training_script, visible_server}};
use crate::{
    auth,
    db::{ApiError, App, Result},
    telemetry::label,
};
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{OptionalExtension, Row, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Serialize)]
struct Summary {
    id: i64,
    name: String,
    created_at: i64,
}

fn summary(row: &Row<'_>) -> rusqlite::Result<Summary> {
    Ok(Summary {
        id: row.get(0)?,
        name: row.get(1)?,
        created_at: row.get(2)?,
    })
}

pub async fn list(
    State(app): State<App>,
    Path(character): Path<i64>,
    headers: HeaderMap,
) -> Result<Json<Value>> {
    let player = auth::user(&app, &headers).await?;
    app.db(move |db| {
        let tx = db.transaction()?;
        let server = visible_server(&tx, player.id, character)?;
        let scripts = tx
            .prepare(
                "SELECT id,name,created_at FROM saved_route_scripts
             WHERE player=?1 AND server=?2 ORDER BY name COLLATE NOCASE,id",
            )?
            .query_map(params![player.id, server], summary)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(Json(json!({"server":server,"scripts":scripts})))
    })
    .await
}

pub async fn load(
    State(app): State<App>,
    Path((character, id)): Path<(i64, i64)>,
    headers: HeaderMap,
) -> Result<Json<Value>> {
    let player = auth::user(&app, &headers).await?;
    app.db(move |db| {
        let tx = db.transaction()?;
        let server = visible_server(&tx, player.id, character)?;
        let (entry, script, quote): (Summary, String, Option<String>) = tx.query_row(
            "SELECT id,name,created_at,script,fare_quote FROM saved_route_scripts
             WHERE player=?1 AND server=?2 AND id=?3",
            params![player.id, server, id],
            |row| Ok((summary(row)?, row.get(3)?, row.get(4)?)),
        )?;
        let mut preview = parse(&script)?;
        if let Some(quote) = quote.and_then(|raw| serde_json::from_str(&raw).ok()) {
            preview.apply_quote(&quote, FareSource::Library(id));
        }
        let training_compatible = training_script(&script).is_ok();
        Ok(Json(json!({"entry":entry,"script":script,"training_compatible":training_compatible,"preview":preview})))
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    name: String,
    script: String,
    fare_source: Option<FareSource>,
}

pub async fn save(
    State(app): State<App>,
    Path(character): Path<i64>,
    headers: HeaderMap,
    Json(draft): Json<Draft>,
) -> Result<Json<Value>> {
    let player = auth::writer(&app, &headers).await?;
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let server = visible_server(&tx, player.id, character)?;
        let name = draft.name.trim();
        if !label(name, 80) {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "Enter a script name of 1 to 80 characters.",
            ));
        }
        let mut preview = parse(&draft.script)?;
        let existing = tx
            .query_row(
                "SELECT id,name,created_at,script=?4 FROM saved_route_scripts
             WHERE player=?1 AND server=?2 AND name=?3",
                params![player.id, server, name, draft.script],
                |row| Ok((summary(row)?, row.get::<_, bool>(3)?)),
            )
            .optional()?;
        if let Some((entry, same)) = existing {
            if same {
                return Ok(Json(json!(entry)));
            }
            return Err(ApiError(
                StatusCode::CONFLICT,
                "A different script already has that name.",
            ));
        }
        let count: i64 = tx.query_row(
            "SELECT count(*) FROM saved_route_scripts WHERE player=?1 AND server=?2",
            params![player.id, server],
            |row| row.get(0),
        )?;
        if count >= 100 {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "This server library already contains 100 scripts.",
            ));
        }
        let quote = match draft.fare_source {
            Some(FareSource::Calculation(request)) => {
                native::quote_for_script(&tx, player.id, character, request, &draft.script)?
            }
            Some(FareSource::Library(id)) => {
                let raw: Option<String> = tx.query_row(
                    "SELECT fare_quote FROM saved_route_scripts
                     WHERE player=?1 AND server=?2 AND id=?3 AND script=?4 AND fare_quote IS NOT NULL",
                    params![player.id, server, id, draft.script], |row| row.get(0),
                ).optional()?;
                raw.and_then(|raw| serde_json::from_str::<FareQuote>(&raw).ok())
            }
            None => None,
        };
        let quote = draft.fare_source.zip(quote)
            .filter(|(source, quote)| preview.apply_quote(quote, *source))
            .map(|(_, quote)| json!(quote).to_string());
        let entry = tx.query_row(
            "INSERT INTO saved_route_scripts(player,server,name,script,created_at,fare_quote)
             VALUES(?1,?2,?3,?4,unixepoch(),?5) RETURNING id,name,created_at",
            params![player.id, server, name, draft.script, quote],
            summary,
        )?;
        tx.commit()?;
        Ok(Json(json!(entry)))
    })
    .await
}

pub async fn remove(
    State(app): State<App>,
    Path((character, id)): Path<(i64, i64)>,
    headers: HeaderMap,
) -> Result<StatusCode> {
    let player = auth::writer(&app, &headers).await?;
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let server = visible_server(&tx, player.id, character)?;
        let changed = tx.execute(
            "DELETE FROM saved_route_scripts WHERE player=?1 AND server=?2 AND id=?3",
            params![player.id, server, id],
        )?;
        if changed == 0 {
            return Err(ApiError(StatusCode::NOT_FOUND, "Resource unavailable."));
        }
        tx.commit()?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}
