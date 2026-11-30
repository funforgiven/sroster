use std::collections::BTreeMap;

use axum::{Json, extract::State, http::{HeaderMap, StatusCode}};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::Quest;
use crate::{db::{ApiError, App, Result}, telemetry::{ReportTarget, hex_revision, installation_hash, label, profile_name}};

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
}

pub async fn ingest(State(app): State<App>, headers: HeaderMap, Json(frame): Json<Frame>) -> Result<StatusCode> {
    let hash = installation_hash(&headers)?;
    if !hex_revision(&frame.revision) || frame.rows.len() > 8192
        || !frame.rows.windows(2).all(|pair| pair[0].id < pair[1].id)
        || !frame.rows.iter().all(|row| label(&row.code, 120))
    {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid quest rules."));
    }
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (character, installation, account) = frame.target.resolve(&tx, &hash)?;
        let expected: Option<String> = tx.query_row(
            "SELECT json_extract(latest,'$.quest_rules_revision') FROM sroster_character WHERE id=?1",
            [character], |row| row.get(0),
        )?;
        if expected.as_deref() != Some(frame.revision.as_str()) {
            return Err(ApiError(StatusCode::CONFLICT, "Quest rules revision changed."));
        }
        let rows = serde_json::to_string(&frame.rows)
            .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "Invalid quest rules."))?;
        let changed = tx.execute("INSERT INTO quest_rule_frames(character,installation,account,at,revision,rules)
            VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(character) DO UPDATE SET installation=excluded.installation,
            account=excluded.account,at=excluded.at,revision=excluded.revision,rules=excluded.rules
            WHERE quest_rule_frames.installation!=excluded.installation OR quest_rule_frames.account IS NOT excluded.account
                OR quest_rule_frames.revision!=excluded.revision OR quest_rule_frames.rules=excluded.rules",
            params![character, installation, account, frame.target.at, frame.revision, rows])?;
        if changed == 0 {
            return Err(ApiError(StatusCode::CONFLICT, "Quest rules revision already describes different rows."));
        }
        tx.commit()?;
        Ok(())
    }).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
enum Flag { Enabled, ReturnScroll }

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct QuestKey { id: u32, code: String }

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Edit {
    profile: String,
    catalog_revision: String,
    expected_revision: String,
    quests: Vec<QuestKey>,
    changes: BTreeMap<Flag, bool>,
}

impl Edit {
    pub(crate) fn parse(value: Value) -> Result<Self> {
        let invalid = || ApiError(StatusCode::BAD_REQUEST, "Invalid quest settings, selection or revision.");
        let mut edit: Self = serde_json::from_value(value).map_err(|_| invalid())?;
        edit.quests.sort_unstable_by_key(|quest| quest.id);
        if !profile_name(&edit.profile) || !hex_revision(&edit.expected_revision) || !hex_revision(&edit.catalog_revision)
            || edit.quests.is_empty() || edit.quests.len() > 100 || edit.changes.is_empty()
            || edit.quests.windows(2).any(|pair| pair[0].id == pair[1].id)
            || !edit.quests.iter().all(|quest| label(&quest.code, 120))
        {
            return Err(invalid());
        }
        Ok(edit)
    }

    pub(crate) fn matches(&self, report: &Value) -> bool {
        report["quest_rules_edit"] == true
            && report["quest_rules_revision"].as_str() == Some(self.expected_revision.as_str())
            && report["quest_catalog_revision"].as_str() == Some(self.catalog_revision.as_str())
            && report["profile"].as_str() == Some(self.profile.as_str())
    }
}

pub(super) fn decode(raw: &str) -> Result<Vec<Rule>> {
    serde_json::from_str(raw).map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Quest rules unavailable."))
}

pub(crate) fn matches_saved_edit(db: &Connection, character: i64, parameters: &Value) -> Result<bool> {
    let edit = Edit::parse(parameters.clone())?;
    let data: Option<(String, String)> = db.query_row("SELECT r.rules,q.quests FROM sroster_character c
        JOIN quest_rule_frames r ON r.character=c.id AND r.installation=c.installation_id AND r.account IS c.account_id
        JOIN quest_catalog_frames q ON q.character=c.id AND q.installation=c.installation_id AND q.account IS c.account_id
        WHERE c.id=?1 AND r.revision=?2 AND q.revision=?3", params![character, edit.expected_revision, edit.catalog_revision],
        |row| Ok((row.get(0)?, row.get(1)?))).optional()?;
    let Some((rules, quests)) = data else { return Ok(false) };
    let rows = decode(&rules)?;
    let quests: Vec<Quest> = serde_json::from_str(&quests)
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Quest catalog unavailable."))?;
    let catalog: BTreeMap<_, _> = quests.iter().map(|quest| (quest.id, quest.code.as_str())).collect();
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
    }
    Ok(different)
}
