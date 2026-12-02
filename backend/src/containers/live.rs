use super::{AVATAR, BAG_SLOT_LIMIT, BAG_START, Container, store_avatar};
use crate::{
    db::{ApiError, App, Result},
    roster::ONLINE_SECONDS,
    social::valid_session,
    telemetry::{REPORT_CLOCK_SKEW, ReportTarget, installation_hash},
};
use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
};
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use serde::Deserialize;
use std::collections::BTreeMap;

pub(crate) const FRESH_SECONDS: i64 = 6;
pub(crate) const AUXILIARY_KINDS: &[&str] = &["pickup_pet", "job_pouch", "transport"];
const JOB_GOODS_SOURCES: [(&str, &str); 2] = [("pouch_units", "job_pouch"), ("transport_units", "transport")];
const MAX_JOB_UNITS: u64 = 9_007_199_254_740_991;

#[derive(Deserialize)]
pub struct Upload {
    #[serde(flatten)]
    target: ReportTarget,
    game_session: String,
    sequence: i64,
    observed_at: Option<i64>,
    carried: Option<Container>,
    equipment: Option<Container>,
    #[serde(default)]
    containers: BTreeMap<String, Option<Container>>,
    #[serde(default)]
    job_goods: BTreeMap<String, Option<u64>>,
}

impl Upload {
    fn valid(&self) -> bool {
        let gear = match (&self.carried, &self.equipment) {
            (Some(carried), Some(equipment)) => (BAG_START..=BAG_SLOT_LIMIT).contains(&carried.size)
                && carried.valid("carried") && carried.items.iter().all(|item| item.slot >= BAG_START)
                && equipment.size == BAG_START && equipment.valid("equipment"),
            (None, None) => !self.containers.is_empty(),
            _ => false,
        };
        gear && valid_session(&self.game_session) && self.sequence > 0
            && self.containers.iter().all(|(kind, container)| (kind.as_str() == AVATAR || AUXILIARY_KINDS.contains(&kind.as_str()))
                && container.as_ref().is_none_or(|value| value.valid(kind) && value.size != 0))
            && self.job_goods.iter().all(|(field, units)| {
                units.is_none_or(|n| n <= MAX_JOB_UNITS) && JOB_GOODS_SOURCES.iter()
                    .any(|(name, kind)| field.as_str() == *name && self.containers.contains_key(*kind))
            })
    }
}

pub async fn ingest(
    State(app): State<App>,
    headers: HeaderMap,
    Json(mut upload): Json<Upload>,
) -> Result<StatusCode> {
    let hash = installation_hash(&headers)?;
    if !upload.valid() {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid live inventory."));
    }
    let (character, changed, goods_changed) = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (character, installation, account) = upload.target.resolve(&tx, &hash)?;
        if !tx.prepare(&format!("SELECT 1 FROM social_frames s JOIN sroster_character c ON c.id=s.character
            WHERE s.character=?1 AND s.installation=?2 AND s.account IS ?3 AND s.session=?4
                AND s.game_disconnected_at IS NULL
                AND unixepoch(c.received_at)>=unixepoch()-{ONLINE_SECONDS}"))?
            .exists(params![character, installation, account, upload.game_session])?
        {
            return Err(ApiError(StatusCode::CONFLICT, "Inventory does not match the accepted game session."));
        }
        let mut containers = upload.containers;
        if let Some((carried, mut equipment)) = upload.carried.take().zip(upload.equipment.take()) {
            containers.insert("job_equipment".into(), equipment.take_job_equipment());
            containers.insert("carried".into(), Some(carried));
            containers.insert("equipment".into(), Some(equipment));
        }
        let at = chrono::Utc::now().timestamp();
        let observed_at = upload.observed_at.filter(|observed| {
            (0..=ONLINE_SECONDS).contains(&observed.saturating_sub(upload.target.at))
                && observed.abs_diff(at) <= REPORT_CLOCK_SKEW as u64
        });
        let mut changed = false;
        if let Some(avatar) = containers.remove(AVATAR) {
            let at = observed_at.filter(|at| *at > upload.target.at)
                .ok_or(ApiError(StatusCode::BAD_REQUEST, "Invalid avatar observation time."))?;
            if account.is_none() {
                return Err(ApiError(StatusCode::CONFLICT, "Avatar inventory requires a linked game account."));
            }
            changed = store_avatar(&tx, (character, installation, account), at, avatar)?;
        }
        let mut write = tx.prepare(
            "INSERT INTO live_inventory_frames(character,kind,installation,account,game_session,report_at,sequence,at,changed_at,observed_at,contents,job_units)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?8,?9,?10,?11)
             ON CONFLICT(character,kind) DO UPDATE SET installation=excluded.installation,account=excluded.account,
                game_session=excluded.game_session,report_at=excluded.report_at,sequence=excluded.sequence,
                at=excluded.at,observed_at=excluded.observed_at,changed_at=CASE
                    WHEN live_inventory_frames.installation=excluded.installation AND live_inventory_frames.account IS excluded.account
                    AND live_inventory_frames.game_session=excluded.game_session AND live_inventory_frames.contents IS excluded.contents
                    THEN live_inventory_frames.changed_at ELSE excluded.at END,
                contents=excluded.contents,job_units=excluded.job_units
             WHERE live_inventory_frames.report_at<excluded.report_at
                OR (live_inventory_frames.report_at=excluded.report_at AND live_inventory_frames.sequence<excluded.sequence)",
        )?;
        let mut previous_units = tx.prepare("SELECT job_units FROM current_live_inventory WHERE character=?1 AND kind=?2")?;
        let mut goods_changed = false;
        for (kind, contents) in containers {
            let publish_rolls = account.is_some() && matches!(kind.as_str(), "carried" | "equipment" | "pickup_pet");
            let contents = contents.map(|container| container.contents(&kind, publish_rolls));
            let mut units = None;
            let mut previous = None;
            if let Some((name, _)) = JOB_GOODS_SOURCES.iter().find(|(_, source)| kind.as_str() == *source) {
                // SQL NULL omits a measurement and the JSON literal null reports an unavailable read.
                units = upload.job_goods.get(*name).map(|units| match units {
                    Some(n) => n.to_string(),
                    None => "null".to_owned(),
                });
                previous = previous_units.query_row(params![character, kind], |row| row.get::<_, Option<String>>(0))
                    .optional()?.flatten();
            }
            let accepted = write.execute(params![character, kind, installation, account, upload.game_session,
                upload.target.at, upload.sequence, at, observed_at, contents, units])? != 0;
            changed |= accepted;
            goods_changed |= accepted && previous != units;
        }
        drop(previous_units);
        drop(write);
        tx.commit()?;
        Ok((character, changed, goods_changed))
    }).await?;
    if changed {
        let _ = app.view_changes.send(crate::live::Change::Containers(character));
    }
    if goods_changed {
        app.notify();
    }
    Ok(StatusCode::NO_CONTENT)
}
