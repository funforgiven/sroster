use axum::{Json, extract::{Path, State}, http::{HeaderMap, StatusCode}};
use rusqlite::params;
use serde_json::{Value, json};

use crate::{auth, db::{ApiError, App, Result}, roster::{ONLINE_SECONDS, VISIBLE}};

use super::{Rule, decode};

fn matching_rule<'a>(item: &Value, rules: &'a [Rule]) -> Option<&'a Rule> {
    let model = u32::try_from(item["model"].as_u64()?).ok()?;
    let code = item["code"].as_str()?;
    let index = rules.binary_search_by_key(&model, |row| row.id).ok()?;
    let rule = &rules[index];
    (rule.code.as_deref() == Some(code)).then_some(rule)
}

pub async fn get(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    app.db(move |db| {
        let (latest, at, fresh, rules_at, raw_rules): (Option<String>, i64, bool, Option<i64>, Option<String>) = db.query_row(
            &format!("SELECT CASE WHEN i.id IS NOT NULL AND i.revoked_at IS NULL THEN c.latest END,
                c.reported_at,unixepoch(c.received_at)>=unixepoch()-{ONLINE_SECONDS}, f.at,f.rules
              FROM sroster_character c LEFT JOIN sroster_installation i ON i.id=c.installation_id
              LEFT JOIN stall_rule_frames f ON f.character=c.id AND f.installation=i.id AND i.revoked_at IS NULL
                AND f.account IS c.account_id AND f.revision=json_extract(c.latest,'$.stall_rules_revision')
              WHERE c.id=?2 AND {VISIBLE}"), params![viewer, id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
        )?;
        let latest: Value = match latest {
            Some(raw) => serde_json::from_str(&raw)
                .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Saved stall inventory unavailable."))?,
            None => Value::Null,
        };
        let rules_status = if rules_at.is_some() { "ready" }
            else if latest["stall_rules_revision"].is_string() { "waiting" }
            else { "unavailable" };
        let bag = latest["inventory"].as_array();
        let rows = if let Some(items) = bag {
            let rules = raw_rules.as_deref().map(decode).transpose()?.unwrap_or_default();
            Some(items.iter().map(|item| {
                let rule = matching_rule(item, &rules).map(|rule| json!({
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
        Ok(Json(json!({
            "status":if bag.is_some() { "ready" } else { "unavailable" },
            "at":bag.map(|_| at),"fresh":bag.is_some() && fresh,"profile":latest["profile"].as_str(),
            "item_settings":{"stall":map_state("items"),"consignment":map_state("consignment")},
            "rules_status":rules_status,"rules_at":rules_at,"rows":rows,
        })))
    }).await
}
