use std::collections::{BTreeMap, HashSet};

use axum::{Json, extract::{Path, Query, State}, http::{HeaderMap, StatusCode}};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    auth,
    db::{ApiError, App, Result},
    roster::{GAME_DISCONNECTED_AT, ONLINE_SECONDS, VISIBLE},
    sharing::permissions,
    telemetry::{ReportTarget, hex_revision, installation_hash, label},
};

pub(crate) mod rules;
const MAX_QUESTS: usize = 8192;
const TRSRO_LOCALE: i64 = 56;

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
    let character = app.db(move |db| {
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
        Ok(character)
    }).await?;
    let _ = app.view_changes.send(crate::live::Change::QuestCatalog(character));
    Ok(StatusCode::NO_CONTENT)
}

struct Catalog {
    revision: Option<String>,
    at: Option<i64>,
    quests: Option<String>,
    rules_revision: Option<String>,
    rules: Option<String>,
    fresh: bool,
    edit_profile: Option<String>,
    bulk_selection: bool,
    script_catalog: Option<String>,
    game_locale: Option<i64>,
}

impl Catalog {
    fn status(&self) -> &'static str {
        if self.at.is_some() { "ready" }
        else if self.revision.is_some() { "waiting" }
        else { "unavailable" }
    }

    fn script_version(&self) -> Option<String> {
        self.script_catalog.as_deref().map(auth::digest)
    }

    fn search_locale(&self) -> Option<&'static str> {
        (self.game_locale == Some(TRSRO_LOCALE)).then_some("tr")
    }
}

fn current_catalog(db: &Connection, viewer: i64, character: i64, include_rows: bool) -> Result<Catalog> {
    let (quests, rules) = if include_rows { ("f.quests", "r.rules") } else { ("NULL", "NULL") };
    let edit_scope = permissions::write_scope(&[permissions::ECONOMY]);
    Ok(db.query_row(&format!("SELECT CASE WHEN i.id IS NOT NULL THEN c.latest->>'quest_catalog_revision' END,
            f.at,{quests},r.revision,{rules},
            f.at IS NOT NULL AND unixepoch(c.received_at)>=unixepoch()-{ONLINE_SECONDS} AND {GAME_DISCONNECTED_AT} IS NULL,
            CASE WHEN {edit_scope} AND c.latest->>'quest_rules_edit'=1 THEN c.latest->>'profile' END,
            coalesce(c.latest->>'quest_rules_bulk',0),
            CASE WHEN r.script_catalog->>'profile'=c.latest->>'profile' THEN r.script_catalog END,
            c.latest->>'game_locale'
        FROM sroster_character c
        LEFT JOIN sroster_installation i ON i.id=c.installation_id AND i.revoked_at IS NULL
        LEFT JOIN quest_catalog_frames f ON f.character=c.id AND f.installation=i.id AND f.account IS c.account_id
            AND f.revision=c.latest->>'quest_catalog_revision'
        LEFT JOIN quest_rule_frames r ON r.character=f.character AND r.installation=i.id AND r.account IS c.account_id
            AND r.revision=c.latest->>'quest_rules_revision'
        WHERE c.id=?2 AND {VISIBLE}"), params![viewer, character], |row| {
        let fresh: bool = row.get(5)?;
        let rules_revision: Option<String> = row.get(3)?;
        let edit_profile: Option<String> = row.get(6)?;
        let edit_profile = edit_profile.filter(|_| fresh && rules_revision.is_some());
        let bulk_selection = edit_profile.is_some() && row.get::<_, bool>(7)?;
        let script_catalog = if edit_profile.is_some() { row.get(8)? } else { None };
        Ok(Catalog { revision: row.get(0)?, at: row.get(1)?, quests: row.get(2)?, rules_revision, rules: row.get(4)?,
            fresh, edit_profile, bulk_selection, script_catalog, game_locale: row.get(9)? })
    })?)
}

pub(crate) fn marker(db: &Connection, viewer: i64, character: i64) -> Result<Value> {
    let catalog = current_catalog(db, viewer, character, false)?;
    Ok(json!({"status":catalog.status(),"revision":catalog.revision,"fresh":catalog.fresh,
        "rules_revision":catalog.rules_revision,"edit_profile":catalog.edit_profile,"bulk_selection":catalog.bulk_selection,
        "script_version":catalog.script_version(),"search_locale":catalog.search_locale()}))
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

fn lower_label(label: &str, turkish: bool) -> String {
    if turkish && label.contains(['I', 'İ']) {
        // Preserve the two Turkish case pairs, including a decomposed capital dotted I.
        label.replace("I\u{0307}", "i").replace('I', "ı").replace('İ', "i").to_lowercase()
    } else {
        label.to_lowercase()
    }
}

fn matches(quest: &Quest, term: &str, label_term: &str, turkish: bool) -> bool {
    term.is_empty() || lower_label(&quest.name, turkish).contains(label_term)
        || quest.code.to_lowercase().contains(term) || quest.id.to_string().contains(term)
        || quest.npcs.iter().chain(&quest.monsters).any(|target| {
            target.code.to_lowercase().contains(term)
                || target.name.as_deref().is_some_and(|name| lower_label(name, turkish).contains(label_term))
        })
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
    let term = term.to_owned();
    let measurements = app.live_measurements.clone();
    app.db(move |db| {
        let tx = db.transaction()?;
        let catalog = current_catalog(&tx, viewer, id, true)?;
        let Some(raw) = catalog.quests.as_deref() else {
            return Ok(Json(json!({"status":catalog.status(),"at":null,"fresh":false,"revision":catalog.revision,
                "total":0,"rows":[],"next_offset":null,"rules_revision":null,"edit_profile":null,
                "script_choices":null,"script_version":null,"bulk_selection":false,"search_locale":catalog.search_locale()})));
        };
        if selection && !catalog.bulk_selection {
            return Err(ApiError(StatusCode::CONFLICT, "Full quest selection is unavailable."));
        }
        let script_choices = catalog.script_catalog.as_deref().map(rules::decode_scripts).transpose()?.map(|scripts| scripts.choices);
        let mut quests: Vec<Quest> = serde_json::from_str(raw)
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Quest catalog unavailable."))?;
        let native_rules: BTreeMap<_, _> = catalog.rules.as_deref().map(rules::decode).transpose()?.unwrap_or_default()
            .into_iter().map(|row| (row.id, row)).collect();
        let rule_for = |quest: &Quest| native_rules.get(&quest.id).filter(|row| row.code == quest.code);
        if filter.active == Some(true) {
            let active = crate::activity::active_quests(&tx, &measurements, id)?.unwrap_or_default();
            let active: HashSet<_> = active.iter().filter_map(|quest| {
                Some((quest.id.get(), quest.code.as_deref()?))
            }).collect();
            quests.retain(|quest| active.contains(&(quest.id, quest.code.as_str())));
        }
        let turkish = catalog.search_locale().is_some();
        let label_term = lower_label(&term, turkish);
        let term = term.to_lowercase();
        quests.retain(|quest| {
            filter.quest_id.is_none_or(|id| quest.id == id) && matches(quest, &term, &label_term, turkish)
        });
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
        Ok(Json(json!({"status":catalog.status(),"at":catalog.at,"fresh":catalog.fresh,"revision":catalog.revision,"total":total,
            "rows":rows,"next_offset":next_offset,"rules_revision":catalog.rules_revision,"edit_profile":catalog.edit_profile,
            "script_choices":script_choices,"script_version":catalog.script_version(),"bulk_selection":catalog.bulk_selection,
            "search_locale":catalog.search_locale()})))
    }).await
}

#[cfg(test)]
mod tests;
