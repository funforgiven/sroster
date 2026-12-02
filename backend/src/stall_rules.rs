use std::collections::BTreeSet;

use axum::{Json, extract::{Path, Query, State}, http::{HeaderMap, StatusCode}};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    auth, db::{ApiError, App, Result}, roster::VISIBLE, sharing::permissions,
    telemetry::{ReportTarget, hex_revision, installation_hash, label},
};

pub(crate) mod inventory;

const MAX_ROWS: usize = 40_000;
const PAGE_SIZE: usize = 50;
pub(crate) const EDIT_ACTION: &str = "edit_stall_rules";

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    id: u32,
    code: Option<String>,
    name: Option<String>,
    level: Option<u8>,
    rare: Option<bool>,
    type_ids: Option<[u8; 3]>,
    stall: Option<bool>,
    stall_price: Option<String>,
    consignment: Option<bool>,
    consignment_price: Option<String>,
    quantity: Option<u32>,
}

#[derive(Deserialize)]
pub struct Frame {
    #[serde(flatten)]
    target: ReportTarget,
    revision: String,
    rows: Vec<Rule>,
}

fn price(value: &str) -> Option<i64> {
    let number = value.parse::<i64>().ok()?;
    (number >= 0 && number.to_string() == value).then_some(number)
}

fn decode(raw: &str) -> Result<Vec<Rule>> {
    serde_json::from_str(raw)
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Saved stall rules unavailable."))
}

pub async fn ingest(State(app): State<App>, headers: HeaderMap, Json(frame): Json<Frame>) -> Result<StatusCode> {
    let hash = installation_hash(&headers)?;
    if !hex_revision(&frame.revision) || frame.rows.len() > MAX_ROWS
        || !frame.rows.windows(2).all(|pair| pair[0].id < pair[1].id)
        || frame.rows.iter().any(|row| row.id == 0
            || row.code.as_deref().is_some_and(|code| !label(code, 120))
            || row.name.as_deref().is_some_and(|name| !label(name, 120))
            || row.quantity.is_some_and(|quantity| quantity > i32::MAX as u32)
            || [row.stall_price.as_deref(), row.consignment_price.as_deref()].into_iter()
                .flatten().any(|value| price(value).is_none()))
    {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid stall rules."));
    }
    let character = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (character, installation, account) = frame.target.resolve(&tx, &hash)?;
        let advertised: Option<String> = tx.query_row(
            "SELECT json_extract(latest,'$.stall_rules_revision') FROM sroster_character WHERE id=?1",
            [character], |row| row.get(0),
        )?;
        if advertised.as_deref() != Some(frame.revision.as_str()) {
            return Err(ApiError(StatusCode::CONFLICT, "Stall rules revision changed."));
        }
        let rows = serde_json::to_string(&frame.rows)
            .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "Invalid stall rules."))?;
        let written = tx.execute("INSERT INTO stall_rule_frames(character,installation,account,at,revision,rules)
            VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(character) DO UPDATE SET installation=excluded.installation,
            account=excluded.account,at=excluded.at,revision=excluded.revision,rules=excluded.rules
            WHERE stall_rule_frames.installation!=excluded.installation OR stall_rule_frames.account IS NOT excluded.account
                OR stall_rule_frames.revision!=excluded.revision OR stall_rule_frames.rules=excluded.rules",
            params![character, installation, account, frame.target.at, frame.revision, rows])?;
        if written == 0 {
            return Err(ApiError(StatusCode::CONFLICT, "Stall rules revision already describes different rows."));
        }
        tx.commit()?;
        Ok(character)
    }).await?;
    let _ = app.view_changes.send(crate::live::Change::StallRules(character));
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
enum Category { Gold, Wearable, Potion, Alchemy, Pet, Quest, Event, Other }

impl Rule {
    fn selectable(&self) -> bool {
        self.code.is_some() && (self.stall.is_some() || self.stall_price.is_some() || self.consignment.is_some()
            || self.consignment_price.is_some() || self.quantity.is_some())
    }

    fn category(&self) -> Category {
        // The exact ID/code match supplies type IDs from this character's native catalog.
        if self.code.as_deref().is_some_and(|code| code.starts_with("ITEM_EVENT_")) {
            return Category::Event;
        }
        match self.type_ids {
            Some([3, 5, 0]) => Category::Gold,
            Some([1, _, _]) => Category::Wearable,
            Some([3, 1, 1..=3 | 8] | [3, 2, 1 | 6 | 8] | [3, 13, 1]) => Category::Potion,
            Some([3, 10 | 11, _]) => Category::Alchemy,
            Some([2, 1, _] | [3, 1, 4 | 6 | 9] | [3, 2, 7] | [3, 13, 12 | 15] | [3, 16, _]) => Category::Pet,
            Some([3, 9, 0]) => Category::Quest,
            _ => Category::Other,
        }
    }

    fn matches(&self, term: &str, category: Option<Category>) -> bool {
        category.is_none_or(|category| self.category() == category)
            && (term.is_empty() || match term.parse::<u32>() {
                Ok(id) => id == self.id,
                Err(_) => [self.name.as_deref(), self.code.as_deref()].into_iter().flatten()
                    .any(|value| value.to_lowercase().contains(term)),
            })
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Changes {
    #[serde(skip_serializing_if = "Option::is_none")]
    stall: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stall_price: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    consignment: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    consignment_price: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    quantity: Option<u32>,
}

impl Changes {
    fn valid(&self) -> bool {
        (self.stall.is_some() || self.stall_price.is_some() || self.consignment.is_some()
            || self.consignment_price.is_some() || self.quantity.is_some())
            && self.quantity.is_none_or(|quantity| quantity <= i32::MAX as u32)
            && [self.stall_price.as_deref(), self.consignment_price.as_deref()].into_iter()
                .flatten().all(|value| price(value).is_some())
    }

    fn observed(&self, row: &Rule) -> bool {
        row.code.is_some()
            && (self.stall.is_none() || row.stall.is_some())
            && (self.consignment.is_none() || row.consignment.is_some())
            && (self.quantity.is_none() || row.quantity.is_some())
            && (self.stall_price.is_none() || row.stall_price.is_some())
            && (self.consignment_price.is_none() || row.consignment_price.is_some())
    }

    fn differs(&self, row: &Rule) -> bool {
        self.stall.is_some_and(|v| row.stall != Some(v))
            || self.consignment.is_some_and(|v| row.consignment != Some(v))
            || self.quantity.is_some_and(|v| row.quantity != Some(v))
            || self.stall_price.as_ref().is_some_and(|v| row.stall_price.as_ref() != Some(v))
            || self.consignment_price.as_ref().is_some_and(|v| row.consignment_price.as_ref() != Some(v))
    }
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
        let invalid = || ApiError(StatusCode::BAD_REQUEST, "Invalid stall rule selection, values or revision.");
        let mut edit: Self = serde_json::from_value(value).map_err(|_| invalid())?;
        edit.item_ids.sort_unstable();
        if !hex_revision(&edit.expected_revision) || !(1..=MAX_ROWS).contains(&edit.item_ids.len())
            || edit.item_ids[0] == 0 || edit.item_ids.windows(2).any(|pair| pair[0] == pair[1]) || !edit.changes.valid()
        {
            return Err(invalid());
        }
        Ok(edit)
    }

    pub(crate) fn matches(&self, report: &Value) -> bool {
        report["stall_rules_edit"] == true && report["stall_rules_revision"].as_str() == Some(self.expected_revision.as_str())
    }
}

pub(crate) fn matches_saved_edit(db: &Connection, character: i64, parameters: &Value) -> Result<bool> {
    let edit = Edit::parse(parameters.clone())?;
    let raw: Option<String> = db.query_row("SELECT f.rules FROM stall_rule_frames f JOIN sroster_character c ON c.id=f.character
        AND c.installation_id=f.installation AND c.account_id IS f.account WHERE c.id=?1 AND f.revision=?2",
        params![character, edit.expected_revision], |row| row.get(0)).optional()?;
    let Some(raw) = raw else { return Ok(false) };
    let rows = decode(&raw)?;
    let mut changed = false;
    for id in edit.item_ids {
        let Ok(index) = rows.binary_search_by_key(&id, |row| row.id) else { return Ok(false) };
        let row = &rows[index];
        if !edit.changes.observed(row) { return Ok(false) }
        changed |= edit.changes.differs(row);
    }
    Ok(changed)
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Sort {
    #[default]
    Id,
    Name,
    StallPrice,
    ConsignmentPrice,
    Quantity,
}

#[derive(Deserialize)]
pub struct Filter {
    q: Option<String>,
    category: Option<Category>,
    sort: Option<Sort>,
    descending: Option<bool>,
    offset: Option<usize>,
    selection: Option<bool>,
    range_start: Option<u32>,
    range_end: Option<u32>,
}

pub async fn get(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap,
    Query(filter): Query<Filter>,
) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    let term = filter.q.as_deref().unwrap_or_default().trim();
    let offset = filter.offset.unwrap_or_default();
    let selection = filter.selection == Some(true);
    let range = filter.range_start.zip(filter.range_end);
    if term.chars().count() > 120 || term.chars().any(char::is_control) || offset > MAX_ROWS
        || (filter.range_start.is_some() || filter.range_end.is_some()) && (!selection || range.is_none())
    {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid stall filter search or offset."));
    }
    let term = term.to_lowercase();
    app.db(move |db| {
        let (revision, at, raw, fresh, edit): (Option<String>, Option<i64>, Option<String>, bool, bool) = db.query_row(
            &format!("SELECT CASE WHEN i.id IS NOT NULL AND i.revoked_at IS NULL
                THEN json_extract(c.latest,'$.stall_rules_revision') END,
                f.at,f.rules,unixepoch(c.received_at)>=unixepoch()-90,
                {edit_scope} AND coalesce(json_extract(c.latest,'$.stall_rules_edit'),0)
              FROM sroster_character c LEFT JOIN sroster_installation i ON i.id=c.installation_id
              LEFT JOIN stall_rule_frames f ON f.character=c.id AND f.installation=i.id AND i.revoked_at IS NULL
                AND f.account IS c.account_id AND f.revision=json_extract(c.latest,'$.stall_rules_revision')
              WHERE c.id=?2 AND {VISIBLE}", edit_scope=permissions::write_scope(&[permissions::ECONOMY])), params![viewer, id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
        )?;
        let editable = fresh && edit && raw.is_some();
        if selection && !editable {
            return Err(ApiError(StatusCode::CONFLICT, "Stall rule selection requires a current editable catalog."));
        }
        let Some(raw) = raw else {
            let status = if revision.is_some() { "waiting" } else { "unavailable" };
            return Ok(Json(json!({"status":status,"at":null,"revision":revision,"fresh":false,
                "editable":false,"categories":[],"total":0,"rows":[],"previous_offset":null,"next_offset":null})));
        };
        let mut rows = decode(&raw)?;
        let categories: BTreeSet<_> = rows.iter().map(Rule::category).collect();
        rows.retain(|row| row.matches(&term, filter.category));
        match filter.sort.unwrap_or_default() {
            Sort::Id => (),
            Sort::Name => rows.sort_by_cached_key(|row| {
                let caption = row.name.as_deref().or(row.code.as_deref());
                (caption.is_none(), caption.unwrap_or_default().to_lowercase(), row.id)
            }),
            Sort::StallPrice => rows.sort_by_cached_key(|row| (row.stall_price.as_deref().and_then(price), row.id)),
            Sort::ConsignmentPrice => rows.sort_by_cached_key(|row| (row.consignment_price.as_deref().and_then(price), row.id)),
            Sort::Quantity => rows.sort_unstable_by_key(|row| (row.quantity, row.id)),
        }
        if filter.descending == Some(true) { rows.reverse(); }
        if selection {
            let rows = if let Some((first, last)) = range {
                let start = rows.iter().position(|row| row.id == first && row.selectable());
                let end = rows.iter().position(|row| row.id == last && row.selectable());
                let Some((start, end)) = start.zip(end) else {
                    return Err(ApiError(StatusCode::CONFLICT, "The selected item range is no longer available."));
                };
                &rows[start.min(end)..=start.max(end)]
            } else { &rows };
            let rows: Vec<_> = rows.iter().filter(|row| row.selectable()).collect();
            return Ok(Json(json!({"revision":revision,"rows":rows})));
        }
        let total = rows.len();
        let previous_offset = (offset > 0).then_some(offset.saturating_sub(PAGE_SIZE));
        let next_offset = (offset + PAGE_SIZE < total).then_some(offset + PAGE_SIZE);
        let rows: Vec<_> = rows.into_iter().skip(offset).take(PAGE_SIZE).collect();
        Ok(Json(json!({"status":"ready","at":at,"revision":revision,"fresh":fresh,"editable":editable,
            "categories":categories,"total":total,"rows":rows,"previous_offset":previous_offset,"next_offset":next_offset})))
    }).await
}

#[cfg(test)]
mod tests;
