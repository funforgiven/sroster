use std::cmp::Ordering;

use axum::{Json, extract::{Path, Query, State}, http::{HeaderMap, StatusCode}};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{auth, db::{ApiError, App, Result}, roster::{GAME_DISCONNECTED_AT, ONLINE_SECONDS, VISIBLE}, telemetry::label};

use super::{Rule, decode, price};

#[derive(Clone, Copy, Default, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
enum Sort {
    #[default]
    Slot,
    Name,
    Quantity,
    Stall,
    Consignment,
    StallPrice,
    ConsignmentPrice,
}

#[derive(Clone, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub struct Filter {
    q: Option<String>,
    #[serde(default)]
    sort: Sort,
    #[serde(default)]
    descending: bool,
}

impl Filter {
    fn term(&self) -> &str {
        self.q.as_deref().unwrap_or_default().trim()
    }

    pub(crate) fn valid(&self) -> bool {
        let term = self.term();
        term.is_empty() || label(term, 120)
    }
}

struct Row<'a> {
    item: &'a Value,
    rule: Option<&'a Rule>,
}

impl Row<'_> {
    fn slot(&self) -> Option<u64> {
        self.item["slot"].as_u64()
    }
}

fn sort_by<T: Ord>(rows: &mut [Row<'_>], descending: bool, key: impl Fn(&Row<'_>) -> Option<T>) {
    rows.sort_by(|left, right| {
        let order = match (key(left), key(right)) {
            (Some(a), Some(b)) => if descending { b.cmp(&a) } else { a.cmp(&b) },
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        };
        order.then_with(|| left.slot().cmp(&right.slot()))
    });
}

fn matching_rule<'a>(item: &Value, rules: &'a [Rule]) -> Option<&'a Rule> {
    let model = u32::try_from(item["model"].as_u64()?).ok()?;
    let code = item["code"].as_str()?;
    let index = rules.binary_search_by_key(&model, |row| row.id).ok()?;
    let rule = &rules[index];
    (rule.code.as_deref() == Some(code)).then_some(rule)
}

pub async fn get(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap,
    Query(filter): Query<Filter>,
) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    app.db(move |db| snapshot(db, viewer, id, &filter).map(Json)).await
}

pub(crate) fn snapshot(db: &Connection, viewer: i64, id: i64, filter: &Filter) -> Result<Value> {
    if !filter.valid() {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Use up to 120 characters for the stall inventory search."));
    }
    let term = filter.term().to_lowercase();
    let model = term.parse::<u64>().ok().filter(|model| model.to_string() == term);
    let (latest, bag, at, report_at, live, fresh, rules_at, raw_rules): (Option<String>, Option<String>, i64, i64, bool, bool, Option<i64>, Option<String>) = db.query_row(
        &format!("SELECT CASE WHEN i.id IS NOT NULL AND i.revoked_at IS NULL THEN c.latest END,
            CASE WHEN i.id IS NOT NULL AND i.revoked_at IS NULL THEN bag.items END,
            bag.at,bag.report_at,bag.live,
            unixepoch(c.received_at)>=unixepoch()-{ONLINE_SECONDS} AND {GAME_DISCONNECTED_AT} IS NULL,f.at,f.rules
          FROM sroster_character c LEFT JOIN sroster_installation i ON i.id=c.installation_id
          JOIN current_carried_inventory bag ON bag.character=c.id
          LEFT JOIN stall_rule_frames f ON f.character=c.id AND f.installation=i.id AND i.revoked_at IS NULL
            AND f.account IS c.account_id AND f.revision=json_extract(c.latest,'$.stall_rules_revision')
          WHERE c.id=?2 AND {VISIBLE}"), params![viewer, id],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?, row.get(6)?, row.get(7)?)),
    )?;
    let latest: Value = match latest {
        Some(raw) => serde_json::from_str(&raw)
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Saved stall inventory unavailable."))?,
        None => Value::Null,
    };
    let rules_status = if rules_at.is_some() { "ready" }
        else if latest["stall_rules_revision"].is_string() { "waiting" }
        else { "unavailable" };
    let bag = bag.as_deref().map(serde_json::from_str::<Value>).transpose()
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Saved stall inventory unavailable."))?;
    let bag = bag.as_ref().and_then(Value::as_array);
    let rows = if let Some(items) = bag {
        let rules = raw_rules.as_deref().map(decode).transpose()?.unwrap_or_default();
        let mut rows: Vec<_> = items.iter().filter(|item| {
            term.is_empty()
                || ["name", "code"].iter().any(|&key| item[key].as_str()
                    .is_some_and(|name| name.to_lowercase().contains(&term)))
                || model.is_some_and(|id| item["model"].as_u64() == Some(id))
        }).map(|item| Row { item, rule: matching_rule(item, &rules) }).collect();
        let descending = filter.descending;
        match filter.sort {
            Sort::Slot => sort_by(&mut rows, descending, |row| row.slot()),
            Sort::Name => sort_by(&mut rows, descending, |row| row.item["name"].as_str().map(str::to_lowercase)),
            Sort::Quantity => sort_by(&mut rows, descending, |row| row.item["quantity"].as_u64()),
            Sort::Stall => sort_by(&mut rows, descending, |row| row.rule.and_then(|rule| rule.stall)),
            Sort::Consignment => sort_by(&mut rows, descending, |row| row.rule.and_then(|rule| rule.consignment)),
            Sort::StallPrice => sort_by(&mut rows, descending, |row| row.rule.and_then(|rule| rule.stall_price.as_deref()).and_then(price)),
            Sort::ConsignmentPrice => sort_by(&mut rows, descending, |row| row.rule.and_then(|rule| rule.consignment_price.as_deref()).and_then(price)),
        }
        Some(rows.into_iter().map(|Row { item, rule }| {
            let rule = rule.map(|rule| json!({
                "id":rule.id,"stall":rule.stall,"stall_price":rule.stall_price,"consignment":rule.consignment,
                "consignment_price":rule.consignment_price,"quantity":rule.quantity,
            }));
            json!({"item":item,"filter_rule":rule})
        }).collect::<Vec<_>>())
    } else { None };
    let map_state = |key: &str| {
        if latest["stall_empty_item_maps"].as_array().is_some_and(|maps| maps.iter().any(|value| value == key)) {
            "empty"
        } else { "unavailable" }
    };
    Ok(json!({
        "status":if bag.is_some() { "ready" } else { "unavailable" },
        "at":bag.map(|_| at),"report_at":bag.map(|_| report_at),"live":bag.is_some() && live,
        "fresh":bag.is_some() && fresh,"profile":latest["profile"].as_str(),
        "item_settings":{"stall":map_state("items"),"consignment":map_state("consignment")},
        "rules_status":rules_status,"rules_at":rules_at,"total":bag.map(Vec::len),"rows":rows,
    }))
}
