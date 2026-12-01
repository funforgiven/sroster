use std::collections::{BTreeMap, HashSet};

use axum::{Json, extract::{Path, Query, State}, http::{HeaderMap, StatusCode}};
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    auth,
    db::{ApiError, App, Result},
    roster::VISIBLE,
    sharing::permissions,
    telemetry::{ReportTarget, hex_revision, installation_hash, label},
};

pub(crate) mod rules;
const MAX_QUESTS: usize = 8192;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Target {
    code: String,
    name: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Quest {
    id: u32,
    code: String,
    name: String,
    level: Option<u8>,
    npcs: Vec<Target>,
    monsters: Vec<Target>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    notice: Option<String>,
}

#[derive(Deserialize)]
pub struct Frame {
    #[serde(flatten)]
    target: ReportTarget,
    revision: String,
    quests: Vec<Quest>,
}

fn valid_targets(targets: &[Target], limit: usize) -> bool {
    let mut codes = HashSet::new();
    targets.len() <= limit && targets.iter().all(|row| {
        label(&row.code, 120) && codes.insert(&row.code)
            && row.name.as_deref().is_none_or(|name| label(name, 120))
    })
}

pub async fn ingest(State(app): State<App>, headers: HeaderMap, Json(frame): Json<Frame>) -> Result<StatusCode> {
    let hash = installation_hash(&headers)?;
    let mut ids = HashSet::new();
    if !hex_revision(&frame.revision) || frame.quests.len() > MAX_QUESTS || !frame.quests.iter().all(|quest| {
        ids.insert(quest.id) && label(&quest.code, 120) && label(&quest.name, 200)
            && valid_targets(&quest.npcs, 16) && valid_targets(&quest.monsters, 32)
            && quest.notice.as_deref().is_none_or(|notice| {
                !notice.trim().is_empty() && notice.chars().count() <= 4096
                    && !notice.chars().any(|ch| ch.is_control() && ch != '\n')
            })
    }) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid quest catalog."));
    }
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (character, installation, account) = frame.target.resolve(&tx, &hash)?;
        let revision: Option<String> = tx.query_row(
            "SELECT json_extract(latest,'$.quest_catalog_revision') FROM sroster_character WHERE id=?1",
            [character], |row| row.get(0),
        )?;
        if revision.as_deref() != Some(frame.revision.as_str()) {
            return Err(ApiError(StatusCode::CONFLICT, "Quest catalog revision changed."));
        }
        let quests = json!(frame.quests).to_string();
        let previous: Option<String> = tx.query_row(
            "SELECT quests FROM quest_catalog_frames
             WHERE character=?1 AND installation=?2 AND account IS ?3 AND revision=?4",
            params![character, installation, account, frame.revision], |row| row.get(0),
        ).optional()?;
        if previous.as_ref().is_some_and(|previous| previous != &quests) {
            return Err(ApiError(StatusCode::CONFLICT, "Quest catalog revision already describes a different catalog."));
        }
        tx.execute("INSERT INTO quest_catalog_frames(character,installation,account,at,revision,quests)
            VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(character) DO UPDATE SET
            installation=excluded.installation,account=excluded.account,at=excluded.at,
            revision=excluded.revision,quests=excluded.quests",
            params![character, installation, account, frame.target.at, frame.revision, quests])?;
        tx.commit()?;
        Ok(())
    }).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Sort {
    #[default]
    Id,
    Name,
    Npc,
    Monster,
    Level,
    Enabled,
    ReturnScroll,
    Script,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Direction { Asc, Desc }

#[derive(Deserialize)]
pub struct Filter {
    q: Option<String>,
    sort: Option<Sort>,
    direction: Option<Direction>,
    active: Option<bool>,
    selection: Option<bool>,
    quest_id: Option<u32>,
    offset: Option<usize>,
    limit: Option<usize>,
}

fn targets_label(targets: &[Target]) -> String {
    targets.iter().map(|target| target.name.as_deref().unwrap_or(&target.code))
        .collect::<Vec<_>>().join(", ").to_lowercase()
}

fn matches(quest: &Quest, term: &str) -> bool {
    term.is_empty() || [quest.name.as_str(), quest.code.as_str()]
        .into_iter().chain(quest.npcs.iter().chain(&quest.monsters).flat_map(|target| {
            [Some(target.code.as_str()), target.name.as_deref()].into_iter().flatten()
        })).any(|name| name.to_lowercase().contains(term)) || quest.id.to_string().contains(term)
}

pub async fn get(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap, Query(filter): Query<Filter>) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    let term = filter.q.as_deref().unwrap_or_default().trim();
    let limit = filter.limit.unwrap_or(50);
    let offset = filter.offset.unwrap_or_default();
    let selection = filter.selection == Some(true);
    if term.chars().count() > 160 || term.chars().any(char::is_control) || !(1..=128).contains(&limit)
        || offset > MAX_QUESTS || (selection && filter.quest_id.is_some())
    {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid quest catalog filter."));
    }
    let term = term.to_lowercase();
    app.db(move |db| {
        let (expected, at, raw, active, fresh, rule_revision, native_rules, edit_profile, scripts, bulk): (
            Option<String>, Option<i64>, Option<String>, Option<String>, bool,
            Option<String>, Option<String>, Option<String>, Option<String>, bool,
        ) = db.query_row(
            &format!("SELECT CASE WHEN i.revoked_at IS NULL AND i.id IS NOT NULL
                 THEN json_extract(c.latest,'$.quest_catalog_revision') END,
                 f.at,f.quests,json_extract(a.observations,'$.quests'),unixepoch(c.received_at)>=unixepoch()-90,
                 r.revision,r.rules, CASE WHEN {edit_scope} AND json_extract(c.latest,'$.quest_rules_edit')=1
                     THEN json_extract(c.latest,'$.profile') END,r.script_catalog,
                 coalesce(json_extract(c.latest,'$.quest_rules_bulk'),0)
             FROM sroster_character c LEFT JOIN sroster_installation i ON i.id=c.installation_id
             LEFT JOIN quest_catalog_frames f ON f.character=c.id AND f.installation=i.id AND i.revoked_at IS NULL
                 AND f.account IS c.account_id AND f.revision=json_extract(c.latest,'$.quest_catalog_revision')
             LEFT JOIN activity_frames a ON a.character=c.id AND a.at=c.reported_at AND ?3
             LEFT JOIN quest_rule_frames r ON r.character=c.id AND r.installation=i.id AND i.revoked_at IS NULL
                 AND r.account IS c.account_id AND r.revision=json_extract(c.latest,'$.quest_rules_revision')
             WHERE c.id=?2 AND {VISIBLE}", edit_scope=permissions::write_scope(&[permissions::ECONOMY])),
            params![viewer, id, filter.active.unwrap_or(false)], |row| {
                Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?,row.get(4)?,
                    row.get(5)?,row.get(6)?,row.get(7)?,row.get(8)?,row.get(9)?))
            },
        )?;
        let Some(raw) = raw else {
            let status = if expected.is_some() { "waiting" } else { "unavailable" };
            return Ok(Json(json!({"status":status,"at":null,"fresh":false,"revision":expected,
                "total":0,"rows":[],"next_offset":null,"rules_revision":null,"edit_profile":null,
                "script_choices":null,"bulk_selection":false})));
        };
        let edit_profile = edit_profile.filter(|_| fresh && rule_revision.is_some());
        let bulk_selection = edit_profile.is_some() && bulk;
        if selection && !bulk_selection {
            return Err(ApiError(StatusCode::CONFLICT, "Full quest selection is unavailable."));
        }
        let script_choices = match (edit_profile.as_deref(), scripts.as_deref()) {
            (Some(profile), Some(raw)) => {
                let catalog = rules::decode_scripts(raw)?;
                (catalog.profile == profile).then_some(catalog.choices)
            }
            _ => None,
        };
        let mut quests: Vec<Quest> = serde_json::from_str(&raw)
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Quest catalog unavailable."))?;
        let native_rules: BTreeMap<_, _> = native_rules.as_deref().map(rules::decode).transpose()?.unwrap_or_default()
            .into_iter().map(|row| (row.id, row)).collect();
        let rule_for = |quest: &Quest| native_rules.get(&quest.id).filter(|row| row.code == quest.code);
        if filter.active == Some(true) {
            let active = active.as_deref().and_then(|raw| serde_json::from_str::<Vec<Value>>(raw).ok()).unwrap_or_default();
            let active: HashSet<_> = active.iter().filter_map(|quest| {
                Some((u32::try_from(quest["id"].as_u64()?).ok()?, quest["code"].as_str()?))
            }).collect();
            quests.retain(|quest| active.contains(&(quest.id, quest.code.as_str())));
        }
        quests.retain(|quest| filter.quest_id.is_none_or(|id| quest.id == id) && matches(quest, &term));
        if selection {
            quests.retain(|quest| rule_for(quest).is_some_and(|rule| {
                rule.enabled.is_some() || rule.return_scroll.is_some()
                    || (script_choices.is_some() && rule.has_script.is_some())
            }));
        }
        let descending = matches!(filter.direction, Some(Direction::Desc));
        match filter.sort.unwrap_or_default() {
            Sort::Id => quests.sort_unstable_by_key(|quest| quest.id),
            Sort::Level => quests.sort_unstable_by_key(|quest| (quest.level, quest.id)),
            Sort::Enabled => quests.sort_unstable_by_key(|quest| (rule_for(quest).and_then(|row| row.enabled), quest.id)),
            Sort::ReturnScroll => quests.sort_unstable_by_key(|quest| (rule_for(quest).and_then(|row| row.return_scroll), quest.id)),
            Sort::Script => quests.sort_unstable_by_key(|quest| (rule_for(quest).and_then(|row| row.has_script), quest.id)),
            mode => quests.sort_by_cached_key(|quest| (match mode {
                Sort::Npc => targets_label(&quest.npcs),
                Sort::Monster => targets_label(&quest.monsters),
                _ => quest.name.to_lowercase(),
            }, quest.id)),
        }
        if descending { quests.reverse(); }
        let total = quests.len();
        let (offset, limit) = if selection { (0, MAX_QUESTS) } else { (offset, limit) };
        let rows: Vec<_> = quests.into_iter().skip(offset).take(limit).map(|mut quest| {
            let automation = rule_for(&quest).map(|row| json!({
                "enabled": row.enabled, "return_scroll": row.return_scroll, "has_script": row.has_script,
            }));
            if filter.quest_id.is_none() { quest.notice = None; }
            let mut row = if selection { json!({"id":quest.id,"code":quest.code,"name":quest.name}) } else { json!(quest) };
            if let Some(automation) = automation { row["automation"] = automation; }
            row
        }).collect();
        let next_offset = (offset + rows.len() < total).then_some(offset + rows.len());
        Ok(Json(json!({"status":"ready","at":at,"fresh":fresh,"revision":expected,"total":total,
            "rows":rows,"next_offset":next_offset,"rules_revision":rule_revision,"edit_profile":edit_profile,
            "script_choices":script_choices,"bulk_selection":bulk_selection})))
    }).await
}

#[cfg(test)]
mod tests;
