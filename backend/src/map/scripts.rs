use super::{native, routes::{FareQuote, FareSource, parse, parse_with_walk_on, reverse_script, training_script, visible_server}};
use crate::{
    auth,
    db::{ApiError, App, Result},
    live::Change,
    telemetry::label,
};
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, OptionalExtension, Row, TransactionBehavior, params};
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

pub(crate) fn snapshot(db: &Connection, player: i64, character: i64) -> Result<Value> {
    let server = visible_server(db, player, character)?;
    let scripts = db
        .prepare(
            "SELECT id,name,created_at FROM saved_route_scripts
             WHERE player=?1 AND server=?2 ORDER BY name COLLATE NOCASE,id",
        )?
        .query_map(params![player, server], summary)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(json!({"server":server,"scripts":scripts}))
}

pub async fn list(
    State(app): State<App>,
    Path(character): Path<i64>,
    headers: HeaderMap,
) -> Result<Json<Value>> {
    let player = auth::user(&app, &headers).await?;
    app.db(move |db| {
        let tx = db.transaction()?;
        Ok(Json(snapshot(&tx, player.id, character)?))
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
        let (entry, script, quote, named_gates): (Summary, String, Option<String>, bool) = tx.query_row(
            "SELECT s.id,s.name,s.created_at,s.script,s.fare_quote,json_extract(c.latest,'$.training_named_gates') IS 1
             FROM saved_route_scripts s JOIN sroster_character c ON c.id=?4
             WHERE s.player=?1 AND s.server=?2 AND s.id=?3",
            params![player.id, server, id, character],
            |row| Ok((summary(row)?, row.get(3)?, row.get(4)?, row.get(5)?)),
        )?;
        let quote: Option<FareQuote> = quote.and_then(|raw| serde_json::from_str(&raw).ok());
        let mut preview = parse_with_walk_on(&script, quote.as_ref().map_or(&[], |q| q.walk_on_steps.as_slice()))?;
        if let Some(quote) = quote {
            preview.apply_quote(&quote, FareSource::Library(id));
        }
        let training = training_script(&script);
        let training_requires_publisher_update = !named_gates && training.as_ref().is_ok_and(|script| script.needs_named_gates);
        let training_compatible = training.is_ok() && !training_requires_publisher_update;
        Ok(Json(json!({"entry":entry,"script":script,"training_compatible":training_compatible,
            "training_requires_publisher_update":training_requires_publisher_update,"preview":preview})))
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

fn route_quote(db: &Connection, player: i64, character: i64, server: &str, source: FareSource, script: &str) -> Result<Option<FareQuote>> {
    match source {
        FareSource::Calculation(request) => native::quote_for_script(db, player, character, request, script),
        FareSource::Library(id) => {
            let saved: Option<(String, String)> = db.query_row(
                "SELECT script,fare_quote FROM saved_route_scripts
                 WHERE player=?1 AND server=?2 AND id=?3 AND fare_quote IS NOT NULL",
                params![player, server, id], |row| Ok((row.get(0)?, row.get(1)?)),
            ).optional()?;
            Ok(saved.and_then(|(original, raw)| serde_json::from_str::<FareQuote>(&raw).ok()?.for_script(&original, script)))
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reverse {
    script: String,
    fare_source: Option<FareSource>,
    request_id: Option<uuid::Uuid>,
}

pub async fn reverse(
    State(app): State<App>,
    Path(character): Path<i64>,
    headers: HeaderMap,
    Json(input): Json<Reverse>,
) -> Result<(StatusCode, Json<Value>)> {
    let actor = auth::csrf_user(&app, &headers).await?.id;
    let planner = app.job_routes.clone();
    let result = app.db(move |db| {
        let behavior = if input.request_id.is_some() { TransactionBehavior::Immediate } else { TransactionBehavior::Deferred };
        let tx = db.transaction_with_behavior(behavior)?;
        let server = visible_server(&tx, actor, character)?;
        let unverified = || ApiError(StatusCode::CONFLICT, "Every teleport needs a verified return link to reverse this route.");
        let quote = input.fare_source.map(|source| {
            route_quote(&tx, actor, character, &server, source, &input.script)?.ok_or_else(unverified)
        }).transpose()?;
        if let Some(quote) = quote.as_ref().filter(|quote| !quote.walk_on_steps.is_empty()) {
            let id = input.request_id.ok_or(ApiError(StatusCode::CONFLICT, "Provide a request ID to calculate a return route through recorded portal crossings."))?;
            let preview = parse_with_walk_on(&input.script, &quote.walk_on_steps)?;
            let itinerary = quote.recorded_itinerary.clone();
            let receipt = native::enqueue_reverse(&tx, planner.as_deref(), actor, character, id, &preview, itinerary)?;
            tx.commit()?;
            return Ok((StatusCode::ACCEPTED, Json(receipt)));
        }
        let script = reverse_script(&input.script)?;
        let mut preview = parse(&script)?;
        if preview.teleports > 0 {
            let source = input.fare_source.ok_or_else(unverified)?;
            let quote = quote.and_then(FareQuote::reversed).ok_or_else(unverified)?;
            if !preview.apply_quote(&quote, source) {
                return Err(unverified());
            }
        }
        Ok((StatusCode::OK, Json(json!({"script":script,"preview":preview}))))
    }).await?;
    if result.0 == StatusCode::ACCEPTED {
        native::publish_calculation(&app, actor, character);
    }
    Ok(result)
}

pub async fn save(
    State(app): State<App>,
    Path(character): Path<i64>,
    headers: HeaderMap,
    Json(draft): Json<Draft>,
) -> Result<Json<Value>> {
    let player = auth::writer(&app, &headers).await?.id;
    let (entry, created) = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let server = visible_server(&tx, player, character)?;
        let name = draft.name.trim();
        if !label(name, 80) {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "Enter a script name of 1 to 80 characters.",
            ));
        }
        let quote = match draft.fare_source {
            Some(source) => route_quote(&tx, player, character, &server, source, &draft.script)?,
            None => None,
        };
        let mut preview = parse_with_walk_on(&draft.script, quote.as_ref().map_or(&[], |q| q.walk_on_steps.as_slice()))?;
        let quote = draft.fare_source.zip(quote).filter(|(source, quote)| preview.apply_quote(quote, *source));
        let existing = tx
            .query_row(
                "SELECT id,name,created_at,script=?4 FROM saved_route_scripts
             WHERE player=?1 AND server=?2 AND name=?3",
                params![player, server, name, draft.script],
                |row| Ok((summary(row)?, row.get::<_, bool>(3)?)),
            )
            .optional()?;
        if let Some((entry, same)) = existing {
            if same {
                if let Some((_, quote)) = quote.filter(|(_, quote)| !quote.walk_on_steps.is_empty()) {
                    tx.execute("UPDATE saved_route_scripts SET fare_quote=?2 WHERE id=?1
                        AND json_type(fare_quote,'$.walk_on_steps') IS NULL", params![entry.id, json!(quote).to_string()])?;
                }
                tx.commit()?;
                return Ok((entry, false));
            }
            return Err(ApiError(
                StatusCode::CONFLICT,
                "A different script already has that name.",
            ));
        }
        let count: i64 = tx.query_row(
            "SELECT count(*) FROM saved_route_scripts WHERE player=?1 AND server=?2",
            params![player, server],
            |row| row.get(0),
        )?;
        if count >= 100 {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "This server library already contains 100 scripts.",
            ));
        }
        let quote = quote.map(|(_, quote)| json!(quote).to_string());
        let entry = tx.query_row(
            "INSERT INTO saved_route_scripts(player,server,name,script,created_at,fare_quote)
             VALUES(?1,?2,?3,?4,unixepoch(),?5) RETURNING id,name,created_at",
            params![player, server, name, draft.script, quote],
            summary,
        )?;
        tx.commit()?;
        Ok((entry, true))
    })
    .await?;
    if created {
        let _ = app.view_changes.send(Change::RouteLibrary(player));
    }
    Ok(Json(json!(entry)))
}

pub async fn remove(
    State(app): State<App>,
    Path((character, id)): Path<(i64, i64)>,
    headers: HeaderMap,
) -> Result<StatusCode> {
    let player = auth::writer(&app, &headers).await?.id;
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let server = visible_server(&tx, player, character)?;
        let changed = tx.execute(
            "DELETE FROM saved_route_scripts WHERE player=?1 AND server=?2 AND id=?3",
            params![player, server, id],
        )?;
        if changed == 0 {
            return Err(ApiError(StatusCode::NOT_FOUND, "Resource unavailable."));
        }
        tx.commit()?;
        Ok(())
    })
    .await?;
    let _ = app.view_changes.send(Change::RouteLibrary(player));
    Ok(StatusCode::NO_CONTENT)
}
