use std::collections::BTreeMap;

use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    auth,
    db::{ApiError, App, Result},
    roster::VISIBLE,
    sharing::permissions,
    telemetry::{ReportTarget, hex_revision, installation_hash, label},
};

const MAX_ROWS: usize = 40_000;
const MAX_VALUE: u32 = 100_000;
pub(crate) const EDIT_ACTION: &str = "edit_town_buy";

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Item {
    id: u32,
    name: Option<String>,
    code: Option<String>,
    level: Option<u8>,
    enabled: Option<bool>,
    quantity: Option<u32>,
    from_level: Option<u32>,
    buy_once: Option<bool>,
}

#[derive(Deserialize)]
pub struct Frame {
    #[serde(flatten)]
    target: ReportTarget,
    revision: String,
    items: Vec<Item>,
}

fn valid_count(value: u32) -> bool {
    value <= MAX_VALUE
}

pub async fn ingest(State(app): State<App>, headers: HeaderMap, Json(frame): Json<Frame>) -> Result<StatusCode> {
    let hash = installation_hash(&headers)?;
    if !hex_revision(&frame.revision)
        || frame.items.len() > MAX_ROWS
        || !frame.items.windows(2).all(|pair| pair[0].id < pair[1].id)
        || frame.items.iter().any(|item| {
            item.id == 0
                || item.name.as_deref().is_some_and(|name| !label(name, 120))
                || item.code.as_deref().is_some_and(|code| !label(code, 120))
                || item.quantity.is_some_and(|value| !valid_count(value))
                || item.from_level.is_some_and(|value| !valid_count(value))
        })
    {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid Town Buy catalog."));
    }
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (character, installation, account) = frame.target.resolve(&tx, &hash)?;
        let revision: Option<String> = tx.query_row(
            "SELECT json_extract(latest,'$.town_buy_revision') FROM sroster_character WHERE id=?1",
            [character], |row| row.get(0),
        )?;
        if revision.as_deref() != Some(frame.revision.as_str()) {
            return Err(ApiError(StatusCode::CONFLICT, "Town Buy catalog changed."));
        }
        let items = json!(frame.items).to_string();
        let written = tx.execute(
            "INSERT INTO town_buy_frames(character,installation,account,at,revision,items)
             VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(character) DO UPDATE SET
                installation=excluded.installation,account=excluded.account,at=excluded.at,
                revision=excluded.revision,items=excluded.items
             WHERE town_buy_frames.installation!=excluded.installation
                OR town_buy_frames.account IS NOT excluded.account
                OR town_buy_frames.revision!=excluded.revision OR town_buy_frames.items=excluded.items",
            params![character, installation, account, frame.target.at, frame.revision, items],
        )?;
        if written == 0 {
            return Err(ApiError(StatusCode::CONFLICT, "Town Buy revision already describes different items."));
        }
        tx.commit()?;
        Ok(StatusCode::NO_CONTENT)
    }).await
}

#[derive(Deserialize)]
pub struct Filter {
    q: Option<String>,
    enabled: Option<bool>,
    offset: Option<usize>,
    limit: Option<usize>,
}

fn decode_items(raw: &str) -> Result<Vec<Item>> {
    serde_json::from_str(raw).map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Town Buy catalog unavailable."))
}

pub async fn get(
    State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap, Query(filter): Query<Filter>,
) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    let term = filter.q.as_deref().unwrap_or_default().trim();
    let (offset, limit) = (filter.offset.unwrap_or_default(), filter.limit.unwrap_or(50));
    if term.chars().count() > 120 || term.chars().any(char::is_control)
        || !(1..=100).contains(&limit) || offset > MAX_ROWS
    {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid Town Buy search."));
    }
    let numeric = !term.is_empty() && term.bytes().all(|byte| byte.is_ascii_digit());
    let model = term.parse::<u32>().ok();
    let term = term.to_lowercase();
    app.db(move |db| {
        let (revision, at, items, fresh, edit): (Option<String>, Option<i64>, Option<String>, bool, bool) = db.query_row(
            &format!("SELECT CASE WHEN i.id IS NOT NULL AND i.revoked_at IS NULL THEN json_extract(c.latest,'$.town_buy_revision') END,
                 f.at,f.items,unixepoch(c.received_at)>=unixepoch()-90,
                 {edit_scope} AND coalesce(json_extract(c.latest,'$.town_buy_edit'),0)
             FROM sroster_character c LEFT JOIN sroster_installation i ON i.id=c.installation_id
             LEFT JOIN town_buy_frames f ON f.character=c.id AND f.installation=i.id AND i.revoked_at IS NULL
                 AND f.account IS c.account_id AND f.revision=json_extract(c.latest,'$.town_buy_revision')
             WHERE c.id=?2 AND {VISIBLE}", edit_scope=permissions::write_scope(&[permissions::TOWN])),
            params![viewer,id], |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?,row.get(4)?)),
        )?;
        let Some(items) = items else {
            let status = if revision.is_some() { "waiting" } else { "unavailable" };
            return Ok(Json(json!({"status":status,"revision":revision,"at":null,"fresh":false,
                "editable":false,"total":0,"items":[],"next_offset":null})));
        };
        let mut items = decode_items(&items)?;
        items.retain(|item| {
            filter.enabled.is_none_or(|enabled| item.enabled == Some(enabled))
                && if numeric {
                    model == Some(item.id)
                } else {
                    term.is_empty() || [item.name.as_deref(), item.code.as_deref()].into_iter().flatten()
                        .any(|value| value.to_lowercase().contains(&term))
                }
        });
        let total = items.len();
        let next_offset = (offset + limit < total).then_some(offset + limit);
        let page: Vec<_> = items.into_iter().skip(offset).take(limit).collect();
        Ok(Json(json!({"status":"ready","revision":revision,"at":at,"fresh":fresh,
            "editable":fresh && edit,"total":total,"items":page,"next_offset":next_offset})))
    }).await
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Edit {
    expected_revision: String,
    item_id: u32,
    changes: BTreeMap<String, Value>,
}

impl Edit {
    pub(crate) fn parse(value: Value) -> Result<Self> {
        let invalid = || ApiError(StatusCode::BAD_REQUEST, "Invalid Town Buy item, changes or revision.");
        let edit: Self = serde_json::from_value(value).map_err(|_| invalid())?;
        if !hex_revision(&edit.expected_revision) || edit.item_id == 0 || edit.changes.is_empty()
            || edit.changes.iter().any(|(key, value)| match key.as_str() {
                "enabled" | "buy_once" => !value.is_boolean(),
                "quantity" | "from_level" => !value.as_u64().is_some_and(|n| n <= u64::from(MAX_VALUE)),
                _ => true,
            })
        {
            return Err(invalid());
        }
        Ok(edit)
    }

    pub(crate) fn matches(&self, report: &Value) -> bool {
        report["town_buy_edit"] == true && report["town_buy_revision"].as_str() == Some(self.expected_revision.as_str())
    }
}

pub(crate) fn matches_saved_edit(db: &Connection, character: i64, parameters: &Value) -> Result<bool> {
    let edit = Edit::parse(parameters.clone())?;
    let raw: Option<String> = db.query_row(
        "SELECT f.items FROM town_buy_frames f JOIN sroster_character c ON c.id=f.character
         AND c.installation_id=f.installation AND c.account_id IS f.account
         WHERE c.id=?1 AND f.revision=?2",
        params![character, edit.expected_revision], |row| row.get(0),
    ).optional()?;
    let Some(raw) = raw else { return Ok(false) };
    let items = decode_items(&raw)?;
    let Ok(index) = items.binary_search_by_key(&edit.item_id, |item| item.id) else { return Ok(false) };
    let item = json!(items[index]);
    Ok(edit.changes.keys().all(|key| !item[key.as_str()].is_null())
        && edit.changes.iter().any(|(key, value)| &item[key.as_str()] != value))
}

#[cfg(test)]
mod tests;
