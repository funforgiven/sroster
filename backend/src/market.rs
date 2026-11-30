use crate::{
    auth,
    db::{ApiError, App, Result},
    roster::VISIBLE,
    telemetry::{ReportTarget, installation_hash, label},
};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashSet;

const CATEGORIES: &[&str] = &["weapons", "armor", "shields", "accessories", "other"];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Item {
    slot: u16,
    name: String,
    category: String,
    quantity: u32,
    unit_gold: i64,
}
#[derive(Deserialize)]
pub struct Frame {
    #[serde(flatten)]
    target: ReportTarget,
    open: bool,
    items: Vec<Item>,
}
pub async fn ingest(
    State(app): State<App>,
    headers: HeaderMap,
    Json(frame): Json<Frame>,
) -> Result<StatusCode> {
    let hash = installation_hash(&headers)?;
    let mut slots = HashSet::new();
    if frame.items.len() > 256
        || (!frame.open && !frame.items.is_empty())
        || frame.items.iter().any(|i| {
            !slots.insert(i.slot)
                || !label(&i.name, 120)
                || !CATEGORIES.contains(&i.category.as_str())
                || i.quantity == 0
                || !(0..=9_007_199_254_740_991).contains(&i.unit_gold)
        })
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Invalid stall inventory.",
        ));
    }
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (id, installation, account) = frame.target.resolve(&tx, &hash)?;
        let updated = tx.execute(
            "INSERT INTO character_stalls(character,installation,account,at,open,received)
             SELECT ?1,?2,?3,?4,?5,unixepoch(received_at) FROM sroster_character WHERE id=?1
             ON CONFLICT(character) DO UPDATE SET installation=excluded.installation,
                 account=excluded.account,at=excluded.at,open=excluded.open,received=excluded.received
             WHERE excluded.at>character_stalls.at",
            params![id, installation, account, frame.target.at, frame.open],
        )?;
        if updated != 0 {
            tx.execute("DELETE FROM stall_items WHERE character=?1", [id])?;
            let mut insert = tx.prepare(
                "INSERT INTO stall_items(character,slot,name,search_name,category,quantity,unit_gold)
                 VALUES(?1,?2,?3,?4,?5,?6,?7)",
            )?;
            for item in frame.items {
                let name = item.name.trim();
                insert.execute(params![id, item.slot, name, name.to_lowercase(), item.category, item.quantity, item.unit_gold])?;
            }
        }
        tx.commit()?;
        Ok(())
    }).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn detail(
    State(app): State<App>,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    app.db(move |db| {
        let tx = db.transaction()?;
        let (owner, revision, enabled): (bool, i64, bool) = tx.query_row(
            &format!("SELECT c.owner_id=?1, coalesce(p.revision,0), coalesce(p.enabled,0)
                      FROM sroster_character c LEFT JOIN stall_publication p ON p.character=c.id
                      WHERE {VISIBLE} AND c.id=?2"),
            params![viewer, id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let latest = tx.query_row(
            "SELECT s.at,s.open,s.received>=unixepoch()-90 AND s.at>=unixepoch()-90
                    AND unixepoch(c.received_at)>=unixepoch()-90 AND i.revoked_at IS NULL
             FROM character_stalls s JOIN sroster_character c ON c.id=s.character
                    AND c.account_id IS s.account AND c.installation_id=s.installation
             JOIN sroster_installation i ON i.id=s.installation WHERE c.id=?1",
            [id], |r| Ok(json!({"at": r.get::<_,i64>(0)?, "open": r.get::<_,bool>(1)?, "fresh": r.get::<_,bool>(2)?})),
        ).optional()?;
        let mut query = tx.prepare("SELECT slot,name,category,quantity,unit_gold FROM stall_items WHERE character=?1 ORDER BY slot")?;
        let items = query.query_map([id], |r| Ok(json!({
            "slot": r.get::<_,u16>(0)?, "name": r.get::<_,String>(1)?, "category": r.get::<_,String>(2)?,
            "quantity": r.get::<_,u32>(3)?, "unit_gold": r.get::<_,i64>(4)?,
        })))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(Json(json!({"latest": latest, "items": items, "publication": owner.then(|| json!({"revision": revision, "enabled": enabled}))})))
    }).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Consent {
    revision: i64,
    enabled: bool,
}
pub async fn publish(
    State(app): State<App>,
    Path(id): Path<i64>,
    headers: HeaderMap,
    Json(change): Json<Consent>,
) -> Result<StatusCode> {
    let owner = auth::writer(&app, &headers).await?.id;
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let revision: i64 = tx.query_row(
            "SELECT coalesce(p.revision,0) FROM sroster_character c LEFT JOIN stall_publication p
             ON p.character=c.id WHERE c.id=?1 AND c.owner_id=?2",
            params![id,owner], |r| r.get(0),
        )?;
        if change.revision != revision {
            return Err(ApiError(StatusCode::CONFLICT, "Stall publication changed. Reload its settings."));
        }
        tx.execute(
            "INSERT INTO stall_publication(character,revision,enabled) VALUES(?1,?2,?3)
             ON CONFLICT(character) DO UPDATE SET revision=excluded.revision,enabled=excluded.enabled",
            params![id, revision+1, change.enabled],
        )?;
        tx.commit()?;
        Ok(())
    }).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct Browse {
    server: Option<String>,
    q: Option<String>,
    category: Option<String>,
    sort: Option<String>,
    offset: Option<u32>,
}
pub async fn browse(State(app): State<App>, Query(filter): Query<Browse>) -> Result<Json<Value>> {
    let search = filter.q.unwrap_or_default();
    let category = filter.category.unwrap_or_else(|| "all".into());
    if filter.server.as_ref().is_some_and(|s| !label(s, 120))
        || search.chars().count() > 120
        || search.chars().any(char::is_control)
        || (category != "all" && !CATEGORIES.contains(&category.as_str()))
    {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid market filter."));
    }
    let order = match filter.sort.as_deref().unwrap_or("cheapest") {
        "cheapest" => "i.unit_gold ASC,i.search_name",
        "dearest" => "i.unit_gold DESC,i.search_name",
        "name" => "i.search_name,i.unit_gold ASC",
        _ => return Err(ApiError(StatusCode::BAD_REQUEST, "Unknown market sort.")),
    };
    let offset = filter.offset.unwrap_or(0);
    app.db(move |db| {
        let tx = db.transaction()?;
        let servers = tx.prepare("SELECT DISTINCT server FROM public_stalls ORDER BY server COLLATE NOCASE,server")?
            .query_map([], |r| r.get::<_,String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let server = filter.server.or_else(|| servers.first().cloned());
        let mut stmt = tx.prepare(&format!(
            "SELECT s.seller,i.name,i.category,i.quantity,i.unit_gold FROM public_stalls s
             JOIN stall_items i ON i.character=s.character WHERE s.server=?1 AND (?2='all' OR i.category=?2)
             AND instr(i.search_name,?3)>0 ORDER BY {order},s.seller COLLATE NOCASE,s.character,i.slot LIMIT 51 OFFSET ?4"
        ))?;
        let mut listings = stmt.query_map(params![server, category, search.trim().to_lowercase(), offset], |r| Ok(json!({
            "seller": r.get::<_,String>(0)?, "name": r.get::<_,String>(1)?, "category": r.get::<_,String>(2)?,
            "quantity": r.get::<_,u32>(3)?, "unit_gold": r.get::<_,i64>(4)?,
        })))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let next = (listings.len() > 50).then(|| u64::from(offset) + 50);
        listings.truncate(50);
        Ok(Json(json!({"servers": servers, "server": server, "listings": listings, "next": next})))
    }).await
}

#[cfg(test)]
mod tests;
