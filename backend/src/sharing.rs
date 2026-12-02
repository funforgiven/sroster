use crate::{
    alerts,
    auth,
    commands,
    containers::{BAG_SLOT_LIMIT, BAG_START, JOB_SLOT},
    db::{ApiError, App, Result},
    item_cards::art::{self, Art},
    live::Change,
    map::native as native_routes,
    roster::{GAME_DISCONNECTED_AT, INSTALLATION_ACTIVE, ONLINE_SECONDS},
    telemetry::{hex_revision, label},
};
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    response::Response,
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeSet, time::Instant};
#[cfg(test)]
mod all_accounts_tests;
pub mod received;
pub(crate) mod permissions;
pub(crate) mod public_live;
pub(crate) mod recipients;

const SECTIONS: [&str; 5] = ["equipment", "worn", "location", "inventory", "activity"];
fn missing() -> ApiError {
    ApiError(StatusCode::NOT_FOUND, "Resource unavailable.")
}

pub(crate) fn link_snapshot(db: &Connection, owner: i64, character: i64) -> Result<Value> {
    db.query_row(
        "SELECT 1 FROM sroster_character WHERE id=?1 AND owner_id=?2",
        params![character, owner], |_| Ok(()),
    )?;
    let mut statement = db.prepare(
        "SELECT id,label,sections,unixepoch(revoked_at)
         FROM sroster_publiclink WHERE character_id=?1 ORDER BY id",
    )?;
    let links = statement.query_map([character], |row| {
        let sections: String = row.get(2)?;
        Ok(json!({
            "id": row.get::<_, i64>(0)?,
            "label": row.get::<_, String>(1)?,
            "sections": serde_json::from_str::<Vec<String>>(&sections).unwrap_or_default(),
            "revoked_at": row.get::<_, Option<i64>>(3)?,
        }))
    })?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(json!({"available_sections": SECTIONS, "links": links}))
}

pub async fn list_links(
    State(app): State<App>,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> Result<Json<Value>> {
    let owner = auth::user(&app, &headers).await?.id;
    app.db(move |db| {
        let tx = db.transaction()?;
        link_snapshot(&tx, owner, id).map(Json)
    }).await
}
#[derive(Deserialize)]
pub struct LinkRequest {
    label: String,
    #[serde(default)]
    sections: BTreeSet<String>,
}
pub async fn issue_link(
    State(app): State<App>,
    Path(id): Path<i64>,
    headers: HeaderMap,
    Json(req): Json<LinkRequest>,
) -> Result<(StatusCode, Json<Value>)> {
    let u = auth::writer(&app, &headers).await?;
    if !label(&req.label, 80) || req.sections.iter().any(|s| !SECTIONS.contains(&s.as_str())) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Enter a name and valid link sections.",
        ));
    }
    let token = auth::random();
    let hash = auth::digest(&token);
    let link=app.db(move|db|{
        let inserted=db.execute("INSERT INTO sroster_publiclink (character_id,digest,label,sections,created_at)
            SELECT id,?1,?2,?3,CURRENT_TIMESTAMP FROM sroster_character WHERE id=?4 AND owner_id=?5",
            params![hash,req.label.trim(),json!(req.sections).to_string(),id,u.id])?;
        if inserted==0{return Err(missing())}
        Ok(db.last_insert_rowid())
    }).await?;
    let _ = app.view_changes.send(Change::PublicProfileLink(link, id));
    Ok((
        StatusCode::CREATED,
        Json(json!({"id":link,"url":format!("{}/shared/#{token}",app.origin)})),
    ))
}
pub async fn revoke_link(
    State(app): State<App>,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> Result<StatusCode> {
    let u = auth::writer(&app, &headers).await?;
    let character = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let character: i64 = tx.query_row(
            "UPDATE sroster_publiclink SET revoked_at=coalesce(revoked_at,CURRENT_TIMESTAMP) WHERE id=?1
             AND character_id IN (SELECT id FROM sroster_character WHERE owner_id=?2) RETURNING character_id",
            params![id, u.id], |row| row.get(0),
        )?;
        tx.commit()?;
        Ok(character)
    }).await?;
    let _ = app.view_changes.send(Change::PublicProfileLink(id, character));
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SectionSetting {
    included: bool,
}

pub async fn set_link_section(
    State(app): State<App>,
    Path((id, section)): Path<(i64, String)>,
    headers: HeaderMap,
    Json(setting): Json<SectionSetting>,
) -> Result<StatusCode> {
    let owner = auth::writer(&app, &headers).await?;
    if !SECTIONS.contains(&section.as_str()) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Unknown public section."));
    }
    let character = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (raw, character): (String, i64) = tx.query_row(
            "SELECT l.sections,l.character_id FROM sroster_publiclink l
             JOIN sroster_character c ON c.id=l.character_id
             WHERE l.id=?1 AND c.owner_id=?2 AND l.revoked_at IS NULL",
            params![id, owner.id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        let mut selected: BTreeSet<String> = serde_json::from_str(&raw).map_err(|_| missing())?;
        if setting.included {
            selected.insert(section);
        } else {
            selected.remove(&section);
        }
        tx.execute(
            "UPDATE sroster_publiclink SET sections=?2 WHERE id=?1",
            params![id, json!(selected).to_string()],
        )?;
        tx.commit()?;
        Ok(character)
    })
    .await?;
    let _ = app.view_changes.send(Change::PublicProfileLink(id, character));
    Ok(StatusCode::NO_CONTENT)
}

fn fields(source: &Value, names: &[&str]) -> Value {
    let mut safe = json!({});
    for &name in names {
        if let Some(v) = source.get(name) {
            safe[name] = v.clone();
        }
    }
    safe
}

fn public_items(raw: Option<String>, includes_slot: impl Fn(u64) -> bool, art: Option<(&Art, &str)>) -> Result<Value> {
    let Some(raw) = raw else { return Ok(Value::Null) };
    let items: Value = serde_json::from_str(&raw).map_err(|_| missing())?;
    let Some(items) = items.as_array() else { return Ok(Value::Null) };
    let mut rows: Vec<_> = items.iter().filter_map(|item| {
        let slot = item["slot"].as_u64().filter(|&slot| includes_slot(slot))?;
        let mut row = fields(item, &["slot", "name", "quantity", "plus", "durability"]);
        if let Some((art, server)) = art
            && let Some(model) = item["model"].as_u64().and_then(|id| u32::try_from(id).ok())
            && let Some(key) = art.key(server, model, item["code"].as_str(), item["name"].as_str(), true)
        {
            row["icon"] = json!(key);
        }
        Some((slot, row))
    }).collect();
    rows.sort_unstable_by_key(|(slot, _)| *slot);
    Ok(json!(rows.into_iter().map(|(_, row)| row).collect::<Vec<_>>()))
}

fn public_inventory(db: &Connection, character: i64, art: Option<(&Art, &str)>) -> Result<(Value, Option<i64>)> {
    let (raw, expires) = db.query_row(
        "SELECT items,CASE WHEN live=1 THEN at+?2 END FROM current_carried_inventory WHERE character=?1",
        params![character, crate::containers::live::FRESH_SECONDS],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let slots = u64::from(BAG_START)..u64::from(BAG_SLOT_LIMIT);
    Ok((public_items(raw, |slot| slots.contains(&slot), art)?, expires))
}

fn public_worn(db: &Connection, character: i64, include_saved: bool, art: Option<(&Art, &str)>) -> Result<(Value, Option<i64>)> {
    let (raw, expires) = db.query_row(
        "SELECT CASE WHEN l.character IS NOT NULL THEN json_extract(l.contents,'$.items')
                     WHEN json_extract(d.contents,'$.size')=?3 THEN json_extract(d.contents,'$.items') END,
                l.at+?2
         FROM sroster_character c
         LEFT JOIN current_live_inventory l ON l.character=c.id AND l.kind='equipment'
         LEFT JOIN inventory_containers d ON ?4 AND d.character=c.id AND d.kind='equipment' AND d.at=c.reported_at
           AND d.installation=c.installation_id AND d.account IS c.account_id
         WHERE c.id=?1",
        params![character, crate::containers::live::FRESH_SECONDS, BAG_START, include_saved],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    Ok((public_items(raw, |slot| slot < u64::from(BAG_START) && slot != u64::from(JOB_SLOT), art)?, expires))
}

fn equipment_summary(report: &Value, current: Option<&[Value]>) -> Value {
    const WEAPON_SLOT: u64 = 6;
    const OFF_HAND_SLOT: u64 = 7;
    let Some(items) = current else {
        return fields(report, &["weapon", "shield", "durability"]);
    };
    let hand = |slot: u64| {
        let item = items.iter().find(|item| item["slot"].as_u64() == Some(slot))?;
        let name = item["name"].as_str()?;
        Some(match item["plus"].as_u64().filter(|&plus| plus > 0) {
            Some(plus) => format!("{name} +{plus}"),
            None => name.to_owned(),
        })
    };
    // The legacy PartyStats summary uses the first eight equipment slots.
    let durability = items.iter()
        .filter(|item| item["slot"].as_u64().is_some_and(|slot| slot <= OFF_HAND_SLOT))
        .filter_map(|item| item["durability"].as_u64())
        .min();
    json!({"weapon":hand(WEAPON_SLOT),"shield":hand(OFF_HAND_SLOT),"durability":durability})
}

fn public_digest(token: &str) -> Result<String> {
    (token.len() == 43 && token.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')))
        .then(|| auth::digest(token)).ok_or_else(missing)
}

fn public_request_digest(headers: &HeaderMap) -> Result<String> {
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.strip_prefix("Bearer "))
        .ok_or_else(missing)?;
    public_digest(token)
}

pub async fn public_profile(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    Ok(Json(public_snapshot(&app, public_request_digest(&headers)?).await?.data))
}

pub async fn public_profile_icon(State(app): State<App>, Path(key): Path<String>, headers: HeaderMap) -> Result<Response> {
    let art = app.item_art.as_ref().filter(|_| hex_revision(&key)).ok_or_else(missing)?;
    let snapshot = public_snapshot(&app, public_request_digest(&headers)?).await?;
    let visible = ["inventory", "worn"].into_iter().any(|section| {
        snapshot.data["sections"][section].as_array().is_some_and(|items|
            items.iter().any(|item| item["icon"].as_str() == Some(key.as_str())))
    });
    if !visible {
        return Err(missing());
    }
    Ok(art::response(art.read(&key).await.ok_or_else(missing)?))
}

struct PublicSnapshot {
    link: i64,
    character: i64,
    next_change: Option<i64>,
    measurement_expiry: Option<Instant>,
    data: Value,
}

async fn public_snapshot(app: &App, digest: String) -> Result<PublicSnapshot> {
    let measurements = app.live_measurements.clone();
    let art = app.item_art.clone();
    app.db(move |db| {
        let tx = db.transaction()?;
        let (link, character, name, server, raw, selected, last_report, now, publisher_connected) = tx.query_row(
            &format!("SELECT l.id,c.id,c.name,c.server,c.latest,l.sections,unixepoch(c.received_at),unixepoch(),
                    {INSTALLATION_ACTIVE} AND {GAME_DISCONNECTED_AT} IS NULL
             FROM sroster_publiclink l JOIN sroster_character c ON c.id=l.character_id
             WHERE l.digest=?1 AND l.revoked_at IS NULL"),
            [digest],
            |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?,
                r.get::<_, String>(4)?, r.get::<_, String>(5)?, r.get::<_, i64>(6)?, r.get::<_, i64>(7)?,
                r.get::<_, bool>(8)?)),
        )?;
        let source: Value = serde_json::from_str(&raw).map_err(|_| missing())?;
        let selected: Vec<String> = serde_json::from_str(&selected).map_err(|_| missing())?;
        let art = art.as_deref().map(|art| (art, server.as_str()));
        let shares_equipment = selected.iter().any(|section| section == "equipment");
        let shares_worn = selected.iter().any(|section| section == "worn");
        let sighting = if selected.iter().any(|section| matches!(section.as_str(), "location" | "activity")) {
            measurements.current_training_sighting(&tx, character, &source)?
        } else {
            None
        };
        let offline_at = last_report + ONLINE_SECONDS + 1;
        let mut next_change = None;
        let mut measurement_expiry = None;
        let level = if let Some((level, expires)) = measurements.current_character_level(&tx, character)? {
            next_change = Some(offline_at);
            measurement_expiry = Some(expires);
            json!(level)
        } else {
            source["level"].clone()
        };
        let mut sections = json!({});
        for section in selected {
            sections[&section] = match section.as_str() {
                "location" => {
                    let current = sighting.as_ref().filter(|sighting| sighting.point.is_some() || !sighting.can_use_report);
                    if let Some(sighting) = current {
                        measurement_expiry = measurement_expiry.into_iter().chain([sighting.expires]).min();
                        let mut location = sighting.point.map_or_else(|| json!({}), |point| json!({"x":point.x,"y":point.y}));
                        let zone = sighting.zone.as_deref()
                            .or_else(|| source["zone"].as_str().filter(|_| sighting.can_use_report));
                        if let Some(zone) = zone {
                            location["zone"] = json!(zone);
                        }
                        location
                    } else {
                        fields(&source, &["zone", "x", "y"])
                    }
                }
                "activity" => {
                    let mut activity = fields(&source, &["xp_rate", "mobs"]);
                    let online = now < offline_at && publisher_connected;
                    activity["online"] = json!(online);
                    if online {
                        next_change = next_change.into_iter().chain([offline_at]).min();
                        if let Some(sighting) = sighting.as_ref().filter(|sighting| {
                            sighting.monsters.is_some() || !sighting.can_use_report
                        }) {
                            activity["mobs"] = sighting.monsters.clone().unwrap_or(Value::Null);
                            measurement_expiry = measurement_expiry.into_iter().chain([sighting.expires]).min();
                        }
                    }
                    activity
                }
                "inventory" => {
                    let (items, expires) = public_inventory(&tx, character, art)?;
                    next_change = next_change.into_iter().chain(expires.map(|at| at.min(offline_at))).min();
                    items
                }
                _ => continue,
            };
        }
        if shares_equipment || shares_worn {
            let worn_art = if shares_worn { art } else { None };
            let (items, expires) = public_worn(&tx, character, shares_worn, worn_art)?;
            next_change = next_change.into_iter().chain(expires.map(|at| at.min(offline_at))).min();
            if shares_equipment {
                let current = items.as_array().filter(|_| expires.is_some()).map(Vec::as_slice);
                sections["equipment"] = equipment_summary(&source, current);
            }
            if shares_worn {
                sections["worn"] = items;
            }
        }
        let data = json!({
            "character":{"name":name,"server":server,"level":level,"role":source["role"]},
            "sections":sections
        });
        Ok(PublicSnapshot { link, character, next_change, measurement_expiry, data })
    }).await
}

pub async fn list_grants(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let owner = auth::user(&app, &headers).await?.id;
    let data = app.db(move |db| {
        let tx = db.transaction()?;
        outgoing_snapshot(&tx, owner)
    }).await?;
    Ok(Json(data))
}

pub(crate) fn outgoing_snapshot(db: &Connection, owner: i64) -> Result<Value> {
    let mut query = db.prepare(
        "SELECT id,name,server FROM sroster_character WHERE owner_id=?1 ORDER BY server,name",
    )?;
    let characters = query.query_map([owner], |r| Ok(json!({
        "id":r.get::<_,i64>(0)?,"name":r.get::<_,String>(1)?,"server":r.get::<_,String>(2)?,
    })))?.collect::<rusqlite::Result<Vec<_>>>()?;
    let mut query = db.prepare(
        "SELECT a.id,a.server,(SELECT json_group_array(name) FROM (SELECT name FROM sroster_character c
           WHERE c.account_id=a.id AND c.owner_id=a.owner_id ORDER BY name))
         FROM sroster_gameaccount a WHERE a.owner_id=?1 ORDER BY a.id",
    )?;
    let accounts = query.query_map([owner], |r| Ok(json!({
        "id":r.get::<_,i64>(0)?,"server":r.get::<_,String>(1)?,
        "characters":serde_json::from_str::<Vec<String>>(&r.get::<_,String>(2)?).unwrap_or_default(),
    })))?.collect::<rusqlite::Result<Vec<_>>>()?;
    let mut query = db.prepare(
        "SELECT g.id,coalesce(n.nickname,p.display_name),g.access,g.character_id,g.account_id,e.expires_at,
                coalesce(e.expires_at<=unixepoch(),0),g.permissions
         FROM sroster_friendgrant g
         LEFT JOIN friend_grant_expirations e ON e.grant_id=g.id
         JOIN sroster_player p ON p.id=g.grantee_id LEFT JOIN player_nicknames n ON n.player=p.id
         LEFT JOIN sroster_character c ON c.id=g.character_id
         LEFT JOIN sroster_gameaccount a ON a.id=g.account_id
         WHERE c.owner_id=?1 OR a.owner_id=?1 OR g.all_accounts_owner=?1 ORDER BY g.id",
    )?;
    let grants = query.query_map([owner], |r| {
        let character: Option<i64> = r.get(3)?;
        let account: Option<i64> = r.get(4)?;
        let scope = match (character, account) {
            (Some(_), _) => "character",
            (_, Some(_)) => "account",
            _ => "all_accounts",
        };
        Ok(json!({
            "id":r.get::<_,i64>(0)?,"recipient":r.get::<_,String>(1)?,"access":r.get::<_,String>(2)?,
            "scope":scope,"target":character.or(account),"expires_at":r.get::<_,Option<i64>>(5)?,"expired":r.get::<_,bool>(6)?,
            "permissions":serde_json::from_str::<Vec<String>>(&r.get::<_,String>(7)?).unwrap_or_default(),
        }))
    })?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(json!({"grants":grants,"characters":characters,"accounts":accounts}))
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    Account,
    Character,
    AllAccounts,
}
#[derive(Deserialize)]
pub struct GrantRequest {
    friend_code: Option<String>,
    recipient_review: Option<String>,
    scope: Scope,
    access: String,
    #[serde(default)]
    permissions: BTreeSet<String>,
    targets: BTreeSet<i64>,
    #[serde(default)]
    confirm_all_accounts: bool,
    #[serde(default)]
    duration_seconds: DurationChange,
}

#[derive(Default)]
enum DurationChange {
    #[default]
    Keep,
    Set(Option<i64>),
}

impl<'de> Deserialize<'de> for DurationChange {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        Ok(Self::Set(Option::<i64>::deserialize(deserializer)?))
    }
}

pub async fn grant(
    State(app): State<App>,
    headers: HeaderMap,
    Json(req): Json<GrantRequest>,
) -> Result<StatusCode> {
    let u = auth::writer(&app, &headers).await?;
    let all_accounts = matches!(req.scope, Scope::AllAccounts);
    if !["read", "play"].contains(&req.access.as_str())
        || (!req.permissions.is_empty() && req.access != "read")
        || req.permissions.iter().any(|permission| !permissions::ALL.contains(&permission.as_str()))
        || req.targets.is_empty() != all_accounts
        || req.confirm_all_accounts != all_accounts
        || req.targets.len() > 100
        || req.targets.iter().any(|id| *id <= 0)
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Select valid targets and access. Confirm a grant to all current and future accounts explicitly.",
        ));
    }
    if let DurationChange::Set(Some(seconds)) = req.duration_seconds
        && !(1..=30 * 86400).contains(&seconds)
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Choose a duration of up to 30 days.",
        ));
    }
    let cancelled = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let friend = recipients::resolve(&tx, &u, req.friend_code.as_deref(), req.recipient_review.as_deref())?;
        // Renewing an expired grant must not revive pending work.
        let mut cancelled = commands::cancel_without_grant(&tx, u.id, friend)?;
        native_routes::cancel_without_access(&tx, u.id, friend)?;
        alerts::cancel_without_grant(&tx, u.id, friend)?;
        let (source, column) = match req.scope {
            Scope::Account => ("sroster_gameaccount", "account_id"),
            Scope::Character => ("sroster_character", "character_id"),
            Scope::AllAccounts => (
                "(SELECT id,id AS owner_id FROM sroster_player)",
                "all_accounts_owner",
            ),
        };
        let sql = format!(
            "INSERT INTO sroster_friendgrant(grantee_id,{column},access,permissions)
            SELECT ?1,id,?2,?5 FROM {source} WHERE id=?3 AND owner_id=?4
            ON CONFLICT(grantee_id,{column}) DO UPDATE SET access=excluded.access,permissions=excluded.permissions RETURNING id"
        );
        let permissions = json!(req.permissions).to_string();
        let now = chrono::Utc::now().timestamp();
        let target_ids = if all_accounts {
            BTreeSet::from([u.id])
        } else {
            req.targets
        };
        for id in target_ids {
            let grant: i64 = tx
                .query_row(&sql, params![friend, req.access, id, u.id, permissions], |row| {
                    row.get(0)
                })
                .optional()?
                .ok_or_else(missing)?;
            match req.duration_seconds {
                DurationChange::Set(Some(seconds)) => {
                    tx.execute(
                        "INSERT INTO friend_grant_expirations(grant_id,expires_at) VALUES(?1,?2)
                        ON CONFLICT(grant_id) DO UPDATE SET expires_at=excluded.expires_at",
                        params![grant, now + seconds],
                    )?;
                }
                DurationChange::Set(None) => {
                    tx.execute(
                        "DELETE FROM friend_grant_expirations WHERE grant_id=?1",
                        [grant],
                    )?;
                }
                DurationChange::Keep => {}
            }
        }
        cancelled.extend(commands::cancel_without_grant(&tx, u.id, friend)?);
        native_routes::cancel_without_access(&tx, u.id, friend)?;
        tx.commit()?;
        Ok(cancelled)
    })
    .await?;
    app.notify();
    commands::publish_grant_cancellations(&app, cancelled);
    Ok(StatusCode::NO_CONTENT)
}
pub async fn revoke_grant(
    State(app): State<App>,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> Result<StatusCode> {
    let u = auth::writer(&app, &headers).await?;
    let cancelled = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let friend: i64 = tx.query_row(
            "DELETE FROM sroster_friendgrant WHERE id=?1 AND (character_id IN
            (SELECT id FROM sroster_character WHERE owner_id=?2) OR account_id IN (SELECT id FROM sroster_gameaccount WHERE owner_id=?2)
            OR all_accounts_owner=?2) RETURNING grantee_id",
            params![id, u.id], |row| row.get(0),
        )?;
        let cancelled = commands::cancel_without_grant(&tx, u.id, friend)?;
        native_routes::cancel_without_access(&tx, u.id, friend)?;
        alerts::cancel_without_grant(&tx, u.id, friend)?;
        tx.commit()?;
        Ok(cancelled)
    }).await?;
    app.notify();
    commands::publish_grant_cancellations(&app, cancelled);
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests;
