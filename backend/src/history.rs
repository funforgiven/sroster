pub(crate) mod death_recap;
pub(crate) mod levels;
pub mod marks;
pub mod ping;
pub(crate) mod recent;
pub mod statistics;
use crate::{
    auth,
    db::{ApiError, App, Result},
    items::DROP_EVENT_KIND,
    live::Change,
    native_labels::{self, Search, TRSRO_LOCALE},
    roster::VISIBLE,
    telemetry::{Previous, installation_hash, label},
};
use axum::{
    Json,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

pub(crate) const EVENT_PRIVACY: &str = "(e.private_owner IS NULL OR (
    e.private_owner=?1 AND c.owner_id=?1 AND e.account IS c.account_id))";
pub(crate) const EVENT_ACCOUNT: &str = "(e.kind NOT IN ('login_queue','stall_sale','consignment_sale','entitlement_ending','party_loot','item_trade','item_pickup','item_purchase','exchange_gold') OR e.account IS c.account_id)";

fn message_arrival(kind: &str) -> bool {
    matches!(kind, "private_message" | "gm_message")
}

pub(crate) fn item_acquisition(kind: &str) -> bool {
    matches!(kind, "item_trade" | "item_pickup" | "item_purchase")
}

struct Journal<'a> {
    db: &'a Connection,
    target: i64,
    account: Option<i64>,
    at: i64,
}

struct RecordedEvent {
    id: i64,
    alert: bool,
}

impl Journal<'_> {
    fn add(
        &self, key: &str, kind: &str, amount: Option<i64>, prior: Option<i64>, wallet_since: Option<i64>,
    ) -> Result<Option<RecordedEvent>> {
        let id = self.db.query_row(
            "INSERT INTO character_events(character,account,event_key,at,kind,amount,previous,wallet_since)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8) ON CONFLICT(character,event_key) DO NOTHING RETURNING id",
            params![self.target, self.account, key, self.at, kind, amount, prior, wallet_since],
            |row| row.get(0),
        ).optional()?;
        let Some(id) = id else { return Ok(None); };
        Ok(Some(RecordedEvent { id, alert: crate::alerts::event(self.db, id, kind)? }))
    }
}

pub fn record_report(
    db: &Connection,
    target: i64,
    account: Option<i64>,
    at: i64,
    received: i64,
    old: Option<&Previous>,
    values: &Value,
) -> Result<()> {
    let journal = Journal { db, target, account, at };
    let add = |kind: &str, amount, prior, since| {
        journal.add(&format!("report:{at}:{kind}"), kind, amount, prior, since)
    };
    let previous = old.filter(|old| old.account == account);
    if previous.is_none() {
        add("first_report", None, None, None)?;
    } else if previous.is_some_and(|old| received - old.received > 90) {
        add("reconnected", None, None, None)?;
    }
    levels::report(&journal, old, values)?;
    let gold = values["gold"].as_i64();
    let prior = previous.and_then(|old| old.gold);
    if gold.is_some() && gold != prior {
        let wallet_since = previous.filter(|old| old.gold.is_some()).map(|old| old.at);
        add("gold", gold, prior, wallet_since)?;
    }
    Ok(())
}

#[derive(Deserialize)]
pub struct Batch {
    #[serde(flatten)]
    target: crate::telemetry::ReportTarget,
    events: Vec<Event>,
}
#[derive(Deserialize)]
struct Event {
    id: Uuid,
    at: i64,
    kind: String,
    label: Option<String>,
    amount: Option<i64>,
    drop_item: Option<DropItem>,
    drop_pickup: Option<DropPickup>,
    drop_attributes: Option<Vec<crate::items::BlueAttribute>>,
    drop_variance: Option<u64>,
    drop_stat_values: Option<Value>,
    alchemy_attempt: Option<AlchemyAttempt>,
    position: Option<crate::map::events::Position>,
    // Older receivers use the strict Position object and can ignore this sibling.
    position_zone: Option<String>,
    position_z: Option<f64>,
    message_session: Option<String>,
    sale_session: Option<String>,
    stall_sale: Option<StallSale>,
    balance_from_at: Option<i64>,
    party_loot_session: Option<String>,
    party_loot: Option<PartyLoot>,
    acquisition_session: Option<String>,
    level_session: Option<String>,
    alchemy_session: Option<String>,
    disconnect_session: Option<String>,
    reconnect_session: Option<String>,
    pet_session: Option<String>,
    death_recap: Option<death_recap::Upload>,
    death_recap_potions: Option<death_recap::PotionObservation>,
    death_recap_fatal_pvp: Option<u8>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PartyLoot {
    recipient: String,
    quantity: Option<std::num::NonZeroU16>,
    plus: Option<u8>,
    tid1: Option<u8>,
    tid2: Option<u8>,
}

impl PartyLoot {
    fn valid(&self) -> bool {
        label(&self.recipient, 120)
            && (self.plus.is_none() || self.quantity.is_none())
            && self.tid1 == self.plus.map(|_| 1)
            && (self.tid2.is_none() || self.tid1.is_some())
    }

    fn record(&self, db: &Connection, event: i64) -> Result<()> {
        db.execute(
            "INSERT INTO party_loot_receipts(event,recipient,quantity,plus,category) VALUES(?1,?2,?3,?4,?5)",
            params![event, self.recipient, self.quantity.map(std::num::NonZeroU16::get), self.plus,
                crate::items::equipment_category(self.tid1, self.tid2)],
        )?;
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StallSale {
    pub(crate) slot: u8,
    pub(crate) buyer: String,
    pub(crate) listing: Option<StallSaleListing>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StallSaleListing {
    pub(crate) model: u32,
    pub(crate) name: Option<String>,
    pub(crate) quantity: u16,
    pub(crate) total_gold: i64,
}

#[derive(Clone, Copy)]
pub(crate) struct StallSeller<'a> {
    pub(crate) character: i64,
    pub(crate) installation: i64,
    pub(crate) account: i64,
    pub(crate) session: &'a str,
}

impl StallSale {
    pub(crate) const COLUMNS: &str = "s.slot,s.buyer,s.model,s.name,s.quantity,s.total_gold";

    pub(crate) fn from_row(row: &rusqlite::Row<'_>, first: usize) -> rusqlite::Result<Option<Self>> {
        let Some(slot) = row.get::<_, Option<u8>>(first)? else {
            return Ok(None);
        };
        let listing = if let Some(model) = row.get::<_, Option<u32>>(first + 2)? {
            Some(StallSaleListing {
                model,
                name: row.get(first + 3)?,
                quantity: row.get(first + 4)?,
                total_gold: row.get(first + 5)?,
            })
        } else {
            None
        };
        Ok(Some(Self { slot, buyer: row.get(first + 1)?, listing }))
    }

    pub(crate) fn view(&self) -> Value {
        let listing = self.listing.as_ref().map(|i| {
            json!({"model":i.model,"name":i.name,"quantity":i.quantity,"total_gold":i.total_gold.to_string()})
        });
        json!({"slot":self.slot,"buyer":self.buyer,"listing":listing})
    }

    pub(crate) fn valid(&self) -> bool {
        self.slot < 10 && label(&self.buyer, 120) && self.listing.as_ref().is_none_or(|listing| {
            listing.model != 0 && listing.quantity != 0 && listing.total_gold >= 0
                && listing.name.as_deref().is_none_or(|name| label(name, 120))
        })
    }

    pub(crate) fn record(self, db: &Connection, seller: StallSeller<'_>, id: Uuid, at: i64, balance_from_at: Option<i64>) -> Result<bool> {
        let inserted = db.execute(
            "INSERT INTO character_events(character,account,event_key,at,kind,game_locale)
             VALUES(?1,?2,?3,?4,'stall_sale',(SELECT latest->>'game_locale' FROM sroster_character WHERE id=?1))
             ON CONFLICT(character,event_key) DO NOTHING",
            params![seller.character, seller.account, id.to_string(), at],
        )?;
        if inserted == 0 {
            return Ok(false);
        }
        let event = db.last_insert_rowid();
        let listing = self.listing.as_ref();
        db.execute(
            "INSERT INTO stall_sales(event,slot,buyer,model,name,quantity,total_gold,sale_installation,sale_session,balance_from_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![event, self.slot, self.buyer, listing.map(|i| i.model),
                listing.and_then(|i| i.name.as_deref()), listing.map(|i| i.quantity), listing.map(|i| i.total_gold),
                seller.installation, seller.session, balance_from_at.filter(|anchor| (1..=at).contains(anchor))],
        )?;
        crate::alerts::event(db, event, "stall_sale")?;
        Ok(true)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AlchemyAttempt {
    slot: u8,
    success: bool,
    model: Option<u32>,
    stone: Option<AlchemyStone>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct AlchemyStone {
    kind: StoneKind,
    model: std::num::NonZeroU32,
    name: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum StoneKind { Magic, Attribute }

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DropItem {
    source: String,
    tid1: Option<u8>,
    tid2: Option<u8>,
    #[serde(default, deserialize_with = "crate::items::Facts::deserialize")]
    facts: Option<crate::items::Facts>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DropPickup {
    session: String,
    blue_options: u8,
}

impl DropItem {
    fn category(&self) -> Option<&'static str> {
        crate::items::equipment_category(self.tid1, self.tid2)
    }
}

fn watches_items(
    db: &Connection,
    character: i64,
    installation: i64,
    account: Option<i64>,
    session: &str,
) -> Result<bool> {
    let Some(account) = account else { return Ok(false); };
    Ok(db.prepare(
        "SELECT 1 FROM sroster_character c JOIN social_frames f ON f.character=c.id
         WHERE c.id=?1 AND f.installation=?2 AND f.account IS ?3 AND f.session=?4
           AND json_extract(c.latest,'$.item_watch_observation')=1"
    )?.exists(params![character, installation, account, session])?)
}

const PLUGIN_EVENTS: &[&str] = &[
    "game_disconnect",
    "back_in_game",
    "login_queue",
    "hunter",
    "thief",
    "death",
    "transport_death",
    "attack",
    "gm",
    "unique",
    "drop",
    "rare_drop",
    "alchemy",
    "alchemy_attempt",
    "private_message",
    "gm_message",
    "stall_sale",
    "party_loot",
    "item_trade",
    "item_pickup",
    "item_purchase",
    "level_up",
];
const SERVER_EVENTS: &[&str] = &[
    "offline",
    "observed_bot_stop",
    "first_report",
    "reconnected",
    "level_up",
    "level_down",
    "job_level_up",
    "job_level_down",
    "job_reset",
    "gold",
    "storage_deposit",
    "storage_withdrawal",
    "guild_storage_deposit",
    "guild_storage_withdrawal",
    "exchange_gold",
    "entitlement_ending",
    "bot_start",
    "bot_stop",
    crate::consignment::SALE_KIND,
];

pub(crate) fn admitted_at(db: &Connection, target: i64) -> Result<Option<i64>> {
    Ok(db.query_row(
        "SELECT a.admitted_at FROM sroster_character c LEFT JOIN character_admissions a
         ON a.owner=c.owner_id AND a.server=c.server AND a.name=c.name WHERE c.id=?1",
        [target],
        |r| r.get(0),
    )?)
}

pub async fn ingest(
    State(app): State<App>,
    headers: HeaderMap,
    Json(batch): Json<Batch>,
) -> Result<StatusCode> {
    let hash = installation_hash(&headers)?;
    let now = chrono::Utc::now().timestamp();
    if batch.events.len() > 128
        || batch.events.iter().any(|e| {
            !PLUGIN_EVENTS.contains(&e.kind.as_str())
                || e.death_recap.as_ref().is_some_and(|recap| e.kind != "death" || !recap.valid())
                || e.death_recap_potions.as_ref().is_some_and(|potions| e.death_recap.is_none() || !potions.valid())
                || e.death_recap_fatal_pvp.is_some_and(|state| {
                    e.death_recap.as_ref().is_none_or(|recap| !recap.valid_fatal_pvp(state))
                })
                || message_arrival(&e.kind) != e.message_session.is_some()
                || e.message_session.as_deref().is_some_and(|session| {
                    !crate::social::valid_session(session) || e.label.is_some() || e.amount.is_some()
                })
                || (e.kind == "stall_sale") != e.stall_sale.is_some()
                || (e.kind == "stall_sale") != e.sale_session.is_some()
                || (e.balance_from_at.is_some() && e.kind != "stall_sale")
                || e.sale_session.as_deref().is_some_and(|session| {
                    !crate::social::valid_session(session) || e.label.is_some() || e.amount.is_some()
                        || e.drop_item.is_some() || e.position.is_some()
                })
                || e.stall_sale.as_ref().is_some_and(|sale| !sale.valid())
                || (e.kind == "party_loot") != e.party_loot.is_some()
                || (e.kind == "party_loot") != e.party_loot_session.is_some()
                || e.party_loot_session.as_deref().is_some_and(|session| {
                    !crate::social::valid_session(session)
                        || !e.amount.is_some_and(|model| (1..=i64::from(u32::MAX)).contains(&model))
                })
                || e.party_loot.as_ref().is_some_and(|loot| !loot.valid())
                || item_acquisition(&e.kind) != e.acquisition_session.is_some()
                || e.acquisition_session.as_deref().is_some_and(|session| {
                    !crate::social::valid_session(session) || e.label.is_none()
                        || !e.amount.is_some_and(|model| (1..=i64::from(u32::MAX)).contains(&model))
                })
                || (e.kind == "level_up") != e.level_session.is_some()
                || e.level_session.as_deref().is_some_and(|session| {
                    !crate::social::valid_session(session) || e.label.is_some()
                        || !e.amount.is_some_and(|level| (1..=255).contains(&level))
                })
                || (matches!(e.kind.as_str(), "game_disconnect" | "back_in_game")
                    && (e.label.is_some() || e.amount.is_some()))
                || (e.kind == "login_queue"
                    && (e.reconnect_session.is_none() || e.label.is_some()
                        || !e.amount.is_some_and(|seconds| (0..=e.at).contains(&seconds))))
                || e.disconnect_session.as_deref().is_some_and(|session| {
                    e.kind != "game_disconnect" || !crate::social::valid_session(session)
                })
                || e.reconnect_session.as_deref().is_some_and(|session| {
                    !matches!(e.kind.as_str(), "back_in_game" | "login_queue")
                        || !crate::social::valid_session(session)
                })
                || e.pet_session.as_deref().is_some_and(|session| {
                    e.kind != "transport_death" || e.amount.is_some() || !crate::social::valid_session(session)
                })
                || e.drop_item.as_ref().is_some_and(|item| {
                    !matches!(e.kind.as_str(), "drop" | "rare_drop")
                        || item.source != "equipment"
                        || !e
                            .amount
                            .is_some_and(|model| (1..=i64::from(u32::MAX)).contains(&model))
                })
                || e.drop_pickup.as_ref().is_some_and(|pickup| {
                    !e.drop_item.as_ref().is_some_and(|item| item.tid1 == Some(1))
                        || !crate::social::valid_session(&pickup.session)
                })
                || e.drop_attributes.as_ref().is_some_and(|attributes| {
                    !crate::items::valid_blue_attributes(e.drop_pickup.as_ref().map(|pickup| pickup.blue_options), attributes)
                })
                || (e.drop_variance.is_some() && e.drop_pickup.is_none())
                || (e.kind == "alchemy_attempt") != e.alchemy_attempt.is_some()
                || e.alchemy_session.as_deref().is_some_and(|session| {
                    e.alchemy_attempt.is_none() || !crate::social::valid_session(session)
                })
                || e.position.as_ref().is_some_and(|position| !position.valid(&e.kind))
                || e.position_zone.as_deref().is_some_and(|zone| {
                    e.position.is_none() || !label(zone, 120)
                })
                || e.position_z.is_some_and(|z| e.position.is_none() || z.abs() > 1_000_000.)
                || e.alchemy_attempt.as_ref().is_some_and(|attempt| {
                    attempt.slot < 13 || attempt.model == Some(0)
                        || e.amount.is_some_and(|plus| !(0..=255).contains(&plus))
                        || attempt.stone.as_ref().is_some_and(|stone| {
                            attempt.slot > 111 || attempt.model.is_none() || attempt.success != e.amount.is_some()
                                || stone.name.as_deref().is_some_and(|name| !label(name, 120))
                        })
                })
                || e.at < now - 86400
                || e.at > now + 75
                || e.label.as_deref().is_some_and(|s| !label(s, 120))
                || e.amount.is_some_and(|n| n < 0)
        })
    {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid game events."));
    }
    let (changes, game_presence_changed) = app.db(move |db| {
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        // A disconnected character cannot send a fresh roster sample. Only a
        // disconnect may use an older timestamp, still matched to the latest
        // report for this exact publisher and character.
        let disconnect_only =
            !batch.events.is_empty() && batch.events.iter().all(|e| e.kind == "game_disconnect");
        let (target, installation, account) = if disconnect_only {
            batch.target.resolve_with_age(&tx, &hash, 86400)?
        } else {
            batch.target.resolve(&tx, &hash)?
        };
        // A phBot may retry events buffered while its character was awaiting review.
        let admitted_at = admitted_at(&tx, target)?;
        let game_locale: Option<i64> = tx.query_row(
            "SELECT latest->>'game_locale' FROM sroster_character WHERE id=?1",
            [target], |row| row.get(0),
        )?;
        let mut alchemy_changed = false;
        let mut uniques_changed = false;
        let mut overlay_changed = false;
        let mut map_events_changed = false;
        let mut history_changed = false;
        let mut gold_changed = false;
        let mut alerts_changed = false;
        let mut reminders_changed = false;
        let mut game_presence_changed = false;
        for e in batch.events {
            if admitted_at.is_some_and(|start| e.at < start) {
                continue;
            }
            if e.kind == "login_queue"
                && (account.is_none() || e.amount.is_some_and(|seconds| seconds < 60))
            {
                continue;
            }
            if let (Some(session), Some(level)) = (e.level_session.as_deref(), e.amount) {
                let journal = Journal { db: &tx, target, account, at: e.at };
                if let Some(recorded) = levels::callback(&journal, levels::Callback {
                    installation, report_at: batch.target.at, received: now, session, id: e.id, level,
                })? {
                    history_changed = true;
                    alerts_changed |= recorded.alert;
                }
                continue;
            }
            if let (Some(sale), Some(session)) = (e.stall_sale, e.sale_session.as_deref()) {
                if let Some(account) = account && tx.prepare(
                    "SELECT 1 FROM sroster_character c JOIN social_frames f ON f.character=c.id
                     WHERE c.id=?1 AND f.installation=?2 AND f.account IS ?3 AND f.session=?4
                       AND json_extract(c.latest,'$.stall_sale_observation')=1"
                )?.exists(params![target, installation, account, session])? {
                    let seller = StallSeller { character: target, installation, account, session };
                    let recorded = sale.record(&tx, seller, e.id, e.at, e.balance_from_at)?;
                    if recorded {
                        gold_changed |= crate::gold::stall::reconcile_late(&tx, seller, e.at, e.balance_from_at)?;
                    }
                    history_changed |= recorded;
                    alerts_changed |= recorded;
                }
                continue;
            }
            if let Some(session) = e.party_loot_session.as_deref()
                && (account.is_none() || !tx.prepare(
                    "SELECT 1 FROM sroster_character c JOIN social_frames f ON f.character=c.id
                     WHERE c.id=?1 AND f.installation=?2 AND f.account IS ?3 AND f.session=?4
                       AND json_extract(c.latest,'$.party_loot_observation')=1"
                )?.exists(params![target, installation, account, session])?) {
                continue;
            }
            if let Some(session) = e.acquisition_session.as_deref()
                && !watches_items(&tx, target, installation, account, session)? {
                continue;
            }
            let reconnect = e.reconnect_session.as_deref();
            if let Some(session) = e.alchemy_session.as_deref().or(e.pet_session.as_deref()).or(reconnect)
                && !tx.prepare(
                    "SELECT 1 FROM social_frames WHERE character=?1 AND installation=?2 AND account IS ?3 AND session=?4
                     AND (NOT ?5 OR game_disconnected_at IS NULL)",
                )?.exists(params![target, installation, account, session, reconnect.is_some()])? {
                continue;
            }
            let private_owner: Option<i64> = if let Some(session) = e.message_session.as_deref() {
                if e.at < now - 600 {
                    continue;
                }
                let owner = tx.query_row(
                    "SELECT c.owner_id FROM sroster_character c JOIN social_frames f ON f.character=c.id
                     WHERE c.id=?1 AND f.installation=?2 AND f.account IS ?3 AND f.session=?4
                       AND json_extract(c.latest,'$.message_alerts')=1",
                    params![target, installation, account, session], |r| r.get(0),
                ).optional()?;
                let Some(owner) = owner else { continue; };
                Some(owner)
            } else {
                None
            };
            let event_key = match reconnect {
                Some(session) => format!("presence:{}:{session}", e.kind),
                None => e.id.to_string(),
            };
            let disconnect = e.disconnect_session.as_deref();
            // Qualify the native transition before journaling or delivering it.
            // The immediate transaction keeps the UUID check and insert atomic.
            if let Some(session) = disconnect
                && !crate::social::observe_game_disconnect(&tx, target, installation, account, session, e.at, &event_key)?
            {
                continue;
            }
            let inserted = tx.execute(
                "INSERT INTO character_events(character,account,event_key,at,kind,label,amount,private_owner,game_locale)
                VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9) ON CONFLICT(character,event_key) DO NOTHING",
                params![
                    target,
                    account,
                    event_key,
                    e.at,
                    e.kind,
                    e.label,
                    e.amount,
                    private_owner,
                    game_locale
                ],
            )?;
            if inserted == 1 {
                history_changed |= e.kind != "no_progress";
                uniques_changed |= e.kind == "unique" && e.label.is_some();
                overlay_changed |= matches!(e.kind.as_str(), "drop" | "rare_drop" | "death");
                let id = tx.last_insert_rowid();
                if let Some(recap) = e.death_recap {
                    recap.with_context(e.death_recap_potions, e.death_recap_fatal_pvp)
                        .record(&tx, id, target, installation, account)?;
                }
                if let Some(session) = disconnect {
                    game_presence_changed = true;
                    crate::alerts::disconnects::attach(&tx, id, target, e.at, chrono::Utc::now().timestamp())?;
                    crate::chat::outgoing::cancel_disconnected(&tx, target, session)?;
                    crate::market::close_stall(&tx, target, installation, account)?;
                    crate::alerts::no_progress::clear(&tx, target)?;
                    crate::map::native::cancel_pending(&tx, target)?;
                    crate::map::radar::sampling::clear(&tx, target)?;
                }
                if let Some(position) = e.position {
                    position.save(&tx, id, installation, e.position_zone.as_deref(), e.position_z)?;
                    map_events_changed = true;
                }
                if let Some(item) = e.drop_item {
                    let category = item.category();
                    let mut facts = item.facts.map(|facts| json!(facts));
                    if let Some(pickup) = e.drop_pickup
                        && watches_items(&tx, target, installation, account, &pickup.session)? {
                        let facts = facts.get_or_insert_with(|| json!({}));
                        facts["blue_options"] = json!(pickup.blue_options);
                        if let Some(attributes) = e.drop_attributes.filter(|attributes| !attributes.is_empty()) {
                            facts["blue_attributes"] = json!(attributes);
                        }
                        if let Some(variance) = e.drop_variance {
                            let rolls = crate::items::equipment_rolls(item.tid2, variance);
                            if !rolls.is_empty() {
                                if let Some(raw) = e.drop_stat_values.as_ref() {
                                    let values = crate::items::instance_stat_values(raw, &rolls);
                                    if !values.is_empty() {
                                        facts["stat_values"] = json!(values);
                                    }
                                }
                                facts["stat_rolls"] = json!(rolls);
                            }
                        }
                    }
                    tx.execute(
                        "INSERT INTO drop_items(event,source,category,facts) VALUES(?1,?2,?3,?4)",
                        params![id, item.source, category, facts.map(|facts| facts.to_string())],
                    )?;
                }
                if let Some(attempt) = e.alchemy_attempt {
                    tx.execute("INSERT INTO alchemy_attempts(event,slot,success,model,stone) VALUES(?1,?2,?3,?4,?5)",
                        params![id, attempt.slot, attempt.success, attempt.model, attempt.stone.map(|s| json!(s).to_string())])?;
                    alchemy_changed = true;
                }
                if let Some(loot) = e.party_loot {
                    loot.record(&tx, id)?;
                }
                alerts_changed |= crate::alerts::event(&tx, id, &e.kind)?;
                reminders_changed |= crate::reminders::native_event(&tx, target, &e.kind, e.at, now)?;
            }
        }
        tx.commit()?;
        Ok(([
            alchemy_changed.then_some(Change::Alchemy(target)),
            uniques_changed.then_some(Change::ConsoleUniques(target)),
            overlay_changed.then_some(Change::OverlayEvent(target)),
            map_events_changed.then_some(Change::NewMapEvent),
            history_changed.then_some(Change::HistoryEvents(target)),
            gold_changed.then_some(Change::GoldWallet(target)),
            alerts_changed.then_some(Change::AlertInbox(None)),
            reminders_changed.then_some(Change::ReminderInbox(None)),
        ], game_presence_changed))
    })
    .await?;
    for change in changes.into_iter().flatten() {
        let _ = app.view_changes.send(change);
    }
    if game_presence_changed {
        app.notify();
    }
    Ok(StatusCode::NO_CONTENT)
}

pub fn command(db: &Connection, target: i64, id: &str, action: &str) -> Result<()> {
    let kind = match action {
        "start_bot" => "bot_start",
        "stop_bot" => "bot_stop",
        _ => return Ok(()),
    };
    db.execute(
        "INSERT INTO character_events(character,account,event_key,at,kind)
        SELECT ?3,a.account,?1,unixepoch(),?2 FROM command_accounts a WHERE a.command=?4
        ON CONFLICT(character,event_key) DO NOTHING",
        params![format!("command:{id}"), kind, target, id],
    )?;
    Ok(())
}
#[derive(Deserialize)]
pub struct Filter {
    range: Option<String>,
    kind: Option<String>,
    character: Option<i64>,
    q: Option<String>,
    before: Option<String>,
    item_type: Option<String>,
    item: Option<String>,
    mark: Option<Uuid>,
}
fn bad_filter() -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, "Invalid history filter.")
}

#[derive(Clone, Copy, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub(crate) enum AlchemyRange {
    #[serde(rename = "24h")]
    Day,
    #[serde(rename = "7d")]
    Week,
    #[serde(rename = "30d")]
    Month,
}

impl AlchemyRange {
    fn seconds(self) -> i64 {
        86400 * match self {
            Self::Day => 1,
            Self::Week => 7,
            Self::Month => 30,
        }
    }
}

fn window_expiry(at: i64, seconds: i64) -> i64 {
    // The event still belongs to the window in the cutoff second.
    at.saturating_add(seconds + 1)
}

pub(crate) fn alchemy_history_version(
    db: &Connection, viewer: i64, id: i64, range: AlchemyRange, now: i64,
) -> Result<Value> {
    let seconds = range.seconds();
    let (count, latest_id, oldest): (i64, Option<i64>, Option<i64>) = db.query_row(&format!(
        "SELECT count(e.id),max(e.id),min(e.at)
         FROM sroster_character c LEFT JOIN character_events e
           ON e.character=c.id AND e.kind='alchemy_attempt' AND e.at>=?3
           AND {EVENT_PRIVACY} AND {EVENT_ACCOUNT} AND (c.owner_id=?1 OR e.account IS c.account_id)
         WHERE c.id=?2 AND {VISIBLE} GROUP BY c.id"
    ), params![viewer, id, now - seconds], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    let expires_at = oldest.map(|at| window_expiry(at, seconds));
    Ok(json!({"count":count,"latest_id":latest_id,"expires_at":expires_at}))
}

pub(crate) fn journal_version(db: &Connection, viewer: i64, character: Option<i64>, deaths_only: bool) -> Result<Value> {
    let newest: Option<i64> = db.query_row(&format!(
        "SELECT max((
            SELECT e.id FROM character_events e
            WHERE e.character=c.id AND e.kind!='no_progress'
              AND (NOT ?3 OR e.kind='death')
              AND {EVENT_PRIVACY} AND {EVENT_ACCOUNT} AND (c.owner_id=?1 OR e.account IS c.account_id)
            ORDER BY e.id DESC LIMIT 1
        )) FROM sroster_character c WHERE {VISIBLE} AND (?2 IS NULL OR c.id=?2)"
    ), params![viewer,character,deaths_only], |row| row.get(0))?;
    Ok(json!({"latest_id":newest}))
}

pub(crate) fn stall_sales_version(db: &Connection, viewer: i64, character: i64) -> Result<Value> {
    let newest: Option<i64> = db.query_row(&format!("SELECT (
            SELECT max(e.id) FROM character_events e JOIN stall_sales s ON s.event=e.id
            WHERE e.character=c.id AND e.account IS c.account_id
        ) FROM sroster_character c WHERE {VISIBLE} AND c.id=?2"),
        params![viewer, character], |row| row.get(0))?;
    Ok(json!({"latest_id":newest}))
}

pub async fn list(
    State(app): State<App>,
    headers: HeaderMap,
    Query(f): Query<Filter>,
) -> Result<Json<Value>> {
    let user = auth::user(&app, &headers).await?;
    let now = chrono::Utc::now().timestamp();
    let period = match f.range.as_deref().unwrap_or("7d") {
        "24h" => Some(AlchemyRange::Day.seconds()),
        "7d" => Some(AlchemyRange::Week.seconds()),
        "30d" => Some(AlchemyRange::Month.seconds()),
        "all" => None,
        _ => return Err(bad_filter()),
    };
    let kind = f.kind.as_deref().unwrap_or("all");
    if kind != "all"
        && kind != "deaths"
        && kind != "drops"
        && kind != "equipment_drops"
        && kind != "connection"
        && kind != "levels"
        && kind != "messages"
        && !PLUGIN_EVENTS.contains(&kind)
        && !SERVER_EVENTS.contains(&kind)
    {
        return Err(bad_filter());
    }
    let item = f.item.as_deref().unwrap_or("").trim().to_owned();
    if item.chars().count() > 120
        || f.item_type
            .as_ref()
            .is_some_and(|s| !crate::items::CATEGORIES.contains(&s.as_str()))
        || ((f.item.is_some() || f.item_type.is_some())
            && !matches!(kind, "drops" | "equipment_drops" | "drop" | "rare_drop" | "party_loot"))
    {
        return Err(bad_filter());
    }
    let q = f.q.as_deref().unwrap_or("").trim().to_owned();
    if q.chars().count() > 120 {
        return Err(bad_filter());
    }
    let cursor = match f.before.as_deref() {
        None => (i64::MAX, i64::MAX),
        Some(v) => {
            let (t, i) = v.split_once('.').ok_or_else(bad_filter)?;
            (
                t.parse::<i64>().map_err(|_| bad_filter())?,
                i.parse::<i64>().map_err(|_| bad_filter())?,
            )
        }
    };
    let kind = kind.to_string();
    let deaths_only = kind == "death";
    let page_filter = if deaths_only { "AND e.kind='death'" } else { "AND (e.at,e.id)<(?3,?4)" };
    let default_search = (Search::new(&q, None), Search::new(&item, None));
    let turkish_search = (Search::new(&q, Some(TRSRO_LOCALE)), Search::new(&item, Some(TRSRO_LOCALE)));
    let sql=format!("SELECT e.id,e.at,{DROP_EVENT_KIND},e.label,e.amount,e.previous,c.id,c.name,c.server,t.elapsed,d.source,d.category,a.slot,a.success,d.facts,a.model,
        p.recipient,p.quantity,p.plus,p.category,a.stone,{},{},e.game_locale AS native_locale,
        r.event IS NOT NULL AS has_death_recap
        FROM character_events e JOIN sroster_character c ON c.id=e.character LEFT JOIN character_level_times t ON t.event=e.id LEFT JOIN drop_items d ON d.event=e.id
        LEFT JOIN alchemy_attempts a ON a.event=e.id
        LEFT JOIN stall_sales s ON s.event=e.id
        LEFT JOIN consignment_sales cs ON cs.event=e.id
        LEFT JOIN party_loot_receipts p ON p.event=e.id
        LEFT JOIN death_recaps r ON r.event=e.id AND e.account=c.account_id
        WHERE {VISIBLE} AND {EVENT_PRIVACY} AND (c.owner_id=?1 OR e.account IS c.account_id) AND e.kind!='no_progress'
        AND {EVENT_ACCOUNT}
        AND e.at>=?2 {page_filter}
        AND (?5 IS NULL OR c.id=?5) AND (?6='all' OR {DROP_EVENT_KIND}=?6 OR (?6='drops' AND e.kind IN ('drop','rare_drop','party_loot'))
        OR (?6='deaths' AND e.kind IN ('death','transport_death'))
        OR (?6='alchemy' AND e.kind='alchemy_attempt')
        OR (?6='messages' AND e.kind IN ('private_message','gm_message'))
        OR (?6='equipment_drops' AND d.source='equipment') OR (?6='levels' AND e.kind IN ('level_up','job_level_up')) OR (?6='connection' AND e.kind IN
        ('first_report','reconnected','offline','game_disconnect','back_in_game','login_queue','observed_bot_stop','bot_start','bot_stop')))
        AND (?8 IS NULL OR COALESCE(d.category,p.category)=?8)
        AND (?7 IS NULL OR (EXISTS(SELECT 1 FROM history_mark_targets mt WHERE mt.mark=?7
            AND mt.character=e.character AND mt.account IS e.account AND mt.account IS c.account_id)
            AND NOT EXISTS(SELECT 1 FROM history_mark_existing mx WHERE mx.mark=?7 AND mx.event=e.id)))
        ORDER BY e.at DESC,e.id DESC", StallSale::COLUMNS, crate::consignment::Sale::COLUMNS);
    let data=app.db(move|db|{
        let tx=db.transaction()?;
        let mark=f.mark.map(|id|id.to_string());
        let from=match &mark {Some(id)=>marks::start(&tx,user.id,id)?,None=>period.map_or(0, |seconds| now-seconds)};
        let mut stmt=tx.prepare(&sql)?;
        let mut rows=stmt.query(params![user.id,from,cursor.0,cursor.1,f.character,kind,mark,f.item_type])?;
        let mut events=Vec::new();
        let mut last=None;
        let mut next=None;
        let mut oldest_match = None;
        let mut total = deaths_only.then_some(0_u64);
        let mut oldest_counted = None;
        while let Some(row)=rows.next()?{
            let name:String=row.get(7)?;let category:String=row.get(2)?;let description:Option<String>=row.get(3)?;
            let stall_sale = StallSale::from_row(row, 21)?;
            let recipient: Option<String> = row.get(16)?;
            let stone = row.get::<_, Option<String>>(20)?.map(|raw| serde_json::from_str::<AlchemyStone>(&raw))
                .transpose().map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Alchemy material unavailable."))?;
            let (events_search, items_search) =
                if native_labels::search_locale(row.get("native_locale")?).is_some() {
                    &turkish_search
                } else {
                    &default_search
                };
            if !q.is_empty() {
                let search = format!("{} {} {} {} {} {} {}", name, category, description.as_deref().unwrap_or(""),
                    recipient.as_deref().unwrap_or(""),
                    stall_sale.as_ref().map_or("", |sale| sale.buyer.as_str()),
                    stall_sale.as_ref().and_then(|sale| sale.listing.as_ref()?.name.as_deref()).unwrap_or(""),
                    stone.as_ref().and_then(|material| material.name.as_deref()).unwrap_or(""));
                if !events_search.matches(Some(&search), Some(&category)) {
                    continue;
                }
            }
            let amount:Option<i64>=row.get(4)?;
            if !items_search.matches(description.as_deref(), None)
                && !amount.is_some_and(|n| n.to_string()==item) {continue;}
            let at: i64 = row.get(1)?;
            let id: i64 = row.get(0)?;
            if let Some(count) = total.as_mut() {
                *count += 1;
                oldest_counted = Some(at);
                if (at, id) >= cursor {
                    continue;
                }
            }
            // The lookahead row may expire first and remove the next-page cursor.
            if next.is_none() {
                oldest_match = Some(at);
            }
            if events.len() == 50 {
                if next.is_none() {
                    next = last.take();
                }
                if total.is_none() {
                    break;
                }
                continue;
            }
            last=Some(format!("{at}.{id}"));
            let source:Option<String>=row.get(10)?;
            let item_type:Option<String>=row.get(11)?;
            let attempt:Option<u8>=row.get(12)?;
            let success:Option<bool>=row.get(13)?;
            let facts = row.get::<_, Option<String>>(14)?.map(|raw| serde_json::from_str::<Value>(&raw))
                .transpose().map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Item details unavailable."))?;
            let model:Option<u32>=row.get(15)?;
            let alchemy_attempt = attempt.zip(success).map(|(slot, success)| {
                let mut attempt = json!({"slot":slot,"success":success});
                if let Some(model) = model { attempt["model"] = json!(model); }
                if let Some(stone) = stone { attempt["stone"] = json!(stone); }
                attempt
            });
            let drop_item = source.map(|source| {
                let mut item = json!({"source":source,"category":item_type});
                if let Some(facts) = facts { item["facts"] = facts; }
                item
            });
            let party_loot = if let Some(recipient) = recipient {
                Some(json!({"recipient":recipient,"quantity":row.get::<_,Option<u16>>(17)?,
                    "plus":row.get::<_,Option<u8>>(18)?,"category":row.get::<_,Option<String>>(19)?}))
            } else { None };
            let consignment_sale = crate::consignment::Sale::from_row(row, description.clone())?;
            let mut entry = json!({"id":id,"at":at,"kind":category,"label":description,"amount":amount,"drop_item":drop_item,
                "party_loot":party_loot,
                "alchemy_attempt":alchemy_attempt,"stall_sale":stall_sale.as_ref().map(StallSale::view),
                "previous":row.get::<_,Option<i64>>(5)?,"elapsed_seconds":row.get::<_,Option<i64>>(9)?,"character_id":row.get::<_,i64>(6)?,"character":name,"server":row.get::<_,String>(8)?});
            if let Some(sale) = consignment_sale {
                entry["consignment_sale"] = json!(sale);
            }
            if deaths_only && row.get::<_, bool>("has_death_recap")? {
                entry["has_death_recap"] = json!(true);
            }
            events.push(entry);
        }
        let expires_at = if mark.is_none() {
            oldest_counted.or(oldest_match).zip(period).map(|(at, seconds)| window_expiry(at, seconds))
        } else { None };
        let mut page = json!({"events":events,"next":next,"now":now,"expires_at":expires_at});
        if let Some(total) = total {
            page["total"] = json!(total);
        }
        Ok(page)
    }).await?;
    Ok(Json(data))
}

#[cfg(test)]
mod tests;
