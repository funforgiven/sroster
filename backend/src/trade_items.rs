use axum::{Json, extract::{Path, Query, State}, http::{HeaderMap, StatusCode}};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    auth, db::{ApiError, App, Result}, roster::VISIBLE, sharing::permissions,
    telemetry::{ReportTarget, hex_revision, installation_hash, label},
};

const MAX_ITEMS: usize = 1024;
const MAX_QUANTITY: u32 = i32::MAX as u32;
pub(crate) const EDIT_ACTION: &str = "edit_trade_items";

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Item {
    id: u32,
    code: Option<String>,
    name: Option<String>,
    enabled: Option<bool>,
    quantity: Option<u32>,
}

#[derive(Deserialize)]
pub struct Frame {
    #[serde(flatten)]
    target: ReportTarget,
    revision: String,
    items: Vec<Item>,
}

fn decode(raw: &str) -> Result<Vec<Item>> {
    serde_json::from_str(raw).map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Saved trade items unavailable."))
}

pub async fn ingest(State(app): State<App>, headers: HeaderMap, Json(frame): Json<Frame>) -> Result<StatusCode> {
    let hash = installation_hash(&headers)?;
    if !hex_revision(&frame.revision) || frame.items.len() > MAX_ITEMS
        || !frame.items.windows(2).all(|pair| pair[0].id < pair[1].id)
        || frame.items.iter().any(|item| item.id == 0
            || item.code.as_deref().is_some_and(|code| !label(code, 255))
            || item.name.as_deref().is_some_and(|name| !label(name, 255))
            || item.quantity.is_some_and(|quantity| quantity > MAX_QUANTITY))
    {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid saved trade items."));
    }
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (character, installation, account) = frame.target.resolve(&tx, &hash)?;
        let revision: Option<String> = tx.query_row(
            "SELECT json_extract(latest,'$.trade_items_revision') FROM sroster_character WHERE id=?1",
            [character], |row| row.get(0),
        )?;
        if revision.as_deref() != Some(frame.revision.as_str()) {
            return Err(ApiError(StatusCode::CONFLICT, "Trade items revision changed."));
        }
        let written = tx.execute("INSERT INTO trade_item_frames(character,installation,account,at,revision,items)
            VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(character) DO UPDATE SET installation=excluded.installation,
            account=excluded.account,at=excluded.at,revision=excluded.revision,items=excluded.items
            WHERE trade_item_frames.installation!=excluded.installation OR trade_item_frames.account IS NOT excluded.account
              OR trade_item_frames.revision!=excluded.revision OR trade_item_frames.items=excluded.items",
            params![character, installation, account, frame.target.at, frame.revision, json!(frame.items).to_string()])?;
        if written == 0 {
            return Err(ApiError(StatusCode::CONFLICT, "Trade items revision already describes different rows."));
        }
        tx.commit()?;
        Ok(StatusCode::NO_CONTENT)
    }).await
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Sort {
    #[default]
    Id,
    Name,
    Enabled,
    Quantity,
}

#[derive(Deserialize)]
pub struct Filter {
    q: Option<String>,
    sort: Option<Sort>,
    descending: Option<bool>,
}

pub async fn get(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap,
    Query(filter): Query<Filter>,
) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    let term = filter.q.as_deref().unwrap_or_default().trim();
    if term.chars().count() > 255 || term.chars().any(char::is_control) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid trade item search."));
    }
    let term = term.to_lowercase();
    app.db(move |db| {
        let (revision, at, raw, fresh, edit): (Option<String>, Option<i64>, Option<String>, bool, bool) = db.query_row(
            &format!("SELECT CASE WHEN i.id IS NOT NULL AND i.revoked_at IS NULL THEN json_extract(c.latest,'$.trade_items_revision') END,
                f.at,f.items,unixepoch(c.received_at)>=unixepoch()-90,
                {edit_scope} AND coalesce(json_extract(c.latest,'$.trade_items_edit'),0)
              FROM sroster_character c LEFT JOIN sroster_installation i ON i.id=c.installation_id
              LEFT JOIN trade_item_frames f ON f.character=c.id AND f.installation=i.id AND i.revoked_at IS NULL
                AND f.account IS c.account_id AND f.revision=json_extract(c.latest,'$.trade_items_revision')
              WHERE c.id=?2 AND {VISIBLE}", edit_scope=permissions::write_scope(&[permissions::ECONOMY])), params![viewer, id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
        )?;
        let Some(raw) = raw else {
            let status = if revision.is_some() { "waiting" } else { "unavailable" };
            return Ok(Json(json!({"status":status,"at":null,"revision":revision,"fresh":false,"editable":false,"items":null})));
        };
        let mut items = decode(&raw)?;
        items.retain(|item| term.is_empty() || item.id.to_string().contains(&term)
            || [item.name.as_deref(), item.code.as_deref()].into_iter().flatten().any(|label| label.to_lowercase().contains(&term)));
        match filter.sort.unwrap_or_default() {
            Sort::Id => (),
            Sort::Name => items.sort_by_cached_key(|item| (item.name.as_deref().unwrap_or_default().to_lowercase(), item.id)),
            Sort::Enabled => items.sort_unstable_by_key(|item| (item.enabled, item.id)),
            Sort::Quantity => items.sort_unstable_by_key(|item| (item.quantity, item.id)),
        }
        if filter.descending == Some(true) { items.reverse(); }
        Ok(Json(json!({"status":"ready","at":at,"revision":revision,"fresh":fresh,"editable":edit && fresh,"items":items})))
    }).await
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Changes {
    #[serde(skip_serializing_if = "Option::is_none")]
    enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    quantity: Option<u32>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Edit {
    expected_revision: String,
    item_ids: Vec<u32>,
    changes: Changes,
}

impl Edit {
    pub(crate) fn parse(value: Value) -> Result<Self> {
        let invalid = || ApiError(StatusCode::BAD_REQUEST, "Invalid trade item selection, quantity or revision.");
        let mut edit: Self = serde_json::from_value(value).map_err(|_| invalid())?;
        edit.item_ids.sort_unstable();
        if !hex_revision(&edit.expected_revision) || !(1..=MAX_ITEMS).contains(&edit.item_ids.len())
            || edit.item_ids[0] == 0 || edit.item_ids.windows(2).any(|pair| pair[0] == pair[1])
            || (edit.changes.enabled.is_none() && edit.changes.quantity.is_none())
            || edit.changes.quantity.is_some_and(|value| value > MAX_QUANTITY)
        {
            return Err(invalid());
        }
        Ok(edit)
    }

    pub(crate) fn matches(&self, report: &Value) -> bool {
        report["trade_items_edit"] == true && report["trade_items_revision"].as_str() == Some(self.expected_revision.as_str())
    }
}

pub(crate) fn matches_saved_edit(db: &Connection, character: i64, parameters: &Value) -> Result<bool> {
    let edit = Edit::parse(parameters.clone())?;
    let raw: Option<String> = db.query_row("SELECT f.items FROM trade_item_frames f JOIN sroster_character c ON c.id=f.character
        AND c.installation_id=f.installation AND c.account_id IS f.account WHERE c.id=?1 AND f.revision=?2",
        params![character, edit.expected_revision], |row| row.get(0)).optional()?;
    let Some(raw) = raw else { return Ok(false) };
    let items = decode(&raw)?;
    let mut changed = false;
    for id in edit.item_ids {
        let Ok(index) = items.binary_search_by_key(&id, |item| item.id) else { return Ok(false) };
        let item = &items[index];
        if item.code.is_none() || (edit.changes.enabled.is_some() && item.enabled.is_none())
            || (edit.changes.quantity.is_some() && item.quantity.is_none()) { return Ok(false) }
        changed |= edit.changes.enabled.is_some_and(|value| item.enabled != Some(value))
            || edit.changes.quantity.is_some_and(|value| item.quantity != Some(value));
    }
    Ok(changed)
}

#[cfg(test)]
mod tests;
