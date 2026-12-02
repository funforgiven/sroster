use crate::{
    auth,
    db::{ApiError, App, Result},
    item_cards::art,
    items::{CATEGORIES, EquipmentInstance, Facts, equipment_category},
    live::Change,
    native_labels::{TRSRO_LOCALE, lower_label},
    roster::{GAME_DISCONNECTED_AT, VISIBLE},
    social::valid_session,
    telemetry::{Report, ReportTarget, hex_revision, installation_hash, label},
};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::Response,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use ring::hmac;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, functions::FunctionFlags, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashSet},
    env::{VarError, var},
    sync::Arc,
};

pub(crate) mod live;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Item {
    slot: u16,
    name: String,
    category: String,
    quantity: u32,
    unit_gold: Option<i64>,
    total_gold: Option<i64>,
    model: Option<u32>,
    #[serde(skip)]
    details: Option<Value>,
}

#[derive(Deserialize)]
struct Stock {
    open: bool,
    items: Vec<Item>,
}

impl Stock {
    fn valid(&self) -> bool {
        let mut slots = HashSet::new();
        self.items.len() <= 256 && (self.open || self.items.is_empty())
            && self.items.iter().all(|item| {
                slots.insert(item.slot) && label(&item.name, 120)
                    && CATEGORIES.contains(&item.category.as_str()) && item.quantity != 0
                    && item.model != Some(0)
                    && match (item.unit_gold, item.total_gold) {
                        (Some(unit), None) => (0..=9_007_199_254_740_991).contains(&unit),
                        (None, Some(total)) => total >= 0 && item.quantity <= u32::from(u16::MAX),
                        _ => false,
                    }
            })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NativeStock {
    open: bool,
    items: Vec<NativeItem>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NativeItem {
    slot: u8,
    name: String,
    model: u32,
    quantity: u16,
    total_gold: i64,
    tid1: u8,
    tid2: Option<u8>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NativeItemDetail {
    slot: u8,
    model: u32,
    plus: u8,
    durability: Option<u32>,
    code: Option<String>,
    #[serde(default)]
    facts: Value,
    #[serde(default)]
    roll_source: Value,
}

impl NativeItemDetail {
    fn read(raw: Option<&Value>) -> BTreeMap<u8, Option<Self>> {
        let mut details = BTreeMap::new();
        if let Some(rows) = raw.and_then(Value::as_array).filter(|rows| rows.len() <= 10) {
            for row in rows {
                let Some(slot) = row["slot"].as_u64().filter(|slot| *slot < 10).map(|slot| slot as u8) else {
                    continue;
                };
                details.entry(slot).and_modify(|entry| *entry = None)
                    .or_insert_with(|| Self::deserialize(row).ok());
            }
        }
        details
    }

    fn project(&self, item: &NativeItem) -> Option<Value> {
        if item.tid1 != 1 || item.quantity != 1 || self.slot != item.slot || self.model != item.model {
            return None;
        }
        let family = self.roll_source["family"].as_u64().and_then(|family| u8::try_from(family).ok());
        let observed = if self.roll_source.is_object() && family == item.tid2 {
            EquipmentInstance::reported(&self.roll_source)
        } else {
            EquipmentInstance::default()
        };
        let mut details = json!(observed);
        details["plus"] = json!(self.plus);
        if item.tid2 != Some(14) {
            if let Some(durability) = self.durability {
                details["durability"] = json!(durability);
            }
        }
        if let Some(code) = self.code.as_ref().filter(|code| code.is_ascii() && label(code, 120)) {
            details["code"] = json!(code);
        }
        if let Some(facts) = Facts::read(&self.facts) {
            details["facts"] = json!(facts);
        }
        Some(details)
    }
}

impl NativeStock {
    fn checked(self, raw_details: Option<&Value>) -> Option<Stock> {
        if self.items.len() > 10 || self.items.iter().any(|item| item.slot >= 10) {
            return None;
        }
        let details = NativeItemDetail::read(raw_details);
        let stock = Stock {
            open: self.open,
            items: self.items.into_iter().map(|item| {
                let detail = details.get(&item.slot).and_then(Option::as_ref).and_then(|value| value.project(&item));
                Item {
                    slot: item.slot.into(),
                    name: item.name,
                    category: equipment_category(Some(item.tid1), item.tid2).unwrap_or("other").to_owned(),
                    quantity: item.quantity.into(),
                    unit_gold: None,
                    total_gold: Some(item.total_gold),
                    model: Some(item.model),
                    details: detail,
                }
            }).collect(),
        };
        stock.valid().then_some(stock)
    }
}

#[derive(Clone, Copy)]
struct Scope {
    id: i64,
    installation: i64,
    account: Option<i64>,
    at: i64,
}

fn save(db: &Connection, scope: Scope, stock: Stock, native: bool) -> Result<bool> {
    let updated = db.execute(
        "INSERT INTO character_stalls(character,installation,account,at,open,received,native)
         SELECT ?1,?2,?3,?4,?5,unixepoch(received_at),?6 FROM sroster_character WHERE id=?1
         ON CONFLICT(character) DO UPDATE SET installation=excluded.installation,
             account=excluded.account,at=excluded.at,open=excluded.open,received=excluded.received,native=excluded.native
         WHERE excluded.at>character_stalls.at OR (excluded.native=1 AND excluded.at=character_stalls.at)",
        params![scope.id, scope.installation, scope.account, scope.at, stock.open, native],
    )?;
    if updated != 0 {
        db.execute("DELETE FROM stall_items WHERE character=?1", [scope.id])?;
        let mut insert = db.prepare(
            "INSERT INTO stall_items(character,slot,name,search_name,category,quantity,unit_gold,total_gold,model,details)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
        )?;
        for item in stock.items {
            let name = item.name.trim();
            insert.execute(params![scope.id, item.slot, name, name.to_lowercase(), item.category, item.quantity,
                item.unit_gold, item.total_gold, item.model, item.details.map(|details| details.to_string())])?;
        }
    }
    Ok(updated != 0)
}

fn advance_revision(db: &Connection, scope: Scope, session: &str, revision: u32) -> Result<bool> {
    let changed = db.execute(
        "INSERT INTO stall_native_revisions(character,installation,account,session,revision) VALUES(?1,?2,?3,?4,?5)
         ON CONFLICT(character) DO UPDATE SET installation=excluded.installation,account=excluded.account,
            session=excluded.session,revision=excluded.revision
         WHERE excluded.installation<>stall_native_revisions.installation
            OR excluded.account<>stall_native_revisions.account OR excluded.session<>stall_native_revisions.session
            OR excluded.revision>stall_native_revisions.revision",
        params![scope.id, scope.installation, scope.account, session, revision],
    )?;
    Ok(changed != 0)
}

fn replace_native(db: &Connection, scope: Scope, stock: Option<Stock>) -> Result<bool> {
    match stock {
        Some(stock) => save(db, scope, stock, true),
        None => Ok(db.execute("DELETE FROM character_stalls WHERE character=?1 AND native=1", [scope.id])? != 0),
    }
}

pub(crate) fn close_stall(db: &Connection, id: i64, installation: i64, account: Option<i64>) -> Result<()> {
    let closed = db.execute(
        "UPDATE character_stalls SET open=0 WHERE character=?1 AND installation=?2 AND account IS ?3 AND open=1",
        params![id, installation, account],
    )?;
    if closed != 0 {
        db.execute("DELETE FROM stall_items WHERE character=?1", [id])?;
    }
    Ok(())
}

pub(crate) fn reconcile_disconnected_stalls(db: &Connection) -> Result<()> {
    let stalls = db.prepare(&format!(
        "SELECT s.character,s.installation,s.account FROM character_stalls s
         JOIN sroster_character c ON c.id=s.character AND c.installation_id=s.installation AND c.account_id IS s.account
         WHERE s.open=1 AND {GAME_DISCONNECTED_AT} IS NOT NULL"
    ))?.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
    for (id, installation, account) in stalls {
        close_stall(db, id, installation, account)?;
    }
    Ok(())
}

fn can_observe_stock(db: &Connection, id: i64) -> Result<bool> {
    Ok(db.prepare(&format!("SELECT 1 FROM sroster_character c WHERE c.id=?1 AND {GAME_DISCONNECTED_AT} IS NULL"))?
        .exists([id])?)
}

pub(crate) fn record_native(
    db: &Connection,
    id: i64,
    installation: i64,
    account: Option<i64>,
    report: &Report,
    session: Option<&str>,
) -> Result<()> {
    if session.is_some() && !can_observe_stock(db, id)? {
        return Ok(());
    }
    let scope = Scope { id, installation, account, at: report.at };
    let ordered = report.measurements.get("stall_stock_revision").and_then(Value::as_u64)
        .and_then(|revision| u32::try_from(revision).ok())
        .zip(session).filter(|_| account.is_some()
            && report.measurements.get("stall_stock_observation").and_then(Value::as_bool) == Some(true));
    if let Some((revision, session)) = ordered {
        // Keep an observation that committed while this full report was in flight.
        let newer = db.prepare("SELECT 1 FROM stall_native_revisions WHERE character=?1
            AND installation=?2 AND account=?3 AND session=?4 AND revision>=?5")?
            .exists(params![id, installation, account, session, revision])?;
        if newer {
            db.execute("UPDATE character_stalls SET at=?2,received=(SELECT unixepoch(received_at)
                FROM sroster_character WHERE id=?1) WHERE character=?1 AND native=1", params![id, report.at])?;
            return Ok(());
        }
        if revision != 0 {
            advance_revision(db, scope, session, revision)?;
        } else {
            db.execute("DELETE FROM stall_native_revisions WHERE character=?1", [id])?;
        }
    } else {
        db.execute("DELETE FROM stall_native_revisions WHERE character=?1", [id])?;
    }
    let disabled = report.measurements.get("stall_stock_observation").and_then(Value::as_bool) == Some(false);
    let stock = report.measurements.get("stall_stock").filter(|_| !disabled && account.is_some() && session.is_some())
        .and_then(|raw| NativeStock::deserialize(raw).ok())
        .and_then(|stock| stock.checked(report.measurements.get("stall_item_details")));
    replace_native(db, scope, stock)?;
    Ok(())
}

#[derive(Deserialize)]
pub struct NativeUpload {
    #[serde(flatten)]
    target: ReportTarget,
    game_session: String,
    revision: u32,
    stock: Value,
    details: Option<Value>,
}

pub async fn ingest_native(
    State(app): State<App>, headers: HeaderMap, Json(upload): Json<NativeUpload>,
) -> Result<StatusCode> {
    let hash = installation_hash(&headers)?;
    let invalid = || ApiError(StatusCode::BAD_REQUEST, "Invalid native stall observation.");
    if upload.revision == 0 || !valid_session(&upload.game_session) {
        return Err(invalid());
    }
    let stock = if upload.stock.is_null() { None } else {
        Some(NativeStock::deserialize(upload.stock).ok()
            .and_then(|stock| stock.checked(upload.details.as_ref())).ok_or_else(invalid)?)
    };
    let changed = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (id, installation, account) = upload.target.resolve(&tx, &hash)?;
        if account.is_none() || !tx.prepare("SELECT 1 FROM sroster_character c JOIN social_frames s
            ON s.character=c.id AND s.installation=c.installation_id AND s.account IS c.account_id
            WHERE c.id=?1 AND s.session=?2 AND s.game_disconnected_at IS NULL
              AND json_extract(c.latest,'$.stall_stock_observation')=1")?
            .exists(params![id, upload.game_session])? {
            return Err(ApiError(StatusCode::CONFLICT, "Stall observation requires the active enabled game session."));
        }
        let scope = Scope { id, installation, account, at: upload.target.at };
        let changed = advance_revision(&tx, scope, &upload.game_session, upload.revision)?
            && replace_native(&tx, scope, stock)?;
        tx.commit()?;
        Ok(changed.then_some(id))
    }).await?;
    if let Some(id) = changed {
        let _ = app.view_changes.send(Change::StallStock(id));
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct Frame {
    #[serde(flatten)]
    target: ReportTarget,
    #[serde(flatten)]
    stock: Stock,
}
pub async fn ingest(
    State(app): State<App>,
    headers: HeaderMap,
    Json(frame): Json<Frame>,
) -> Result<StatusCode> {
    let hash = installation_hash(&headers)?;
    if !frame.stock.valid() {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Invalid stall inventory.",
        ));
    }
    let changed = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (id, installation, account) = frame.target.resolve(&tx, &hash)?;
        if !can_observe_stock(&tx, id)? {
            return Err(ApiError(StatusCode::CONFLICT, "Stall observation requires an active game session."));
        }
        let changed = save(&tx, Scope { id, installation, account, at: frame.target.at }, frame.stock, false)?;
        tx.commit()?;
        Ok(changed.then_some(id))
    }).await?;
    if let Some(id) = changed {
        let _ = app.view_changes.send(Change::StallStock(id));
    }
    Ok(StatusCode::NO_CONTENT)
}

// Sort the whole and fractional parts separately to keep the integer
// comparison exact even for large prices. Native fractions use u16 counts.
const WHOLE_UNIT: &str = "coalesce(i.unit_gold,i.total_gold/i.quantity)";
const FRACTIONAL_UNIT: &str = "coalesce(CAST(i.total_gold%i.quantity AS REAL)/i.quantity,0)";
const UNIT_FIELD: &str = "coalesce(i.unit_gold,CASE WHEN i.total_gold%i.quantity=0
    AND i.total_gold/i.quantity<=9007199254740991 THEN i.total_gold/i.quantity END)";

pub(crate) fn private_item() -> String {
    format!("json_patch(json_patch(json_object('slot',i.slot,'name',i.name,'category',i.category,
        'quantity',i.quantity,'unit_gold',{UNIT_FIELD}),
        json_object('total_gold',CAST(i.total_gold AS TEXT),'model',i.model)),coalesce(i.details,'{{}}'))")
}

pub async fn detail(
    State(app): State<App>,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    app.db(move |db| {
        let tx = db.transaction()?;
        stall_snapshot(&tx, viewer, id).map(Json)
    }).await
}

pub(crate) fn stall_snapshot(db: &Connection, viewer: i64, id: i64) -> Result<Value> {
    let (owner, revision, enabled): (bool, i64, bool) = db.query_row(
        &format!("SELECT c.owner_id=?1, coalesce(p.revision,0), coalesce(p.enabled,0)
                  FROM sroster_character c LEFT JOIN stall_publication p ON p.character=c.id
                  WHERE {VISIBLE} AND c.id=?2"),
        params![viewer, id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let latest = db.query_row(
        "SELECT s.at,s.open,s.received>=unixepoch()-90 AND s.at>=unixepoch()-90
                AND unixepoch(c.received_at)>=unixepoch()-90 AND i.revoked_at IS NULL
         FROM character_stalls s JOIN sroster_character c ON c.id=s.character
                AND c.account_id IS s.account AND c.installation_id=s.installation
         JOIN sroster_installation i ON i.id=s.installation WHERE c.id=?1",
        [id], |r| Ok(json!({"at": r.get::<_,i64>(0)?, "open": r.get::<_,bool>(1)?, "fresh": r.get::<_,bool>(2)?})),
    ).optional()?;
    let mut query = db.prepare(&format!("SELECT {} FROM stall_items i WHERE character=?1 ORDER BY slot", private_item()))?;
    let items = query.query_map([id], |r| r.get::<_,String>(0))?.map(|row| {
        serde_json::from_str::<Value>(&row?).map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Stall data unavailable."))
    }).collect::<Result<Vec<_>>>()?;
    Ok(json!({"latest": latest, "items": items, "publication": owner.then(|| json!({"revision": revision, "enabled": enabled}))}))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Consent {
    revision: i64,
    enabled: bool,
}
pub async fn publish(
    State(app): State<App>,
    Path(id): Path<i64>,
    headers: HeaderMap,
    Json(change): Json<Consent>,
) -> Result<StatusCode> {
    let owner = auth::writer(&app, &headers).await?.id;
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let revision: i64 = tx.query_row(
            "SELECT coalesce(p.revision,0) FROM sroster_character c LEFT JOIN stall_publication p
             ON p.character=c.id WHERE c.id=?1 AND c.owner_id=?2",
            params![id,owner], |r| r.get(0),
        )?;
        if change.revision != revision {
            return Err(ApiError(StatusCode::CONFLICT, "Stall publication changed. Reload its settings."));
        }
        tx.execute(
            "INSERT INTO stall_publication(character,revision,enabled) VALUES(?1,?2,?3)
             ON CONFLICT(character) DO UPDATE SET revision=excluded.revision,enabled=excluded.enabled",
            params![id, revision+1, change.enabled],
        )?;
        tx.commit()?;
        Ok(())
    }).await?;
    app.notify();
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct Browse {
    server: Option<String>,
    q: Option<String>,
    category: Option<String>,
    sort: Option<String>,
    offset: Option<u32>,
}

#[derive(Clone)]
struct BrowseFilter {
    server: Option<String>,
    category: String,
    search: String,
    turkish_search: String,
    order: &'static str,
    offset: u32,
}

impl TryFrom<Browse> for BrowseFilter {
    type Error = ApiError;

    fn try_from(input: Browse) -> Result<Self> {
        let search = input.q.unwrap_or_default();
        let category = input.category.unwrap_or_else(|| "all".into());
        if input.server.as_ref().is_some_and(|s| !label(s, 120))
            || search.chars().count() > 120
            || search.chars().any(char::is_control)
            || (category != "all" && !CATEGORIES.contains(&category.as_str()))
        {
            return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid market filter."));
        }
        let order = match input.sort.as_deref().unwrap_or("cheapest") {
            "cheapest" => "i.unit_whole,i.unit_fraction,i.search_name",
            "dearest" => "i.unit_whole DESC,i.unit_fraction DESC,i.search_name",
            "name" => "i.search_name,i.unit_whole,i.unit_fraction",
            _ => return Err(ApiError(StatusCode::BAD_REQUEST, "Unknown market sort.")),
        };
        let search = search.trim();
        Ok(Self { server: input.server, category, search: search.to_lowercase(),
            turkish_search: lower_label(search, true), order,
            offset: input.offset.unwrap_or(0) })
    }
}

const MARKET_PAGE_SIZE: usize = 50;

fn parse_server_names(raw: &str) -> anyhow::Result<Arc<[String]>> {
    let names = serde_json::from_str::<Vec<String>>(raw).map_err(|_| {
        anyhow::anyhow!("SROSTER_PUBLIC_MARKET_SERVERS must be a JSON array of server names")
    })?;
    anyhow::ensure!(
        names.iter().all(|name| label(name, 120)),
        "SROSTER_PUBLIC_MARKET_SERVERS contains an invalid server name"
    );
    Ok(names.into())
}

pub(crate) fn configured_servers() -> anyhow::Result<Arc<[String]>> {
    match var("SROSTER_PUBLIC_MARKET_SERVERS") {
        Ok(raw) => parse_server_names(&raw),
        Err(VarError::NotPresent) => Ok(Arc::default()),
        Err(error) => Err(error.into()),
    }
}

pub async fn browse(State(app): State<App>, Query(filter): Query<Browse>) -> Result<Json<Value>> {
    let (data, _) = snapshot(&app, filter.try_into()?).await?;
    Ok(Json(data))
}

#[derive(Deserialize)]
struct MarketRow {
    model: Option<u32>,
    identity: Value,
    listing: Value,
}

async fn snapshot(app: &App, filter: BrowseFilter) -> Result<(Value, Option<i64>)> {
    let BrowseFilter { server, category, search, turkish_search, order, offset } = filter;
    let public_servers = app.public_market_servers.clone();
    let listing_signer = app.market_listing_signer.clone();
    let art = app.item_art.clone();
    app.db(move |db| {
        db.create_scalar_function(c"sroster_turkish_item_name", 1,
            FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC | FunctionFlags::SQLITE_DIRECTONLY,
            |row| Ok(lower_label(&row.get::<String>(0)?, true)))?;
        // SQLite uses one clock value per statement, including for the next
        // expiration. The server directory can change outside the selected server.
        let (servers, server, listed_count, matching_count, page, expires):
            (String, Option<String>, i64, i64, String, Option<i64>) = db.query_row(
            &format!("WITH open_servers AS (
                SELECT DISTINCT server FROM public_stalls
             ), server_names AS (
                SELECT server FROM open_servers UNION SELECT value FROM json_each(?5)
             ), servers AS (
                SELECT server FROM server_names ORDER BY server COLLATE NOCASE,server
             ), selection AS (
                SELECT coalesce(?1,(SELECT server FROM open_servers ORDER BY server COLLATE NOCASE,server LIMIT 1),
                    (SELECT server FROM servers LIMIT 1)) AS server
             ), stock AS (
                SELECT s.seller,s.server,i.character,i.slot,i.name,i.search_name,i.category,i.quantity,i.total_gold,i.model,
                    p.revision AS publication_revision,f.session,
                    {UNIT_FIELD} AS unit_gold,{WHOLE_UNIT} AS unit_whole,{FRACTIONAL_UNIT} AS unit_fraction,
                    CASE
                        WHEN ?2<>'all' AND i.category<>?2 THEN 0
                        WHEN ?3='' THEN 1
                        WHEN c.latest->>'game_locale'={TRSRO_LOCALE} THEN instr(sroster_turkish_item_name(i.name),?6)>0
                        ELSE instr(i.search_name,?3)>0
                    END AS matches_filter
                FROM public_stalls s JOIN stall_items i ON i.character=s.character
                JOIN sroster_character c ON c.id=s.character
                JOIN stall_publication p ON p.character=s.character
                LEFT JOIN social_frames f ON f.character=s.character
                WHERE s.server=(SELECT server FROM selection)
             ), totals AS (
                SELECT count(*) AS listed,count(*) FILTER (WHERE matches_filter) AS matching FROM stock
             ), page AS (
                SELECT i.seller,i.server,i.character,i.slot,i.name,i.category,i.quantity,i.unit_gold,i.total_gold,
                    i.model,i.publication_revision,i.session FROM stock i WHERE i.matches_filter
                ORDER BY {order},i.seller COLLATE NOCASE,i.character,i.slot LIMIT {limit} OFFSET ?4
             )
             SELECT (SELECT json_group_array(server) FROM servers),selection.server,totals.listed,totals.matching,
                (SELECT json_group_array(json_object('model',model,
                    'identity',json_array(server,character,slot,model,name,category,publication_revision,session),'listing',
                    json_patch(json_object('seller',seller,'name',name,'category',category,
                        'quantity',quantity,'unit_gold',unit_gold),json_object('total_gold',CAST(total_gold AS TEXT))))) FROM page),
                (SELECT min(min(s.at,s.received,unixepoch(c.received_at)))+91 FROM public_stalls p
                    JOIN character_stalls s ON s.character=p.character JOIN sroster_character c ON c.id=p.character)
             FROM selection CROSS JOIN totals", limit = MARKET_PAGE_SIZE + 1),
            params![server, category, search, offset, json!(&*public_servers).to_string(), turkish_search],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
        )?;
        let unavailable = |_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Market listings unavailable.");
        let servers: Vec<String> = serde_json::from_str(&servers).map_err(unavailable)?;
        let rows: Vec<MarketRow> = serde_json::from_str(&page).map_err(unavailable)?;
        let offset = u64::from(offset);
        let page_size = MARKET_PAGE_SIZE as u64;
        let matches = matching_count as u64;
        let next = (rows.len() > MARKET_PAGE_SIZE).then_some(offset + page_size);
        let previous = (offset > 0).then(|| {
            if offset < matches {
                offset.saturating_sub(page_size)
            } else {
                matches.saturating_sub(1) / page_size * page_size
            }
        });
        let listings: Vec<Value> = rows.into_iter().take(MARKET_PAGE_SIZE).map(|MarketRow { model, identity, mut listing }| {
            let signature = hmac::sign(&listing_signer, identity.to_string().as_bytes());
            listing["listing_key"] = json!(URL_SAFE_NO_PAD.encode(signature.as_ref()));
            if let (Some(art), Some(server), Some(model)) = (&art, server.as_deref(), model)
                && let Some(key) = art.key(server, model, None, listing["name"].as_str(), true) {
                listing["icon"] = json!(key);
            }
            listing
        }).collect();
        Ok((json!({"servers": servers, "server": server, "listings": listings, "next": next, "previous_offset": previous,
            "listed_count": listed_count, "matching_count": matching_count}), expires))
    }).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IconQuery {
    server: String,
    name: String,
}

pub async fn public_icon(
    State(app): State<App>, Path(key): Path<String>, Query(item): Query<IconQuery>,
) -> Result<Response> {
    let missing = || ApiError(StatusCode::NOT_FOUND, "Market item icon unavailable.");
    let art = app.item_art.clone().ok_or_else(missing)?;
    if !hex_revision(&key) || !label(&item.server, 120) || !label(&item.name, 120) {
        return Err(missing());
    }
    let checked_key = key.clone();
    let checked_art = art.clone();
    let listed = app.db(move |db| {
        let mut query = db.prepare("SELECT DISTINCT i.model FROM public_stalls s
            JOIN stall_items i ON i.character=s.character
            WHERE s.server=?1 AND i.name=?2 AND i.model IS NOT NULL")?;
        let models = query.query_map(params![item.server, item.name], |row| row.get::<_, u32>(0))?;
        for model in models {
            if checked_art.key(&item.server, model?, None, Some(&item.name), true) == Some(checked_key.as_str()) {
                return Ok(true);
            }
        }
        Ok(false)
    }).await?;
    if !listed {
        return Err(missing());
    }
    Ok(art::response(art.read(&key).await.ok_or_else(missing)?))
}

#[cfg(test)]
mod tests;
