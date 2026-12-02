use super::{BAG_SLOT_LIMIT, BAG_START, Container};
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
use rusqlite::{TransactionBehavior, params};
use serde::Deserialize;

pub(crate) const FRESH_SECONDS: i64 = 6;

#[derive(Deserialize)]
pub struct Upload {
    #[serde(flatten)]
    target: ReportTarget,
    game_session: String,
    sequence: i64,
    observed_at: Option<i64>,
    carried: Container,
    equipment: Container,
}

pub async fn ingest(
    State(app): State<App>,
    headers: HeaderMap,
    Json(mut upload): Json<Upload>,
) -> Result<StatusCode> {
    let hash = installation_hash(&headers)?;
    if !valid_session(&upload.game_session) || upload.sequence <= 0
        || !(BAG_START..=BAG_SLOT_LIMIT).contains(&upload.carried.size)
        || !upload.carried.valid("carried") || upload.carried.items.iter().any(|item| item.slot < BAG_START)
        || upload.equipment.size != BAG_START || !upload.equipment.valid("equipment")
    {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid live inventory."));
    }
    let (character, changed) = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (character, installation, account) = upload.target.resolve(&tx, &hash)?;
        if !tx.prepare(&format!("SELECT 1 FROM social_frames s JOIN sroster_character c ON c.id=s.character
            WHERE s.character=?1 AND s.installation=?2 AND s.account IS ?3 AND s.session=?4
                AND unixepoch(c.received_at)>=unixepoch()-{ONLINE_SECONDS}"))?
            .exists(params![character, installation, account, upload.game_session])?
        {
            return Err(ApiError(StatusCode::CONFLICT, "Inventory does not match the accepted game session."));
        }
        let job_equipment = upload.equipment.take_job_equipment();
        let at = chrono::Utc::now().timestamp();
        let observed_at = upload.observed_at.filter(|observed| {
            (0..=ONLINE_SECONDS).contains(&observed.saturating_sub(upload.target.at))
                && observed.abs_diff(at) <= REPORT_CLOCK_SKEW as u64
        });
        let mut write = tx.prepare(
            "INSERT INTO live_inventory_frames(character,kind,installation,account,game_session,report_at,sequence,at,changed_at,observed_at,contents)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?8,?9,?10)
             ON CONFLICT(character,kind) DO UPDATE SET installation=excluded.installation,account=excluded.account,
                game_session=excluded.game_session,report_at=excluded.report_at,sequence=excluded.sequence,
                at=excluded.at,observed_at=excluded.observed_at,changed_at=CASE
                    WHEN live_inventory_frames.installation=excluded.installation AND live_inventory_frames.account IS excluded.account
                    AND live_inventory_frames.game_session=excluded.game_session AND live_inventory_frames.contents IS excluded.contents
                    THEN live_inventory_frames.changed_at ELSE excluded.at END,contents=excluded.contents
             WHERE live_inventory_frames.report_at<excluded.report_at
                OR (live_inventory_frames.report_at=excluded.report_at AND live_inventory_frames.sequence<excluded.sequence)",
        )?;
        let mut changed = false;
        for (kind, contents) in [
            ("carried", Some(upload.carried)), ("equipment", Some(upload.equipment)), ("job_equipment", job_equipment),
        ] {
            changed |= write.execute(params![character, kind, installation, account, upload.game_session,
                upload.target.at, upload.sequence, at, observed_at, contents.map(|container| {
                    container.contents(kind, account.is_some() && matches!(kind, "carried" | "equipment"))
                })])? != 0;
        }
        drop(write);
        tx.commit()?;
        Ok((character, changed))
    }).await?;
    if changed {
        let _ = app.view_changes.send(crate::live::Change::Containers(character));
    }
    Ok(StatusCode::NO_CONTENT)
}
