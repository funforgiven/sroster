use crate::{
    auth,
    db::{ApiError, App, Result},
    roster::VISIBLE,
    telemetry::{installation_hash, label},
};
use axum::{
    Json,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

#[derive(Default)]
pub struct Previous {
    pub account: Option<i64>,
    pub at: i64,
    pub received: i64,
    pub xp_samples: String,
    pub dead: Option<bool>,
    pub botting: Option<bool>,
    pub level: Option<i64>,
    pub gold: Option<i64>,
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
    let add = |kind: &str, amount: Option<i64>, prior: Option<i64>| -> Result<()> {
        db.execute(
            "INSERT INTO character_events(character,account,event_key,at,kind,amount,previous)
           VALUES (?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(character,event_key) DO NOTHING",
            params![
                target,
                account,
                format!("report:{at}:{kind}"),
                at,
                kind,
                amount,
                prior
            ],
        )?;
        Ok(())
    };
    let previous = old.filter(|old| old.account == account);
    if previous.is_none() {
        add("first_report", None, None)?;
    } else if previous.is_some_and(|old| received - old.received > 90) {
        add("reconnected", None, None)?;
    }
    let level = values["level"].as_i64();
    if let Some(start) = previous.and_then(|old| old.level) {
        if level.is_some_and(|l| l > start) {
            add("level_up", level, Some(start))?;
        }
    }
    let gold = values["gold"].as_i64();
    let prior = previous.and_then(|old| old.gold);
    if gold.is_some() && gold != prior {
        add("gold", gold, prior)?;
    }
    Ok(())
}

#[derive(Deserialize)]
pub struct Batch {
    server: String,
    name: String,
    at: i64,
    events: Vec<Event>,
}
#[derive(Deserialize)]
struct Event {
    id: Uuid,
    at: i64,
    kind: String,
    label: Option<String>,
    amount: Option<i64>,
}

const PLUGIN_EVENTS: &[&str] = &[
    "death",
    "transport_death",
    "attack",
    "gm",
    "unique",
    "drop",
    "rare_drop",
    "alchemy",
];
const SERVER_EVENTS: &[&str] = &[
    "first_report",
    "reconnected",
    "level_up",
    "gold",
    "bot_start",
    "bot_stop",
];

pub async fn ingest(
    State(app): State<App>,
    headers: HeaderMap,
    Json(batch): Json<Batch>,
) -> Result<StatusCode> {
    let hash = installation_hash(&headers)?;
    let now = chrono::Utc::now().timestamp();
    if batch.at.abs_diff(now) > 75
        || !label(&batch.name, 120)
        || !label(&batch.server, 120)
        || batch.events.len() > 128
        || batch.events.iter().any(|e| {
            !PLUGIN_EVENTS.contains(&e.kind.as_str())
                || e.at < now - 86400
                || e.at > now + 75
                || e.label.as_deref().is_some_and(|s| !label(s, 120))
                || e.amount.is_some_and(|n| n < 0)
        })
    {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid game events."));
    }
    app.db(move|db|{
        let tx=db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let install:i64=tx.query_row("SELECT id FROM sroster_installation WHERE credential_digest=?1 AND revoked_at IS NULL",
            [hash],|r|r.get(0)).optional()?.ok_or_else(auth::unauthenticated)?;
        let (target,account):(i64,Option<i64>)=tx.query_row("SELECT id,account_id FROM sroster_character
            WHERE name=?1 AND server=?2 AND installation_id=?3 AND reported_at=?4",params![batch.name,batch.server,install,batch.at],|r|Ok((r.get(0)?,r.get(1)?))).optional()?
            .ok_or(ApiError(StatusCode::CONFLICT,"Publish the matching character report first."))?;
        for e in batch.events{
            tx.execute("INSERT INTO character_events(character,account,event_key,at,kind,label,amount)
                VALUES (?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(character,event_key) DO NOTHING",
                params![target,account,e.id.to_string(),e.at,e.kind,e.label,e.amount])?;
        }
        tx.commit()?; Ok(())
    }).await?;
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
        SELECT id,account_id,?1,unixepoch(),?2 FROM sroster_character WHERE id=?3
        ON CONFLICT(character,event_key) DO NOTHING",
        params![format!("command:{id}"), kind, target],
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
}
fn bad_filter() -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, "Invalid history filter.")
}
pub async fn list(
    State(app): State<App>,
    headers: HeaderMap,
    Query(f): Query<Filter>,
) -> Result<Json<Value>> {
    let user = auth::user(&app, &headers).await?;
    let now = chrono::Utc::now().timestamp();
    let start = match f.range.as_deref().unwrap_or("7d") {
        "24h" => now - 86400,
        "7d" => now - 7 * 86400,
        "30d" => now - 30 * 86400,
        "all" => 0,
        _ => return Err(bad_filter()),
    };
    let kind = f.kind.as_deref().unwrap_or("all");
    if kind != "all"
        && kind != "drops"
        && kind != "connection"
        && !PLUGIN_EVENTS.contains(&kind)
        && !SERVER_EVENTS.contains(&kind)
    {
        return Err(bad_filter());
    }
    let q = f.q.as_deref().unwrap_or("").trim().to_lowercase();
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
    let sql=format!("SELECT e.id,e.at,e.kind,e.label,e.amount,e.previous,c.id,c.name,c.server
        FROM character_events e JOIN sroster_character c ON c.id=e.character
        WHERE {VISIBLE} AND (c.owner_id=?1 OR e.account IS c.account_id) AND e.at>=?2 AND (e.at,e.id)<(?3,?4)
        AND (?5 IS NULL OR c.id=?5) AND (?6='all' OR e.kind=?6 OR (?6='drops' AND e.kind IN ('drop','rare_drop'))
        OR (?6='connection' AND e.kind IN ('first_report','reconnected','bot_start','bot_stop')))
        ORDER BY e.at DESC,e.id DESC");
    let data=app.db(move|db|{
        let mut stmt=db.prepare(&sql)?;
        let mut rows=stmt.query(params![user.id,start,cursor.0,cursor.1,f.character,kind])?;
        let mut events=Vec::new();
        let mut last=None;
        let mut next=None;
        while let Some(row)=rows.next()?{
            let name:String=row.get(7)?;let category:String=row.get(2)?;let description:Option<String>=row.get(3)?;
            let search=format!("{} {} {}",name,category,description.as_deref().unwrap_or("")).to_lowercase();
            if !q.is_empty()&&!search.contains(&q){continue;}
            if events.len()==50{next=last;break;}
            let id:i64=row.get(0)?;let at:i64=row.get(1)?;
            last=Some(format!("{at}.{id}"));
            events.push(json!({"id":id,"at":at,"kind":category,"label":description,"amount":row.get::<_,Option<i64>>(4)?,
                "previous":row.get::<_,Option<i64>>(5)?,"character_id":row.get::<_,i64>(6)?,"character":name,"server":row.get::<_,String>(8)?}));
        }
        Ok(json!({"events":events,"next":next}))
    }).await?;
    Ok(Json(data))
}
