use crate::{
    auth,
    db::{ApiError, App, Result},
    roster::VISIBLE,
    telemetry::{ReportTarget, installation_hash, label},
};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) mod live;
mod counts;

const PUBLISHED_KINDS: &[&str] = &[
    "carried",
    "equipment",
    "job_pouch",
    "pickup_pet",
    "transport",
    "storage",
    "guild",
];
const JOB_EQUIPMENT: &str = "job_equipment";
pub(crate) const JOB_SLOT: u16 = 8;
const AVATAR: &str = "avatar";
const AVATAR_SLOTS: u16 = 5;
pub(crate) const BAG_START: u16 = 13;
pub(crate) const BAG_SLOT_LIMIT: u16 = 256;

pub(crate) fn is_kind(kind: &str) -> bool {
    matches!(kind, JOB_EQUIPMENT | AVATAR) || PUBLISHED_KINDS.contains(&kind)
}

#[derive(Serialize, Deserialize)]
struct Slot {
    slot: u16,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    model: Option<std::num::NonZeroU32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    quantity: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    plus: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    durability: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    avatar_kind: Option<String>,
    #[serde(default, deserialize_with = "crate::items::Facts::deserialize", skip_serializing_if = "Option::is_none")]
    facts: Option<crate::items::Facts>,
    #[serde(default, skip_serializing)]
    roll_source: Value,
    #[serde(flatten)]
    instance: crate::items::EquipmentInstance,
}

#[derive(Serialize, Deserialize)]
struct Container {
    #[serde(skip_serializing_if = "Option::is_none")]
    gold: Option<u64>,
    #[serde(default, deserialize_with = "tracked_bank_gold", skip_serializing_if = "Option::is_none")]
    bank_gold: Option<Option<u64>>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    observed: bool,
    #[serde(default, skip_serializing)]
    job_slot_observed: bool,
    size: u16,
    items: Vec<Slot>,
}

// An omitted field belongs to a legacy snapshot. A present null clears the balance.
fn tracked_bank_gold<'de, D: serde::Deserializer<'de>>(input: D) -> std::result::Result<Option<Option<u64>>, D::Error> {
    Option::<u64>::deserialize(input).map(Some)
}

impl Container {
    fn valid(&self, kind: &str) -> bool {
        let mut slots = BTreeSet::new();
        (kind == "guild" || (self.gold.is_none() && !self.observed))
            && (self.bank_gold.is_none() || (kind == "storage" && self.size > 0))
            && (!self.job_slot_observed || (kind == "equipment" && self.size == 13
                && self.items.iter().all(|item| item.slot != JOB_SLOT || item.model.is_some())))
            && (kind != AVATAR || (self.size == AVATAR_SLOTS
                && self.items.iter().all(|item| item.model.is_some()
                    && item.quantity == Some(1) && item.plus.is_none_or(|plus| plus <= 255)
                    && item.durability.is_none())))
            && self.gold.is_none_or(|g| g <= 9_007_199_254_740_991)
            && self.bank_gold.flatten().is_none_or(|g| g <= 9_007_199_254_740_991)
            && self.size <= 2048
            && self.items.len() <= usize::from(self.size)
            && self.items.iter().all(|item| {
                item.slot < self.size && slots.insert(item.slot) && label(&item.name, 120)
            })
    }

    fn take_job_equipment(&mut self) -> Option<Self> {
        if !self.job_slot_observed {
            return None;
        }
        let items = self.items.iter().position(|item| item.slot == JOB_SLOT)
            .map(|index| self.items.remove(index)).into_iter().collect();
        Some(Self {
            gold: None,
            bank_gold: None,
            observed: false,
            job_slot_observed: false,
            size: JOB_SLOT + 1,
            items,
        })
    }

    fn contents(mut self, kind: &str, publish_rolls: bool) -> String {
        for item in &mut self.items {
            if kind == AVATAR {
                let family = item.roll_source["family"].as_u64();
                let kind_family = match item.avatar_kind.as_deref() {
                    Some("hat" | "dress" | "attachment" | "flag") => Some(13),
                    Some("spirit") => Some(14),
                    _ => {
                        item.avatar_kind = None;
                        None
                    }
                };
                if !matches!(family, Some(13 | 14)) || kind_family.is_some_and(|kind| Some(kind) != family) {
                    item.roll_source = Value::Null;
                }
            } else {
                item.avatar_kind = None;
            }
            item.instance = if publish_rolls && item.model.is_some() && item.quantity == Some(1)
                && item.plus.is_some_and(|plus| plus <= 255)
            {
                crate::items::EquipmentInstance::reported(&item.roll_source)
            } else {
                Default::default()
            };
            if item.model.is_none() {
                item.facts = None;
                item.code = None;
            } else if item.code.as_ref().is_some_and(|code| !code.is_ascii() || !label(code, 120)) {
                item.code = None;
            }
        }
        self.items.sort_by_key(|item| item.slot);
        json!(self).to_string()
    }
}

fn store(db: &Connection, scope: (i64, i64, Option<i64>), kind: &str, at: i64, contents: Option<&str>) -> Result<bool> {
    let (character, installation, account) = scope;
    let changed = db.execute(
        "INSERT INTO inventory_containers(character,kind,installation,account,at,contents,changed_at)
         VALUES (?1,?2,?3,?4,?5,?6,?5) ON CONFLICT(character,kind) DO UPDATE SET
           installation=excluded.installation,account=excluded.account,at=excluded.at,contents=excluded.contents,
           changed_at=CASE WHEN inventory_containers.installation=excluded.installation
             AND inventory_containers.account IS excluded.account AND inventory_containers.contents IS excluded.contents
             THEN coalesce(inventory_containers.changed_at,inventory_containers.at) ELSE excluded.at END
         WHERE inventory_containers.at<excluded.at",
        params![character,kind,installation,account,at,contents],
    )?;
    Ok(changed == 1)
}

pub(crate) fn record_avatar(
    db: &Connection,
    scope: (i64, i64, Option<i64>),
    report: &crate::telemetry::Report,
    session: Option<&str>,
    same_run: bool,
) -> Result<()> {
    let frame = report.measurements.get(AVATAR).filter(|_| scope.2.is_some() && session.is_some());
    if !same_run {
        db.execute("DELETE FROM inventory_containers WHERE character=?1 AND kind=?2", params![scope.0, AVATAR])?;
    }
    if let Some(frame) = frame {
        let avatar = Container::deserialize(frame).ok().filter(|container| container.valid(AVATAR));
        store_avatar(db, scope, report.at, avatar)?;
    } else if same_run {
        db.execute("DELETE FROM inventory_containers WHERE character=?1 AND kind=?2 AND at<=?3",
            params![scope.0, AVATAR, report.at])?;
    }
    Ok(())
}

fn store_avatar(db: &Connection, scope: (i64, i64, Option<i64>), at: i64, avatar: Option<Container>) -> Result<bool> {
    let contents = avatar.map(|container| container.contents(AVATAR, true));
    store(db, scope, AVATAR, at, contents.as_deref())
}

pub(crate) fn reset_session_containers(db: &Connection, character: i64) -> Result<()> {
    db.execute("DELETE FROM inventory_containers WHERE character=?1 AND kind IN ('pickup_pet','job_pouch','transport','storage','guild')",
        [character])?;
    Ok(())
}

#[derive(Deserialize)]
pub struct Report {
    #[serde(flatten)]
    target: ReportTarget,
    containers: BTreeMap<String, Option<Container>>,
    storage_observation: Option<StorageObservation>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StorageObservation {
    at: i64,
    game_session: String,
    guild: Option<String>,
}

pub async fn ingest(
    State(app): State<App>,
    headers: HeaderMap,
    Json(report): Json<Report>,
) -> Result<StatusCode> {
    let hash = installation_hash(&headers)?;
    if report.containers.is_empty()
        || !report.containers.iter().all(|(kind, value)| {
            PUBLISHED_KINDS.contains(&kind.as_str()) && value.as_ref().is_none_or(|c| c.valid(kind))
        })
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Invalid container snapshot.",
        ));
    }
    if report.storage_observation.as_ref().is_some_and(|observation| {
        observation.at < report.target.at
            || observation.at.abs_diff(chrono::Utc::now().timestamp()) > crate::telemetry::REPORT_CLOCK_SKEW as u64
            || !crate::social::valid_session(&observation.game_session)
            || observation.guild.as_deref().is_some_and(|guild| !label(guild, 120))
            || report.containers.keys().any(|kind| !matches!(kind.as_str(), "storage" | "guild"))
            || report.containers.contains_key("guild") != observation.guild.is_some()
    }) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid live storage observation."));
    }
    let (character, changed, storage_changed, guild_changed) = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (character, installation, account) = report.target.resolve(&tx, &hash)?;
        let at = if let Some(observation) = report.storage_observation {
            if observation.at == report.target.at && !tx.prepare(
                "SELECT 1 FROM sroster_character WHERE id=?1 AND latest->>'continuous_snapshot'=1"
            )?.exists([character])? {
                return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid live storage observation."));
            }
            if !tx.prepare("SELECT 1 FROM social_frames WHERE character=?1 AND installation=?2 AND account IS ?3
                  AND session=?4 AND game_disconnected_at IS NULL AND (?5 IS NULL OR guild IS ?5)")?
                .exists(params![character, installation, account, observation.game_session, observation.guild])?
            {
                return Err(ApiError(StatusCode::CONFLICT, "The storage observation does not match the current game login."));
            }
            observation.at
        } else {
            report.target.at
        };
        let mut containers = report.containers;
        let roll_kind = |kind: &str| matches!(kind, "equipment" | "pickup_pet" | "storage" | "guild");
        let has_roll_scope = account.is_some() && containers.iter().any(|(kind, value)| roll_kind(kind) && value.is_some())
            && tx.prepare("SELECT 1 FROM social_frames WHERE character=?1 AND installation=?2 AND account=?3")?
                .exists(params![character, installation, account])?;
        let has_guild_scope = has_roll_scope && containers.get("guild").is_some_and(Option::is_some)
            && tx.prepare("SELECT 1 FROM sroster_character WHERE id=?1 AND json_extract(latest,'$.guild') IS NOT NULL")?
                .exists([character])?;
        if let Some(equipment) = containers.get_mut("equipment") {
            // Both views advance together, including when an older publisher
            // takes over and can only send the original equipment snapshot.
            let job = equipment.as_mut().and_then(Container::take_job_equipment);
            containers.insert(JOB_EQUIPMENT.to_owned(), job);
        }
        let mut changed = false;
        let mut storage_changed = false;
        let mut guild_changed = false;
        for (kind, container) in containers {
            let observed_guild = kind == "guild" && container.as_ref().is_some_and(|c| c.observed || !c.items.is_empty() || c.gold.is_some_and(|g| g>0));
            let publish_rolls = has_roll_scope && roll_kind(&kind) && (kind != "guild" || has_guild_scope);
            let contents = container.map(|container| container.contents(&kind, publish_rolls));
            let accepted = store(&tx, (character, installation, account), &kind, at, contents.as_deref())?;
            changed |= accepted;
            storage_changed |= accepted && kind == "storage";
            guild_changed |= accepted && kind == "guild";
            if accepted && observed_guild {
                tx.execute(
                    "INSERT INTO guild_store_observations(character,installation,account,guild,at,changed_at,contents)
                     SELECT id,installation_id,account_id,json_extract(latest,'$.guild'),?2,?2,json_remove(?3,'$.observed')
                     FROM sroster_character WHERE id=?1 AND json_extract(latest,'$.guild') IS NOT NULL
                     ON CONFLICT(character) DO UPDATE SET at=excluded.at,contents=excluded.contents,
                       changed_at=CASE WHEN guild_store_observations.contents=excluded.contents
                         THEN guild_store_observations.changed_at ELSE excluded.at END",
                    params![character,at,contents],
                )?;
            }
        }
        tx.commit()?;
        Ok((character, changed, storage_changed, guild_changed))
    }).await?;
    if changed {
        let _ = app.view_changes.send(crate::live::Change::Containers(character));
    }
    if storage_changed {
        let _ = app.view_changes.send(crate::live::Change::PersonalStorage(character));
    }
    if guild_changed {
        let _ = app.view_changes.send(crate::live::Change::GuildStorage(character));
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct Selection {
    #[serde(default)]
    carried_and_worn: bool,
    #[serde(default)]
    include_counts: bool,
}

pub async fn list(
    State(app): State<App>,
    Path(id): Path<i64>,
    headers: HeaderMap,
    Query(selection): Query<Selection>,
) -> Result<Json<Value>> {
    let user = auth::user(&app, &headers).await?;
    app.db(move |db| {
        let tx=db.transaction()?;
        snapshot(&tx, user.id, id, selection.carried_and_worn, selection.include_counts).map(Json)
    }).await
}

pub(crate) fn snapshot(tx: &Connection, viewer: i64, id: i64, carried_and_worn: bool, include_counts: bool) -> Result<Value> {
        let sql=format!("SELECT c.installation_id,c.account_id,c.reported_at FROM sroster_character c WHERE c.id=?2 AND {VISIBLE}");
        let (installation,account,report_at):(i64,Option<i64>,i64)=tx.query_row(&sql,params![viewer,id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
        let mut query=tx.prepare("SELECT kind,at,contents,coalesce(changed_at,at),live,CASE WHEN live THEN ?5 END AS report_at,
            1 AS has_container,NULL AS legacy_items
            FROM inventory_display_containers WHERE character=?1 AND installation=?2 AND account IS ?3
                AND kind!='carried' AND (NOT ?4 OR kind IN ('equipment','job_equipment','avatar'))
            UNION ALL
            SELECT 'carried',at,contents,changed_at,live,report_at,has_container,
                CASE WHEN NOT has_container THEN items END
            FROM current_carried_inventory WHERE character=?1 AND (has_container OR ?6 AND items IS NOT NULL) ORDER BY kind")?;
        let mut results=BTreeMap::new();
        let mut counts=BTreeMap::new();
        let mut rows=query.query(params![id,installation,account,carried_and_worn,report_at,include_counts])?;
        while let Some(row)=rows.next()? {
            let kind:String=row.get(0)?;
            let anchor: Option<i64> = row.get(5)?;
            if !row.get::<_, bool>(6)? {
                let raw: String = row.get(7)?;
                let items = serde_json::from_str::<Vec<Slot>>(&raw).ok();
                counts.insert(kind, json!({"report_at":anchor,"groups":items.as_deref().map(counts::summarize)}));
                continue;
            }
            let raw:Option<String>=row.get(2)?;
            let contents:Option<Container>=raw.map(|v|serde_json::from_str(&v)).transpose()
                .map_err(|_|ApiError(StatusCode::INTERNAL_SERVER_ERROR,"Container data unavailable."))?;
            if include_counts {
                counts.insert(kind.clone(), json!({"report_at":anchor,
                    "groups":contents.as_ref().map(|data| counts::summarize(&data.items))}));
            }
            let mut projected = json!({"at":row.get::<_,i64>(1)?,"changed_at":row.get::<_,i64>(3)?,"contents":contents});
            if row.get::<_, bool>(4)? {
                projected["live"] = json!(true);
            }
            if let Some(report_at) = anchor {
                projected["report_at"] = json!(report_at);
            }
            results.insert(kind, projected);
        }
        let mut response = json!({"containers":results});
        if include_counts {
            response["counts"] = json!(counts);
        }
        Ok(response)
}

#[cfg(test)]
mod tests;
