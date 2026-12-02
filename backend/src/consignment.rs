use crate::{
    auth,
    db::{ApiError, App, Result},
    live::Change,
    roster::VISIBLE,
    social::valid_session,
    telemetry::{REPORT_CLOCK_SKEW, Report, ReportTarget, installation_hash, label},
};
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, TransactionBehavior, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashSet;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Frame {
    game_session: String,
    observed_at: i64,
    items: Vec<Listing>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Listing {
    id: u32,
    model: u32,
    name: Option<String>,
    quantity: Option<u32>,
    price: Option<String>,
    state: u8,
    expires_at: Option<u32>,
}

impl Listing {
    fn view(&self) -> Value {
        let state = match self.state {
            0 => "listed",
            1 => "sold",
            2 => "expired",
            255 => "removed",
            _ => "unknown",
        };
        json!({"id":self.id,"model":self.model,"name":self.name,"quantity":self.quantity,
            "price":self.price,"state":state,"native_state":self.state,"expires_at":self.expires_at})
    }
}

impl Frame {
    fn valid(&self, latest_at: i64) -> bool {
        let mut ids = HashSet::new();
        (1..=latest_at).contains(&self.observed_at) && self.items.len() <= 255
            && self.items.iter().all(|item| {
                ids.insert(item.id) && item.model != 0 && item.expires_at != Some(0)
                    && item.name.as_deref().is_none_or(|name| label(name, 120))
                    && item.price.as_deref().is_none_or(|price| {
                        price.parse::<u64>().is_ok_and(|amount| amount.to_string() == price)
                    })
            })
    }
}

struct Scope<'a> {
    character: i64,
    installation: i64,
    account: i64,
    session: &'a str,
    report_at: i64,
}

fn save(db: &Connection, scope: Scope<'_>, revision: u32, frame: Option<Frame>) -> Result<bool> {
    let has_list = frame.is_some();
    let (at, items) = if let Some(mut frame) = frame {
        frame.items.sort_by_key(|item| item.id);
        (frame.observed_at, frame.items.iter().map(Listing::view).collect::<Vec<_>>())
    } else {
        (scope.report_at, Vec::new())
    };
    let updated = db.execute(
        "INSERT INTO consignment_frames(character,installation,account,session,observed_at,report_at,items,revision,has_list)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)
         ON CONFLICT(character) DO UPDATE SET installation=excluded.installation,account=excluded.account,
          session=excluded.session,observed_at=excluded.observed_at,report_at=excluded.report_at,items=excluded.items,
          revision=excluded.revision,has_list=excluded.has_list
         WHERE excluded.installation<>consignment_frames.installation OR excluded.account<>consignment_frames.account
            OR excluded.session<>consignment_frames.session OR excluded.revision>consignment_frames.revision
            OR excluded.revision=0",
        params![scope.character, scope.installation, scope.account, scope.session, at, scope.report_at,
            json!(items).to_string(), revision, has_list],
    )?;
    Ok(updated != 0)
}

pub(crate) fn record(
    db: &Connection,
    character: i64,
    installation: i64,
    account: Option<i64>,
    report: &Report,
    session: Option<&str>,
) -> Result<()> {
    let Some((account, session)) = account.zip(session).filter(|_| {
        report.measurements.get("consignment_observation").and_then(Value::as_bool) == Some(true)
    }) else {
        db.execute("DELETE FROM consignment_frames WHERE character=?1", [character])?;
        return Ok(());
    };
    let revision = report.measurements.get("consignment_revision").and_then(Value::as_u64)
        .and_then(|revision| u32::try_from(revision).ok());
    if let Some(revision) = revision {
        // A fast update can commit while the next full report is still in flight.
        let kept = db.execute("UPDATE consignment_frames SET report_at=?5
            WHERE character=?1 AND installation=?2 AND account=?3 AND session=?4
              AND revision>=?6 AND revision>0", params![character, installation, account, session, report.at, revision])?;
        if kept != 0 { return Ok(()); }
    }
    let frame = report.measurements.get("consignment").and_then(|raw| Frame::deserialize(raw).ok())
        .filter(|frame| frame.game_session == session && frame.valid(report.at));
    let revision = revision.unwrap_or(0);
    if frame.is_some() || revision != 0 {
        save(db, Scope { character, installation, account, session, report_at: report.at }, revision, frame)?;
    } else {
        db.execute("DELETE FROM consignment_frames WHERE character=?1", [character])?;
    }
    Ok(())
}

#[derive(Deserialize)]
pub struct Upload {
    #[serde(flatten)]
    target: ReportTarget,
    game_session: String,
    revision: u32,
    observation: Value,
}

pub async fn ingest(State(app): State<App>, headers: HeaderMap, Json(upload): Json<Upload>) -> Result<StatusCode> {
    let hash = installation_hash(&headers)?;
    let bad_frame = || ApiError(StatusCode::BAD_REQUEST, "Invalid consignment observation.");
    if upload.revision == 0 || !valid_session(&upload.game_session) {
        return Err(bad_frame());
    }
    let frame = if upload.observation.is_null() { None } else {
        let frame = Frame::deserialize(upload.observation).map_err(|_| bad_frame())?;
        if frame.game_session != upload.game_session || !frame.valid(chrono::Utc::now().timestamp() + REPORT_CLOCK_SKEW) {
            return Err(bad_frame());
        }
        Some(frame)
    };
    let changed = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (character, installation, account) = upload.target.resolve(&tx, &hash)?;
        let mismatch = || ApiError(StatusCode::CONFLICT, "Consignment observation requires the active enabled game session.");
        let account = account.ok_or_else(mismatch)?;
        if !tx.prepare("SELECT 1 FROM sroster_character c JOIN social_frames s ON s.character=c.id
            AND s.installation=c.installation_id AND s.account IS c.account_id
            WHERE c.id=?1 AND s.session=?2 AND json_extract(c.latest,'$.consignment_observation')=1")?
            .exists(params![character, upload.game_session])? {
            return Err(mismatch());
        }
        let scope = Scope { character, installation, account, session: &upload.game_session, report_at: upload.target.at };
        let changed = save(&tx, scope, upload.revision, frame)?;
        tx.commit()?;
        Ok(changed.then_some(character))
    }).await?;
    if let Some(character) = changed {
        let _ = app.view_changes.send(Change::Consignment(character));
    }
    Ok(StatusCode::NO_CONTENT)
}

pub async fn get(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    app.db(move |db| snapshot(db, viewer, id).map(Json)).await
}

pub(crate) fn snapshot(db: &Connection, viewer: i64, id: i64) -> Result<Value> {
    let (enabled, fresh, observed_at, raw): (bool, bool, Option<i64>, Option<String>) = db.query_row(
        &format!("SELECT coalesce(json_extract(c.latest,'$.consignment_observation'),0)=1
                  AND c.account_id IS NOT NULL AND s.session IS NOT NULL,
                coalesce(i.revoked_at IS NULL AND i.id IS NOT NULL AND unixepoch(c.received_at)>=unixepoch()-90,0),
                f.observed_at,f.items
                FROM sroster_character c LEFT JOIN sroster_installation i ON i.id=c.installation_id
                LEFT JOIN social_frames s ON s.character=c.id AND s.installation=c.installation_id AND s.account IS c.account_id
                LEFT JOIN consignment_frames f ON f.character=c.id AND f.installation=c.installation_id
                    AND f.account IS c.account_id AND f.report_at=c.reported_at AND f.session=s.session AND f.has_list=1
                WHERE {VISIBLE} AND c.id=?2"),
        params![viewer, id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    )?;
    if let Some(raw) = raw {
        let items = serde_json::from_str::<Value>(&raw)
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Consignment data unavailable."))?;
        return Ok(json!({"status":"ready","observed_at":observed_at,"fresh":fresh,"items":items}));
    }
    let status = if enabled && fresh { "waiting" } else { "unavailable" };
    Ok(json!({"status":status,"observed_at":null,"fresh":false,"items":[]}))
}

#[cfg(test)]
mod tests;
