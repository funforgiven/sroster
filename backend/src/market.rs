use crate::{
    auth,
    db::{ApiError, App, Result},
    items::CATEGORIES,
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

const MARKET_MATCH: &str = "(?2='all' OR i.category=?2) AND instr(i.search_name,?3)>0";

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
        let search = search.trim().to_lowercase();
        // The view checks freshness using unixepoch(). Keep the counts and page in
        // the same statement so a stall cannot age out between the observations.
        let (servers, server, listed_count, matching_count, page): (String, Option<String>, u64, u64, String) = db.query_row(
            &format!("WITH servers AS (
                SELECT DISTINCT server FROM public_stalls ORDER BY server COLLATE NOCASE,server
             ), selection AS (
                SELECT coalesce(?1,(SELECT server FROM servers LIMIT 1)) AS server
             ), stock AS (
                SELECT s.seller,i.character,i.slot,i.name,i.search_name,i.category,i.quantity,i.unit_gold
                FROM public_stalls s JOIN stall_items i ON i.character=s.character
                WHERE s.server=(SELECT server FROM selection)
             ), totals AS (
                SELECT count(*) AS listed,count(*) FILTER (WHERE {MARKET_MATCH}) AS matching FROM stock i
             ), page AS (
                SELECT i.seller,i.name,i.category,i.quantity,i.unit_gold FROM stock i WHERE {MARKET_MATCH}
                ORDER BY {order},i.seller COLLATE NOCASE,i.character,i.slot LIMIT 51 OFFSET ?4
             )
             SELECT (SELECT json_group_array(server) FROM servers),selection.server,totals.listed,totals.matching,
                (SELECT json_group_array(json_object('seller',seller,'name',name,'category',category,
                    'quantity',quantity,'unit_gold',unit_gold)) FROM page)
             FROM selection CROSS JOIN totals"),
            params![filter.server, category, search, offset],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )?;
        let unavailable = |_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Market listings unavailable.");
        let servers: Vec<String> = serde_json::from_str(&servers).map_err(unavailable)?;
        let mut listings: Vec<Value> = serde_json::from_str(&page).map_err(unavailable)?;
        let next = (listings.len() > 50).then(|| u64::from(offset) + 50);
        listings.truncate(50);
        Ok(Json(json!({"servers": servers, "server": server, "listings": listings, "next": next,
            "listed_count": listed_count, "matching_count": matching_count})))
    }).await
}

#[cfg(test)]
mod tests;
