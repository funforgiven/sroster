use std::collections::BTreeMap;

use axum::{Json, extract::State, http::{HeaderMap, StatusCode}};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{MAX_QUESTS, Quest};
use crate::{
    db::{ApiError, App, Result},
    profile_settings::training::{LocalScript, valid_local_scripts},
    telemetry::{ReportTarget, hex_revision, installation_hash, label, profile_name},
};

pub(crate) const EDIT_ACTION: &str = "edit_quest_rules";

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Rule {
    pub(super) id: u32,
    pub(super) code: String,
    pub(super) enabled: Option<bool>,
    pub(super) return_scroll: Option<bool>,
    pub(super) has_script: Option<bool>,
}

#[derive(Deserialize)]
pub struct Frame {
    #[serde(flatten)]
    target: ReportTarget,
    revision: String,
    rows: Vec<Rule>,
    script_catalog: Option<ScriptCatalog>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ScriptCatalog {
    pub(super) profile: String,
    pub(super) choices: Vec<LocalScript>,
}

pub async fn ingest(State(app): State<App>, headers: HeaderMap, Json(frame): Json<Frame>) -> Result<StatusCode> {
    let hash = installation_hash(&headers)?;
    if !hex_revision(&frame.revision) || frame.rows.len() > MAX_QUESTS
        || !frame.rows.windows(2).all(|pair| pair[0].id < pair[1].id)
        || !frame.rows.iter().all(|row| label(&row.code, 120))
        || frame.script_catalog.as_ref().is_some_and(|catalog| {
            !profile_name(&catalog.profile) || !valid_local_scripts(&catalog.choices)
        })
    {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid quest rules."));
    }
    let character = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (character, installation, account) = frame.target.resolve(&tx, &hash)?;
        let (expected, profile, editable): (Option<String>, Option<String>, bool) = tx.query_row(
            "SELECT json_extract(latest,'$.quest_rules_revision'),json_extract(latest,'$.profile'),
                coalesce(json_extract(latest,'$.quest_rules_edit'),0) FROM sroster_character WHERE id=?1",
            [character], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )?;
        if expected.as_deref() != Some(frame.revision.as_str()) || frame.script_catalog.as_ref().is_some_and(|catalog| {
            !editable || profile.as_deref() != Some(catalog.profile.as_str())
        }) {
            return Err(ApiError(StatusCode::CONFLICT, "Quest rules revision changed."));
        }
        let rows = serde_json::to_string(&frame.rows)
            .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "Invalid quest rules."))?;
        let scripts = frame.script_catalog.map(|catalog| serde_json::json!(catalog).to_string());
        let changed = tx.execute("INSERT INTO quest_rule_frames(character,installation,account,at,revision,rules,script_catalog)
            VALUES(?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(character) DO UPDATE SET installation=excluded.installation,
            account=excluded.account,at=excluded.at,revision=excluded.revision,rules=excluded.rules,script_catalog=excluded.script_catalog
            WHERE quest_rule_frames.installation!=excluded.installation OR quest_rule_frames.account IS NOT excluded.account
                OR quest_rule_frames.revision!=excluded.revision OR quest_rule_frames.rules=excluded.rules",
            params![character, installation, account, frame.target.at, frame.revision, rows, scripts])?;
        if changed == 0 {
            return Err(ApiError(StatusCode::CONFLICT, "Quest rules revision already describes different rows."));
        }
        tx.commit()?;
        Ok(character)
    }).await?;
    let _ = app.view_changes.send(crate::live::Change::QuestCatalog(character));
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
enum Flag { Enabled, ReturnScroll }

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct QuestKey { id: u32, code: String }

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum ScriptEdit { Clear, Local { id: String } }

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Edit {
    profile: String,
    catalog_revision: String,
    expected_revision: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    quests: Vec<QuestKey>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    quest_ids: Vec<u32>,
    #[serde(default)]
    changes: BTreeMap<Flag, bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    script: Option<ScriptEdit>,
}

impl Edit {
    pub(crate) fn parse(value: Value) -> Result<Self> {
        let invalid = || ApiError(StatusCode::BAD_REQUEST, "Invalid quest settings, selection or revision.");
        if value.get("quests").is_some() == value.get("quest_ids").is_some() {
            return Err(invalid());
        }
        let mut edit: Self = serde_json::from_value(value).map_err(|_| invalid())?;
        edit.quests.sort_unstable_by_key(|quest| quest.id);
        edit.quest_ids.sort_unstable();
        if !profile_name(&edit.profile) || !hex_revision(&edit.expected_revision) || !hex_revision(&edit.catalog_revision)
            || (edit.quests.is_empty() && edit.quest_ids.is_empty())
            || edit.quests.len() > 100 || edit.quest_ids.len() > MAX_QUESTS
            || (edit.changes.is_empty() && edit.script.is_none())
            || matches!(&edit.script, Some(ScriptEdit::Local { id }) if !hex_revision(id))
            || edit.quests.windows(2).any(|pair| pair[0].id == pair[1].id)
            || edit.quest_ids.windows(2).any(|pair| pair[0] == pair[1])
            || !edit.quests.iter().all(|quest| label(&quest.code, 120))
        {
            return Err(invalid());
        }
        Ok(edit)
    }

    pub(crate) fn matches(&self, report: &Value) -> bool {
        report["quest_rules_edit"] == true
            && (self.quest_ids.is_empty() || report["quest_rules_bulk"] == true)
            && report["quest_rules_revision"].as_str() == Some(self.expected_revision.as_str())
            && report["quest_catalog_revision"].as_str() == Some(self.catalog_revision.as_str())
            && report["profile"].as_str() == Some(self.profile.as_str())
    }
}

pub(super) fn decode(raw: &str) -> Result<Vec<Rule>> {
    serde_json::from_str(raw).map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Quest rules unavailable."))
}

pub(crate) fn matches_saved_edit(db: &Connection, character: i64, parameters: &Value) -> Result<bool> {
    let mut edit = Edit::parse(parameters.clone())?;
    let data: Option<(String, String, Option<String>)> = db.query_row("SELECT r.rules,q.quests,r.script_catalog FROM sroster_character c
        JOIN quest_rule_frames r ON r.character=c.id AND r.installation=c.installation_id AND r.account IS c.account_id
        JOIN quest_catalog_frames q ON q.character=c.id AND q.installation=c.installation_id AND q.account IS c.account_id
        WHERE c.id=?1 AND r.revision=?2 AND q.revision=?3", params![character, edit.expected_revision, edit.catalog_revision],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?))).optional()?;
    let Some((rules, quests, scripts)) = data else { return Ok(false) };
    if let Some(script) = &edit.script {
        let Some(catalog) = scripts.as_deref().map(decode_scripts).transpose()? else { return Ok(false) };
        if catalog.profile != edit.profile
            || matches!(script, ScriptEdit::Local { id } if !catalog.choices.iter().any(|choice| &choice.id == id))
        {
            return Ok(false);
        }
    }
    let rows = decode(&rules)?;
    let quests: Vec<Quest> = serde_json::from_str(&quests)
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Quest catalog unavailable."))?;
    let catalog: BTreeMap<_, _> = quests.iter().map(|quest| (quest.id, quest.code.as_str())).collect();
    for id in edit.quest_ids {
        let Some(code) = catalog.get(&id) else { return Ok(false) };
        edit.quests.push(QuestKey { id, code: (*code).to_owned() });
    }
    let mut different = false;
    for quest in edit.quests {
        if catalog.get(&quest.id).copied() != Some(quest.code.as_str()) { return Ok(false) }
        let Ok(index) = rows.binary_search_by_key(&quest.id, |row| row.id) else { return Ok(false) };
        let row = &rows[index];
        if row.code != quest.code { return Ok(false) }
        for (flag, value) in &edit.changes {
            let previous = match flag { Flag::Enabled => row.enabled, Flag::ReturnScroll => row.return_scroll };
            let Some(previous) = previous else { return Ok(false) };
            different |= previous != *value;
        }
        if let Some(script) = &edit.script {
            let Some(assigned) = row.has_script else { return Ok(false) };
            different |= assigned || matches!(script, ScriptEdit::Local { .. });
        }
    }
    Ok(different)
}

pub(super) fn decode_scripts(raw: &str) -> Result<ScriptCatalog> {
    serde_json::from_str(raw).map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Quest script choices unavailable."))
}
