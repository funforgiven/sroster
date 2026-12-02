use crate::{
    auth,
    containers::{BAG_SLOT_LIMIT, BAG_START},
    db::{ApiError, App, Result},
    roster::ONLINE_SECONDS,
    telemetry::label,
};
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;
#[cfg(test)]
mod all_accounts_tests;
pub mod received;
pub(crate) mod permissions;
pub(crate) mod recipients;

const SECTIONS: [&str; 4] = ["equipment", "location", "inventory", "activity"];
fn missing() -> ApiError {
    ApiError(StatusCode::NOT_FOUND, "Resource unavailable.")
}

pub async fn list_links(
    State(app): State<App>,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> Result<Json<Value>> {
    let u = auth::user(&app, &headers).await?;
    Ok(Json(app.db(move|db|{
        db.query_row("SELECT id FROM sroster_character WHERE id=?1 AND owner_id=?2",params![id,u.id],|_|Ok(()))?;
        let mut stm=db.prepare("SELECT id,label,sections,unixepoch(revoked_at) FROM sroster_publiclink WHERE character_id=?1 ORDER BY id")?;
        let rows=stm.query_map([id],|r|{
            let sections:String=r.get(2)?;
            Ok(json!({"id":r.get::<_,i64>(0)?,"label":r.get::<_,String>(1)?,
                "sections":serde_json::from_str::<Vec<String>>(&sections).unwrap_or_default(),"revoked_at":r.get::<_,Option<i64>>(3)?}))
        })?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(json!({"available_sections":SECTIONS,"links":rows}))
    }).await?))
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
    app.db(move|db|{
        if db.execute("UPDATE sroster_publiclink SET revoked_at=coalesce(revoked_at,CURRENT_TIMESTAMP) WHERE id=?1
            AND character_id IN (SELECT id FROM sroster_character WHERE owner_id=?2)",params![id,u.id])?==0{return Err(missing())}
        Ok(())
    }).await?;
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
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let raw: String = tx.query_row(
            "SELECT l.sections FROM sroster_publiclink l
             JOIN sroster_character c ON c.id=l.character_id
             WHERE l.id=?1 AND c.owner_id=?2 AND l.revoked_at IS NULL",
            params![id, owner.id],
            |row| row.get(0),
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
        Ok(StatusCode::NO_CONTENT)
    })
    .await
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

fn public_inventory(db: &Connection, character: i64, fallback: &Value) -> Result<Value> {
    // A durable container can outlast a later report that omitted its bag.
    let stored: Option<Option<String>> = db.query_row(
        "SELECT b.contents FROM inventory_display_containers b JOIN sroster_character c
           ON c.id=b.character AND c.installation_id=b.installation AND c.account_id IS b.account
         WHERE c.id=?1 AND b.kind='carried' AND (b.live=1 OR b.at=c.reported_at)",
        [character],
        |row| row.get(0),
    ).optional()?;
    let contents = match stored {
        None => None,
        Some(None) => return Ok(Value::Null),
        Some(Some(raw)) => Some(serde_json::from_str::<Value>(&raw).map_err(|_| missing())?),
    };
    let items = contents.as_ref().map_or(fallback, |contents| &contents["items"]);
    let Some(items) = items.as_array() else { return Ok(Value::Null) };
    let slots = u64::from(BAG_START)..u64::from(BAG_SLOT_LIMIT);
    let mut rows: Vec<_> = items.iter().filter_map(|item| {
        let slot = item["slot"].as_u64().filter(|slot| slots.contains(slot))?;
        let row = fields(item, &["slot", "name", "quantity", "plus", "durability"]);
        Some((slot, row))
    }).collect();
    rows.sort_unstable_by_key(|(slot, _)| *slot);
    Ok(json!(rows.into_iter().map(|(_, row)| row).collect::<Vec<_>>()))
}

pub async fn public_profile(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let hash = headers
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.strip_prefix("Bearer "))
        .filter(|s| s.len() == 43 && s.is_ascii())
        .map(auth::digest)
        .ok_or_else(missing)?;
    Ok(Json(app.db(move|db|{
        let tx = db.transaction()?;
        let (id,name,server,raw,selected,age):(i64,String,String,String,String,i64)=tx.query_row("SELECT c.id,c.name,c.server,c.latest,l.sections,
            unixepoch()-unixepoch(c.received_at) FROM sroster_publiclink l JOIN sroster_character c ON c.id=l.character_id
            WHERE l.digest=?1 AND l.revoked_at IS NULL",[hash],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?)))?;
        let source:Value=serde_json::from_str(&raw).map_err(|_|missing())?;
        let selected:Vec<String>=serde_json::from_str(&selected).map_err(|_|missing())?;
        let mut sections=json!({});
        for section in selected {
            sections[&section]=match section.as_str(){
                "equipment"=>fields(&source,&["weapon","shield","durability"]),
                "location"=>fields(&source,&["zone","x","y"]),
                "activity"=>{let mut s=fields(&source,&["xp_rate","mobs"]);s["online"]=json!(age<=ONLINE_SECONDS);s},
                "inventory"=>public_inventory(&tx, id, &source["inventory"])?,
                _=>continue,
            };
        }
        Ok(json!({"character":{"name":name,"server":server,"level":source["level"],"role":source["role"]},"sections":sections}))
    }).await?))
}

pub async fn list_grants(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let u = auth::user(&app, &headers).await?;
    Ok(Json(app.db(move|db|{
        let mut cs=db.prepare("SELECT id,name,server FROM sroster_character WHERE owner_id=?1 ORDER BY server,name")?;
        let characters=cs.query_map([u.id],|r|Ok(json!({"id":r.get::<_,i64>(0)?,"name":r.get::<_,String>(1)?,"server":r.get::<_,String>(2)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let mut acc=db.prepare("SELECT a.id,a.server,(SELECT json_group_array(name) FROM (SELECT name FROM sroster_character c
            WHERE c.account_id=a.id ORDER BY name)) FROM sroster_gameaccount a WHERE a.owner_id=?1 ORDER BY a.id")?;
        let accounts=acc.query_map([u.id],|r|Ok(json!({"id":r.get::<_,i64>(0)?,"server":r.get::<_,String>(1)?,
            "characters":serde_json::from_str::<Vec<String>>(&r.get::<_,String>(2)?).unwrap_or_default()})))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let mut gs=db.prepare("SELECT g.id,coalesce(n.nickname,p.display_name),g.access,g.character_id,g.account_id,e.expires_at,
            coalesce(e.expires_at<=unixepoch(),0),g.permissions FROM sroster_friendgrant g
            LEFT JOIN friend_grant_expirations e ON e.grant_id=g.id
            JOIN sroster_player p ON p.id=g.grantee_id LEFT JOIN player_nicknames n ON n.player=p.id
            LEFT JOIN sroster_character c ON c.id=g.character_id
            LEFT JOIN sroster_gameaccount a ON a.id=g.account_id
            WHERE c.owner_id=?1 OR a.owner_id=?1 OR g.all_accounts_owner=?1 ORDER BY g.id")?;
        let grants=gs.query_map([u.id],|r|{
            let character:Option<i64>=r.get(3)?; let account:Option<i64>=r.get(4)?;
            Ok(json!({"id":r.get::<_,i64>(0)?,"recipient":r.get::<_,String>(1)?,"access":r.get::<_,String>(2)?,
                "scope":if character.is_some(){"character"}else if account.is_some(){"account"}else{"all_accounts"},
                "target":character.or(account),"expires_at":r.get::<_,Option<i64>>(5)?,"expired":r.get::<_,bool>(6)?,
                "permissions":serde_json::from_str::<Vec<String>>(&r.get::<_,String>(7)?).unwrap_or_default()}))
        })?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(json!({"grants":grants,"characters":characters,"accounts":accounts}))
    }).await?))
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
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let friend = recipients::resolve(&tx, &u, req.friend_code.as_deref(), req.recipient_review.as_deref())?;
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
        tx.commit()?;
        Ok(())
    })
    .await?;
    app.notify();
    Ok(StatusCode::NO_CONTENT)
}
pub async fn revoke_grant(
    State(app): State<App>,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> Result<StatusCode> {
    let u = auth::writer(&app, &headers).await?;
    app.db(move|db|{
        if db.execute("DELETE FROM sroster_friendgrant WHERE id=?1 AND (character_id IN
            (SELECT id FROM sroster_character WHERE owner_id=?2) OR account_id IN (SELECT id FROM sroster_gameaccount WHERE owner_id=?2)
            OR all_accounts_owner=?2)",params![id,u.id])?==0{return Err(missing())}
        Ok(())
    }).await?;
    app.notify();
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests;
