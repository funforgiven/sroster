use super::{EVENT_ACCOUNT, EVENT_PRIVACY};
use crate::{
    auth,
    db::{App, Result},
    items::DROP_EVENT_KIND,
    roster::VISIBLE,
};
use axum::{
    Json,
    extract::{Path, State},
    http::HeaderMap,
};
use rusqlite::{Connection, params};
use serde_json::{Value, json};

const WINDOW: i64 = 24 * 60 * 60;

pub async fn get(State(app): State<App>, headers: HeaderMap, Path(id): Path<i64>) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    app.db(move |db| {
        let tx = db.transaction()?;
        snapshot(&tx, viewer, id, chrono::Utc::now().timestamp()).map(Json)
    }).await
}

pub(crate) fn snapshot(db: &Connection, viewer: i64, id: i64, now: i64) -> Result<Value> {
    db.query_row(&format!("SELECT 1 FROM sroster_character c WHERE c.id=?2 AND {VISIBLE}"),
        params![viewer, id], |_| Ok(()))?;
    let mut stmt = db.prepare(&format!(
        "SELECT e.id,e.at,{DROP_EVENT_KIND},e.label,e.amount,e.previous,c.name,c.server,
                p.recipient,p.quantity,p.plus,p.category
         FROM character_events e JOIN sroster_character c ON c.id=e.character
         LEFT JOIN drop_items d ON d.event=e.id LEFT JOIN party_loot_receipts p ON p.event=e.id
         WHERE e.character=?2 AND e.at>=?3 AND {EVENT_PRIVACY} AND {EVENT_ACCOUNT}
           AND (c.owner_id=?1 OR e.account IS c.account_id)
           AND ((?4='drops' AND e.kind IN ('drop','rare_drop','party_loot')) OR (?4='deaths' AND e.kind='death'))
         ORDER BY e.at DESC,e.id DESC LIMIT 5"
    ))?;
    let mut events = |kind: &str| -> Result<Vec<Value>> {
        let rows = stmt.query_map(params![viewer, id, now - WINDOW, kind], |row| {
            let party_loot = if let Some(recipient) = row.get::<_, Option<String>>(8)? {
                Some(json!({
                    "recipient": recipient,
                    "quantity": row.get::<_, Option<u16>>(9)?,
                    "plus": row.get::<_, Option<u8>>(10)?,
                    "category": row.get::<_, Option<String>>(11)?,
                }))
            } else {
                None
            };
            Ok(json!({
                "id": row.get::<_, i64>(0)?,
                "at": row.get::<_, i64>(1)?,
                "kind": row.get::<_, String>(2)?,
                "label": row.get::<_, Option<String>>(3)?,
                "amount": row.get::<_, Option<i64>>(4)?,
                "previous": row.get::<_, Option<i64>>(5)?,
                "elapsed_seconds": null,
                "character_id": id,
                "character": row.get::<_, String>(6)?,
                "server": row.get::<_, String>(7)?,
                "party_loot": party_loot,
            }))
        })?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    };
    let drops = events("drops")?;
    let deaths = events("deaths")?;
    let expires_at = [drops.last(), deaths.last()].into_iter().flatten()
        .filter_map(|event| event["at"].as_i64()).min().map(|at| at.saturating_add(WINDOW + 1));
    Ok(json!({"drops":drops,"deaths":deaths,"expires_at":expires_at}))
}
