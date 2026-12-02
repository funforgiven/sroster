use crate::{
    auth,
    db::{ApiError, App, Result},
    items::{EquipmentInstance, Facts, equipment_category},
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
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

const LISTED: u8 = 0;
const SOLD: u8 = 1;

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
    fn view(&self, detail: Option<&ListingDetail>) -> Value {
        let state = match self.state {
            LISTED => "listed",
            SOLD => "sold",
            2 => "expired",
            255 => "removed",
            _ => "unknown",
        };
        let mut result = json!({"id":self.id,"model":self.model,"name":self.name,"quantity":self.quantity,
            "price":self.price,"state":state,"native_state":self.state,"expires_at":self.expires_at});
        if let Some(detail) = detail.filter(|detail| detail.model == self.model) {
            result["details"] = detail.project(self);
        }
        result
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListingDetail {
    id: u32,
    model: u32,
    code: String,
    tid1: Option<u8>,
    tid2: Option<u8>,
    plus: Option<u8>,
    #[serde(default)]
    facts: Value,
    #[serde(default)]
    roll_source: Value,
}

impl ListingDetail {
    fn project(&self, listing: &Listing) -> Value {
        let mut details = json!({"code":self.code});
        if let Some(category) = equipment_category(self.tid1, self.tid2) {
            details["category"] = json!(category);
        }
        if let Some(facts) = Facts::read(&self.facts) {
            details["facts"] = json!(facts);
        }
        if self.tid1 == Some(1) && listing.quantity == Some(1) && let Some(plus) = self.plus {
            details["plus"] = json!(plus);
            let family = self.roll_source["family"].as_u64().and_then(|family| u8::try_from(family).ok());
            if family.is_some() && family == self.tid2 {
                if let Value::Object(observed) = json!(EquipmentInstance::reported(&self.roll_source)) {
                    details.as_object_mut().unwrap().extend(observed);
                }
            }
        }
        details
    }
}

fn listing_details(raw: Option<&Value>) -> HashMap<u32, Option<ListingDetail>> {
    let mut details = HashMap::new();
    if let Some(rows) = raw.and_then(Value::as_array).filter(|rows| rows.len() <= 255) {
        for row in rows {
            let Some(id) = row["id"].as_u64().and_then(|id| u32::try_from(id).ok()) else { continue };
            details.entry(id).and_modify(|detail| *detail = None).or_insert_with(|| {
                ListingDetail::deserialize(row).ok().filter(|detail| detail.model > 0 && detail.id == id
                    && detail.code.is_ascii() && label(&detail.code, 120))
            });
        }
    }
    details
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

pub(crate) const SALE_KIND: &str = "consignment_sale";

#[derive(Serialize)]
pub(crate) struct Sale {
    pub model: u32,
    pub name: Option<String>,
    pub quantity: Option<u32>,
    pub listed_price: Option<String>,
}

impl Sale {
    pub(crate) const COLUMNS: &str = "cs.model AS consignment_model,cs.quantity AS consignment_quantity,
        cs.listed_price AS consignment_price";

    pub(crate) fn from_row(row: &rusqlite::Row<'_>, name: Option<String>) -> rusqlite::Result<Option<Self>> {
        let Some(model) = row.get("consignment_model")? else { return Ok(None) };
        Ok(Some(Self {
            model, name,
            quantity: row.get("consignment_quantity")?,
            listed_price: row.get("consignment_price")?,
        }))
    }
}

#[derive(Deserialize)]
struct StoredListing {
    id: u32,
    model: u32,
    native_state: u8,
    expires_at: Option<u32>,
    name: Option<String>,
    quantity: Option<u32>,
    price: Option<String>,
}

#[derive(Default)]
struct Saved {
    stock: bool,
    sales: bool,
    alerts: bool,
}

fn previous_list(db: &Connection, scope: &Scope<'_>, frame: &Frame) -> Result<Vec<StoredListing>> {
    if frame.observed_at < chrono::Utc::now().timestamp() - crate::roster::ONLINE_SECONDS
        || !frame.items.iter().any(|row| row.state == SOLD)
    {
        return Ok(Vec::new());
    }
    let previous: Option<String> = db.query_row(
        "SELECT items FROM consignment_frames WHERE character=?1 AND installation=?2 AND account=?3
            AND session=?4 AND has_list=1 AND observed_at<=?5",
        params![scope.character, scope.installation, scope.account, scope.session, frame.observed_at],
        |row| row.get(0),
    ).optional()?;
    // Only recognized previous rows qualify for an alert. A new valid frame
    // can replace an older saved format even when it cannot be compared.
    Ok(previous.and_then(|raw| serde_json::from_str(&raw).ok()).unwrap_or_default())
}

fn record_sales(
    db: &Connection, scope: &Scope<'_>, frame: &Frame, previous: &[StoredListing], saved: &mut Saved,
) -> Result<()> {
    for item in frame.items.iter().filter(|row| row.state == SOLD) {
        let Some(listed) = previous.iter().find(|row| row.native_state == LISTED && row.id == item.id
            && row.model == item.model && row.expires_at == item.expires_at) else { continue };
        let key = format!("{SALE_KIND}:{}:{}:{}:{}", scope.account, item.id, item.model, item.expires_at.unwrap_or(0));
        let name = item.name.as_ref().or(listed.name.as_ref());
        let event: Option<i64> = db.query_row(
            "INSERT INTO character_events(character,account,event_key,at,kind,label,amount,game_locale)
             SELECT id,?2,?3,?4,?5,?6,?7,json_extract(latest,'$.game_locale')
             FROM sroster_character WHERE id=?1 ON CONFLICT(character,event_key) DO NOTHING RETURNING id",
            params![scope.character, scope.account, key, frame.observed_at, SALE_KIND, name, item.model],
            |row| row.get(0),
        ).optional()?;
        if let Some(event) = event {
            let quantity = item.quantity.filter(|value| *value != 0).or(listed.quantity.filter(|value| *value != 0));
            let price = item.price.as_ref().or(listed.price.as_ref());
            db.execute(
                "INSERT INTO consignment_sales(event,model,quantity,listed_price) VALUES(?1,?2,?3,?4)",
                params![event, item.model, quantity, price],
            )?;
            saved.sales = true;
            saved.alerts |= crate::alerts::event(db, event, SALE_KIND)?;
        }
    }
    Ok(())
}

fn save(db: &Connection, scope: Scope<'_>, revision: u32, mut frame: Option<Frame>, details: Option<&Value>) -> Result<Saved> {
    let has_list = frame.is_some();
    let previous = frame.as_ref().map(|frame| previous_list(db, &scope, frame)).transpose()?.unwrap_or_default();
    let (at, items) = if let Some(frame) = frame.as_mut() {
        let details = listing_details(details);
        frame.items.sort_by_key(|item| item.id);
        (frame.observed_at, frame.items.iter().map(|item| item.view(details.get(&item.id).and_then(Option::as_ref)))
            .collect::<Vec<_>>())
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
    let mut saved = Saved { stock: updated != 0, ..Saved::default() };
    if saved.stock && !previous.is_empty() && let Some(frame) = frame {
        record_sales(db, &scope, &frame, &previous, &mut saved)?;
    }
    Ok(saved)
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
    if db.prepare("SELECT 1 FROM social_frames WHERE character=?1 AND installation=?2 AND account IS ?3
            AND session=?4 AND game_disconnected_at IS NOT NULL")?.exists(params![character, installation, account, session])? {
        db.execute("UPDATE consignment_frames SET report_at=?5 WHERE character=?1 AND installation=?2
          AND account IS ?3 AND session=?4", params![character, installation, account, session, report.at])?;
        return Ok(());
    }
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
        save(db, Scope { character, installation, account, session, report_at: report.at }, revision, frame,
            report.measurements.get("consignment_details"))?;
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
    details: Option<Value>,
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
    let (character, saved) = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (character, installation, account) = upload.target.resolve(&tx, &hash)?;
        let mismatch = || ApiError(StatusCode::CONFLICT, "Consignment observation requires the active enabled game session.");
        let account = account.ok_or_else(mismatch)?;
        if !tx.prepare("SELECT 1 FROM sroster_character c JOIN social_frames s ON s.character=c.id
            AND s.installation=c.installation_id AND s.account IS c.account_id
            WHERE c.id=?1 AND s.session=?2 AND s.game_disconnected_at IS NULL
              AND json_extract(c.latest,'$.consignment_observation')=1")?
            .exists(params![character, upload.game_session])? {
            return Err(mismatch());
        }
        let scope = Scope { character, installation, account, session: &upload.game_session, report_at: upload.target.at };
        let saved = save(&tx, scope, upload.revision, frame, upload.details.as_ref())?;
        tx.commit()?;
        Ok((character, saved))
    }).await?;
    if saved.stock {
        let _ = app.view_changes.send(Change::Consignment(character));
    }
    if saved.sales {
        let _ = app.view_changes.send(Change::HistoryEvents(character));
    }
    if saved.alerts {
        let _ = app.view_changes.send(Change::AlertInbox(None));
    }
    Ok(StatusCode::NO_CONTENT)
}

pub async fn get(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    app.db(move |db| snapshot(db, viewer, id).map(Json)).await
}

struct ScopedFrame {
    enabled: bool,
    fresh: bool,
    observed_at: Option<i64>,
    raw: Option<String>,
    session: Option<String>,
}

fn scoped_frame(db: &Connection, viewer: i64, id: i64) -> Result<ScopedFrame> {
    Ok(db.query_row(
        &format!("SELECT coalesce(json_extract(c.latest,'$.consignment_observation'),0)=1
                  AND c.account_id IS NOT NULL AND s.session IS NOT NULL,
                coalesce(i.revoked_at IS NULL AND i.id IS NOT NULL AND unixepoch(c.received_at)>=unixepoch()-90,0)
                  AND s.game_disconnected_at IS NULL,
                f.observed_at,f.items,f.session
                FROM sroster_character c LEFT JOIN sroster_installation i ON i.id=c.installation_id
                LEFT JOIN social_frames s ON s.character=c.id AND s.installation=c.installation_id AND s.account IS c.account_id
                LEFT JOIN consignment_frames f ON f.character=c.id AND f.installation=c.installation_id
                    AND f.account IS c.account_id AND f.report_at=c.reported_at AND f.session=s.session AND f.has_list=1
                WHERE {VISIBLE} AND c.id=?2"),
        params![viewer, id], |row| Ok(ScopedFrame {
            enabled: row.get(0)?, fresh: row.get(1)?, observed_at: row.get(2)?, raw: row.get(3)?, session: row.get(4)?,
        }),
    )?)
}

pub(crate) fn snapshot(db: &Connection, viewer: i64, id: i64) -> Result<Value> {
    let ScopedFrame { enabled, fresh, observed_at, raw, .. } = scoped_frame(db, viewer, id)?;
    if let Some(raw) = raw {
        let items = serde_json::from_str::<Value>(&raw)
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Consignment data unavailable."))?;
        return Ok(json!({"status":"ready","observed_at":observed_at,"fresh":fresh,"items":items,"cards":true}));
    }
    let status = if enabled && fresh { "waiting" } else { "unavailable" };
    Ok(json!({"status":status,"observed_at":null,"fresh":false,"items":[]}))
}

pub(crate) fn item_for_card(db: &Connection, viewer: i64, character: i64, index: i64) -> Result<(String, String)> {
    let missing = || ApiError(StatusCode::NOT_FOUND, "Item details unavailable.");
    let frame = scoped_frame(db, viewer, character)?;
    let raw = frame.raw.ok_or_else(missing)?;
    let rows = serde_json::from_str::<Vec<Value>>(&raw).map_err(|_| missing())?;
    let row = rows.into_iter().find(|row| row["id"].as_i64() == Some(index)).ok_or_else(missing)?;
    let mut item = row["details"].as_object().cloned().unwrap_or_default();
    let name = row["name"].as_str();
    item.insert("name".into(), json!(name.unwrap_or("Unknown item")));
    if name.is_none() { item.insert("name_known".into(), json!(false)); }
    item.insert("model".into(), row["model"].clone());
    item.insert("quantity".into(), row["quantity"].clone());
    item.insert("total_gold".into(), row["price"].clone());
    Ok((json!(item).to_string(), frame.session.ok_or_else(missing)?))
}

#[cfg(test)]
mod tests;
