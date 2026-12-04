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
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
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
    renew_sequence: Option<i64>,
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
        if let Some(previous) = self.renew_sequence {
            return valid_session(&self.game_session) && previous > 0 && self.sequence > previous
                && self.observed_at.is_some() && self.carried.is_none() && self.equipment.is_none()
                && self.containers.is_empty() && self.job_goods.is_empty();
        }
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

const SEND_CONTENTS: ApiError = ApiError(StatusCode::CONFLICT, "Send the current inventory contents.");

fn renew(
    db: &Connection, scope: (i64, i64, Option<i64>), hash: &str, upload: &Upload,
    previous: i64, observed: i64, now: i64,
) -> Result<()> {
    let (character, installation, account) = scope;
    let receipt = db.query_row(
        "SELECT r.frame_sequence,r.sequence,r.renewed_from,r.observed_at,r.avatar_at
         FROM live_inventory_leases r
         WHERE r.character=?1 AND r.report_at=?2 AND r.credential_digest=?3
           AND (r.sequence=?4 OR (r.sequence=?5 AND r.renewed_from=?4))
           AND r.parts=(SELECT count(*) FROM live_inventory_frames f
             WHERE f.character=r.character AND f.report_at=r.report_at AND f.sequence=r.frame_sequence
               AND f.installation=?6 AND f.account IS ?7 AND f.game_session=?8
               AND coalesce(r.renewed_at,f.at)>?9)",
        params![character, upload.target.at, hash, previous, upload.sequence, installation, account,
            upload.game_session, now-FRESH_SECONDS],
        |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?,row.get::<_, Option<i64>>(2)?,
            row.get::<_, i64>(3)?,row.get::<_, Option<i64>>(4)?)),
    ).optional()?.ok_or(SEND_CONTENTS)?;
    let (base, sequence, renewed_from, last_observation, avatar_at) = receipt;
    if sequence == upload.sequence && renewed_from == Some(previous) && observed == last_observation {
        // Replaying a lost acknowledgement must never extend the original lease.
        return Ok(());
    }
    if sequence != previous || observed <= last_observation {
        return Err(SEND_CONTENTS);
    }
    if let Some(prior) = avatar_at {
        // Avatar is a durable observation and can also be replaced outside this stream.
        if db.execute("UPDATE inventory_containers SET at=?1
            WHERE character=?2 AND kind='avatar' AND installation=?3 AND account IS ?4 AND at=?5",
            params![observed, character, installation, account, prior])? != 1
        {
            return Err(SEND_CONTENTS);
        }
    }
    db.execute("UPDATE live_inventory_leases SET sequence=?1,renewed_from=?2,renewed_at=?3,observed_at=?4,
            avatar_at=CASE WHEN avatar_at IS NOT NULL THEN ?4 END
        WHERE character=?5 AND report_at=?6 AND frame_sequence=?7",
        params![upload.sequence,previous,now,observed,character,upload.target.at,base])?;
    Ok(())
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
        let at = chrono::Utc::now().timestamp();
        let observed_at = upload.observed_at.filter(|observed| {
            (0..=ONLINE_SECONDS).contains(&observed.saturating_sub(upload.target.at))
                && observed.abs_diff(at) <= REPORT_CLOCK_SKEW as u64
        });
        if let Some(previous) = upload.renew_sequence {
            renew(&tx, (character, installation, account), &hash, &upload, previous, observed_at.ok_or(SEND_CONTENTS)?, at)?;
            tx.commit()?;
            return Ok((character, false, false));
        }
        // Content rows retain their original sequence across renewals. A delayed
        // full upload must not overwrite a more recently acknowledged renewal.
        if tx.prepare("SELECT 1 FROM live_inventory_leases WHERE character=?1 AND report_at=?2
            AND renewed_from IS NOT NULL AND sequence>=?3 AND credential_digest=?4")?
            .exists(params![character,upload.target.at,upload.sequence,hash])?
        {
            return Ok((character, false, false));
        }
        let mut complete = upload.carried.is_some();
        let mut containers = upload.containers;
        if let Some((carried, mut equipment)) = upload.carried.take().zip(upload.equipment.take()) {
            containers.insert("job_equipment".into(), equipment.take_job_equipment());
            containers.insert("carried".into(), Some(carried));
            containers.insert("equipment".into(), Some(equipment));
        }
        let mut changed = false;
        let mut avatar_at = None;
        if let Some(avatar) = containers.remove(AVATAR) {
            let at = observed_at.filter(|at| *at > upload.target.at)
                .ok_or(ApiError(StatusCode::BAD_REQUEST, "Invalid avatar observation time."))?;
            if account.is_none() {
                return Err(ApiError(StatusCode::CONFLICT, "Avatar inventory requires a linked game account."));
            }
            changed = store_avatar(&tx, (character, installation, account), at, avatar)?;
            complete &= changed;
            avatar_at = Some(at);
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
        let parts = containers.len() as i64;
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
            complete &= accepted;
            changed |= accepted;
            goods_changed |= accepted && previous != units;
        }
        drop(previous_units);
        drop(write);
        if complete && let Some(observed) = observed_at {
            tx.execute("INSERT INTO live_inventory_leases(character,report_at,frame_sequence,credential_digest,
                parts,sequence,observed_at,avatar_at) VALUES(?1,?2,?3,?4,?5,?3,?6,?7)",
                params![character,upload.target.at,upload.sequence,hash,parts,observed,avatar_at])?;
        }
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
