use crate::{
    db::{ApiError, App, Result},
    live::Change,
    roster::{GAME_DISCONNECTED_AT, INSTALLATION_ACTIVE, ONLINE_SECONDS, VISIBLE},
    social::valid_session,
    telemetry::{ReportTarget, installation_hash},
};
use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, TransactionBehavior, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub(super) const CATEGORIES: [&str; 8] = ["experience", "gold", "walking", "skills", "town", "notifications", "plugins", "other"];
const MAX_BATCH: usize = 64;
const MAX_ROWS: i64 = 1000;
const MAX_AMOUNT: i64 = 9_007_199_254_740_991;
const RETRY_WINDOW: i64 = 600;
pub(crate) const CAPABILITY_HEADER: &str = "x-sroster-native-console";
pub(crate) const NAVIGATION_HEADER: &str = "x-sroster-console-navigation";
pub(crate) const SCRIPT_TELEPORT_HEADER: &str = "x-sroster-console-script-teleport";

pub(super) fn category_filter(input: Option<&str>, log_only: bool) -> Result<String> {
    let Some(input) = input else {
        let defaults: &[&str] = if log_only { &CATEGORIES } else { &[] };
        return Ok(json!(defaults).to_string());
    };
    if input.is_empty() {
        return Ok("[]".into());
    }
    let mut categories = BTreeSet::new();
    for category in input.split(',') {
        if !CATEGORIES.contains(&category) || !categories.insert(category) {
            return Err(super::invalid());
        }
    }
    Ok(json!(categories).to_string())
}

pub(super) fn availability(db: &Connection, viewer: i64, character: Option<i64>) -> Result<&'static str> {
    let (total, available, unknown): (i64, i64, i64) = db.query_row(&format!(
        "WITH reporters AS (
             SELECT CASE WHEN unixepoch(c.received_at)>=unixepoch()-{ONLINE_SECONDS}
                            AND {INSTALLATION_ACTIVE} AND {GAME_DISCONNECTED_AT} IS NULL
                         THEN json_type(c.latest,'$.native_log_available')
                         ELSE 'false' END AS state
             FROM sroster_character c
             WHERE {VISIBLE} AND ((?2 IS NULL AND unixepoch(c.received_at)>=unixepoch()-86400) OR c.id=?2)
         )
         SELECT count(*), count(*) FILTER (WHERE state='true'), count(*) FILTER (WHERE state IS NULL)
         FROM reporters"
    ), params![viewer, character], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
    Ok(match (available, unknown) {
        (0, 0) => "unavailable",
        (0, _) => "unconfirmed",
        (count, _) if count == total => "available",
        _ => "partial",
    })
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Line {
    GoldPickup { amount: i64 },
    GoldDeposit { amount: i64 },
    Walk { x: i32, y: i32 },
    MovementObstacle {},
    ScriptTeleport {},
    ExperienceGain { amount: i64, sp: i64 },
    CharacterLevelUp {},
    MasteryLevelUp { amount: u8, label: Option<String> },
    SkillLevelUp { label: Option<String> },
    ReturnToTownPlugin { label: Option<String> },
    ReturnToTownNative {},
    TownLoaded {},
    BlacksmithEnter {},
    RepairItem { label: Option<String> },
    StorageEnter {},
    StoreItem { label: Option<String> },
    PluginLoaded { label: Option<String>, version: String, python_version: String },
    PluginConnected { label: Option<String> },
}

#[derive(Default)]
struct Fields {
    category: &'static str,
    kind: &'static str,
    amount: Option<i64>,
    x: Option<i32>,
    y: Option<i32>,
    label: Option<String>,
    sp: Option<i64>,
    version: Option<String>,
    python_version: Option<String>,
}

impl Fields {
    fn new(category: &'static str, kind: &'static str) -> Self {
        Self { category, kind, ..Self::default() }
    }
}

fn native_name(label: Option<&str>) -> bool {
    label.is_none_or(|name| crate::telemetry::label(name, 120))
}

fn plugin_name(label: Option<&str>) -> bool {
    label.is_none_or(|name| {
        let bytes = name.as_bytes();
        bytes.len() <= 64 && bytes.first().is_some_and(u8::is_ascii_alphabetic)
            && bytes.last().is_some_and(u8::is_ascii_alphanumeric)
            && bytes.iter().all(|b| b.is_ascii_alphanumeric() || b" ._-".contains(b))
    })
}

fn dotted_version(value: &str) -> bool {
    let mut parts = value.split('.');
    (2..=4).contains(&parts.clone().count()) && parts.all(|part| {
        (1..=5).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_digit())
    })
}

impl Line {
    fn fields(self) -> Option<Fields> {
        Some(match self {
            Self::GoldPickup { amount } if (1..=MAX_AMOUNT).contains(&amount) =>
                Fields { amount: Some(amount), ..Fields::new("gold", "gold_pickup") },
            Self::GoldDeposit { amount } if (1..=MAX_AMOUNT).contains(&amount) =>
                Fields { amount: Some(amount), ..Fields::new("gold", "gold_deposit") },
            Self::Walk { x, y } if x.unsigned_abs() <= 1_000_000 && y.unsigned_abs() <= 1_000_000 =>
                Fields { x: Some(x), y: Some(y), ..Fields::new("walking", "walk") },
            Self::MovementObstacle {} => Fields::new("walking", "movement_obstacle"),
            Self::ScriptTeleport {} => Fields::new("walking", "script_teleport"),
            Self::ExperienceGain { amount, sp } if (0..=MAX_AMOUNT).contains(&amount) && (0..=MAX_AMOUNT).contains(&sp) =>
                Fields { amount: Some(amount), sp: Some(sp), ..Fields::new("experience", "experience_gain") },
            Self::CharacterLevelUp {} => Fields::new("experience", "character_level_up"),
            Self::MasteryLevelUp { amount, label } if amount > 0 && native_name(label.as_deref()) =>
                Fields { amount: Some(i64::from(amount)), label, ..Fields::new("skills", "mastery_level_up") },
            Self::SkillLevelUp { label } if native_name(label.as_deref()) =>
                Fields { label, ..Fields::new("skills", "skill_level_up") },
            Self::ReturnToTownPlugin { label } if label.as_deref().is_none_or(|reason| matches!(reason,
                "party_return" | "party_repair" | "party_supplies" | "party_inventory" | "party_regroup" |
                "party_upgrade" | "party_quest")) => Fields { label, ..Fields::new("town", "return_to_town_plugin") },
            Self::ReturnToTownNative {} => Fields::new("town", "return_to_town_native"),
            Self::TownLoaded {} => Fields::new("other", "town_loaded"),
            Self::BlacksmithEnter {} => Fields::new("other", "blacksmith_enter"),
            Self::RepairItem { label } if native_name(label.as_deref()) =>
                Fields { label, ..Fields::new("other", "repair_item") },
            Self::StorageEnter {} => Fields::new("other", "storage_enter"),
            Self::StoreItem { label } if native_name(label.as_deref()) =>
                Fields { label, ..Fields::new("other", "store_item") },
            Self::PluginLoaded { label, version, python_version }
                if plugin_name(label.as_deref()) && dotted_version(&version) && dotted_version(&python_version) =>
                Fields { label, version: Some(version), python_version: Some(python_version), ..Fields::new("plugins", "plugin_loaded") },
            Self::PluginConnected { label } if plugin_name(label.as_deref()) =>
                Fields { label, ..Fields::new("plugins", "plugin_connected") },
            _ => return None,
        })
    }
}

pub(crate) fn record(db: &Connection, character: i64, owner: i64, installation: i64,
    account: Option<i64>, at: i64, input: Option<&Value>) -> Result<()> {
    let Some(lines) = input.and_then(Value::as_array).filter(|lines| (1..=MAX_BATCH).contains(&lines.len())) else {
        return Ok(());
    };
    // The telemetry batch is optional. Reject the log portion if any line is unknown or malformed.
    let Some(lines) = lines.iter().map(|line| serde_json::from_value::<Line>(line.clone()).ok()?.fields())
        .collect::<Option<Vec<_>>>() else {
        return Ok(());
    };
    store(db, character, owner, installation, account, at, lines)
}

fn store(db: &Connection, character: i64, owner: i64, installation: i64, account: Option<i64>, at: i64,
    lines: Vec<Fields>) -> Result<()> {
    let mut insert = db.prepare_cached("INSERT INTO native_console_log(
        character,owner,installation,account,at,category,kind,amount,x,y,label,sp,version,python_version)
        VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)")?;
    for line in lines {
        let reason = match line.kind {
            "return_to_town_plugin" => Some(line.label.as_deref().unwrap_or("plugin")),
            "return_to_town_native" => Some("native"),
            _ => None,
        };
        if let Some(reason) = reason {
            crate::roster::returns::save(db, character, owner, installation, account, at, reason, None)?;
        }
        insert.execute(params![character, owner, installation, account, at, line.category, line.kind,
            line.amount, line.x, line.y, line.label, line.sp, line.version, line.python_version])?;
    }
    db.execute("DELETE FROM native_console_log WHERE character=?1 AND id < (
        SELECT id FROM native_console_log WHERE character=?1 ORDER BY id DESC LIMIT 1 OFFSET ?2)",
        params![character, MAX_ROWS - 1])?;
    Ok(())
}

#[derive(Deserialize)]
pub struct Upload {
    #[serde(flatten)]
    target: ReportTarget,
    game_session: String,
    batch_id: String,
    entries: Vec<Line>,
}

pub async fn ingest(State(app): State<App>, headers: HeaderMap, Json(upload): Json<Upload>) -> Result<StatusCode> {
    let hash = installation_hash(&headers)?;
    let invalid = || ApiError(StatusCode::BAD_REQUEST, "Invalid native Console batch.");
    if !valid_session(&upload.game_session) || !valid_session(&upload.batch_id)
        || !(1..=MAX_BATCH).contains(&upload.entries.len())
    {
        return Err(invalid());
    }
    let lines = upload.entries.into_iter().map(Line::fields).collect::<Option<Vec<_>>>().ok_or_else(invalid)?;
    let accepted = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (character, installation, account) = upload.target.resolve(&tx, &hash)?;
        if !tx.prepare("SELECT 1 FROM social_frames WHERE character=?1 AND installation=?2
            AND account IS ?3 AND session=?4")?.exists(params![character, installation, account, upload.game_session])?
        {
            return Err(ApiError(StatusCode::CONFLICT, "Console batch does not match the accepted game session."));
        }
        let received = chrono::Utc::now().timestamp();
        let accepted = tx.execute("INSERT INTO native_console_batches(character,batch_id,at) VALUES(?1,?2,?3)
            ON CONFLICT(character,batch_id) DO NOTHING", params![character, upload.batch_id, received])?;
        if accepted != 0 {
            let owner = tx.query_row("SELECT owner_id FROM sroster_character WHERE id=?1", [character], |row| row.get(0))?;
            let observed = received.max(upload.target.at);
            store(&tx, character, owner, installation, account, observed, lines)?;
        }
        tx.commit()?;
        Ok((accepted != 0).then_some(character))
    }).await?;
    if let Some(character) = accepted {
        let _ = app.view_changes.send(Change::ConsoleLog(character));
    }
    Ok(StatusCode::NO_CONTENT)
}

pub(crate) fn prune(db: &Connection, now: i64) -> Result<()> {
    db.execute("DELETE FROM native_console_log WHERE at<?1-86400", [now])?;
    db.execute("DELETE FROM native_console_batches WHERE at<?1", [now - RETRY_WINDOW])?;
    Ok(())
}
