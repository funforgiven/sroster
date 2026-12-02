use crate::{
    auth,
    commands::{AWAITING_DISPATCH, notify_changed, receipt_status_sql},
    db::{ApiError, App, Result},
    live::Change,
    roster::{GAME_DISCONNECTED_AT, ONLINE_SECONDS},
    sharing::permissions::{RUN_BOT, write_scope},
};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, Datelike, Days, NaiveTime, Offset, TimeZone, Timelike, Utc};
use chrono_tz::Tz;
use ring::hmac;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use uuid::Uuid;

#[derive(Deserialize)]
pub struct Edit {
    revision: u32,
    #[serde(flatten)]
    draft: Draft,
}

#[derive(Clone, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub struct Draft {
    scope: String,
    character: Option<i64>,
    target_binding: Option<String>,
    action: String,
    time: String,
    days: Vec<u8>,
    timezone: String,
    enabled: bool,
}

fn invalid() -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, "Invalid schedule.")
}
fn conflict() -> ApiError {
    ApiError(
        StatusCode::CONFLICT,
        "The schedule has changed. Reload before editing.",
    )
}
fn hidden() -> ApiError {
    ApiError(StatusCode::NOT_FOUND, "Schedule unavailable.")
}

fn target_changed() -> ApiError {
    ApiError(StatusCode::CONFLICT, "Select the current character again before saving the schedule.")
}

fn target_scope() -> String {
    write_scope(&[RUN_BOT])
}

struct Target {
    id: i64,
    account: Option<i64>,
    name: String,
    server: String,
}

impl Target {
    fn read(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self { id: row.get(0)?, account: row.get(1)?, name: row.get(2)?, server: row.get(3)? })
    }

    fn binding_input(&self, actor: i64) -> [u8; 25] {
        let mut bytes = [0; 25];
        bytes[..8].copy_from_slice(&actor.to_le_bytes());
        bytes[8..16].copy_from_slice(&self.id.to_le_bytes());
        bytes[16..24].copy_from_slice(&self.account.unwrap_or_default().to_le_bytes());
        bytes[24] = u8::from(self.account.is_some());
        bytes
    }

    fn choice(&self, actor: i64, signer: &hmac::Key) -> Value {
        let signature = hmac::sign(signer, &self.binding_input(actor));
        let binding = URL_SAFE_NO_PAD.encode(signature.as_ref());
        json!({"id":self.id,"name":self.name,"server":self.server,"binding":binding})
    }

    fn verify(&self, actor: i64, signer: &hmac::Key, binding: &str) -> Result<()> {
        if binding.len() != 43 {
            return Err(target_changed());
        }
        let tag = URL_SAFE_NO_PAD.decode(binding).map_err(|_| target_changed())?;
        hmac::verify(signer, &self.binding_input(actor), &tag).map_err(|_| target_changed())
    }
}

fn require_target(db: &Connection, actor: i64, target: Option<i64>) -> Result<Option<Target>> {
    let Some(id) = target else { return Ok(None) };
    let scope = target_scope();
    let target = db.query_row(
        &format!("SELECT c.id,c.account_id,c.name,c.server FROM sroster_character c WHERE {scope} AND c.id=?2"),
        params![actor, id],
        Target::read,
    )?;
    Ok(Some(target))
}

impl Draft {
    fn recurrence(&self) -> Result<(u32, u8, Tz)> {
        let time = NaiveTime::parse_from_str(&self.time, "%H:%M").map_err(|_| invalid())?;
        if !matches!(
            (self.scope.as_str(), self.character),
            ("character", Some(_)) | ("all_owned", None)
        ) || time.format("%H:%M").to_string() != self.time
            || self.days.is_empty()
            || self.days.len() > 7
            || self.character.is_none() && self.target_binding.is_some()
            || !matches!(
                self.action.as_str(),
                "start_bot" | "stop_bot" | "return_to_town" | "disconnect"
            )
        {
            return Err(invalid());
        }
        let mut mask = 0u8;
        for &day in &self.days {
            if !(1..=7).contains(&day) || mask & (1 << (day - 1)) != 0 {
                return Err(invalid());
            }
            mask |= 1 << (day - 1);
        }
        let zone = self.timezone.parse().map_err(|_| invalid())?;
        Ok((time.hour() * 60 + time.minute(), mask, zone))
    }
}

// Select the first occurrence on an ambiguous day and skip a nonexistent local minute.
fn next_time(after: i64, minute: u32, days: u8, zone: Tz) -> Result<i64> {
    let date = DateTime::from_timestamp(after, 0)
        .ok_or_else(invalid)?
        .with_timezone(&zone)
        .date_naive();
    for offset in 0..=14 {
        let d = date
            .checked_add_days(Days::new(offset))
            .ok_or_else(invalid)?;
        if days & (1 << d.weekday().num_days_from_monday()) == 0 {
            continue;
        }
        let local = d
            .and_hms_opt(minute / 60, minute % 60, 0)
            .ok_or_else(invalid)?;
        if let Some(t) = zone.from_local_datetime(&local).earliest() {
            if t.timestamp() > after {
                return Ok(t.timestamp());
            }
        }
    }
    Err(invalid())
}

fn occurrence_offset(at: Option<i64>, zone: Option<Tz>) -> Option<i32> {
    let local = DateTime::from_timestamp(at?, 0)?.with_timezone(&zone?);
    Some(local.offset().fix().local_minus_utc())
}

pub async fn list(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let user = auth::user(&app, &headers).await?;
    let signer = app.schedule_target_signer.clone();
    app.db(move |db| {
        let tx = db.transaction()?;
        list_snapshot(&tx, user.id, &signer).map(Json)
    }).await
}

pub(crate) fn list_snapshot(db: &Connection, actor: i64, signer: &hmac::Key) -> Result<Value> {
    let scope = target_scope();
    let mut targets = db.prepare(&format!("SELECT c.id,c.account_id,c.name,c.server FROM sroster_character c WHERE {scope} ORDER BY c.server,c.name"))?;
    let characters = targets.query_map([actor], Target::read)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut q = db.prepare("SELECT s.id,s.character,s.action,s.minute,s.weekdays,s.timezone,s.enabled,
            s.revision,s.next_at,s.last_at,s.last_count,a.account
        FROM schedules s LEFT JOIN schedule_accounts a ON a.schedule=s.id WHERE s.actor=?1 ORDER BY s.enabled DESC,s.next_at,s.id")?;
    let rows = q.query_map([actor], |r| {
        let minute: u32 = r.get(3)?;
        let mask: u8 = r.get(4)?;
        let enabled: bool = r.get(6)?;
        let target: Option<i64> = r.get(1)?;
        let account: Option<i64> = r.get(11)?;
        let timezone: String = r.get(5)?;
        let zone = timezone.parse::<Tz>().ok();
        let next = (enabled && zone.is_some()).then_some(r.get::<_, i64>(8)?);
        let last = r.get::<_, Option<i64>>(9)?;
        let available = target.is_none_or(|id| characters.iter().any(|choice| choice.id == id && choice.account == account));
        Ok(json!({"id":r.get::<_,String>(0)?,"character":target.filter(|_|available),"all_owned":target.is_none(),
            "available":available,"action":r.get::<_,String>(2)?,"time":format!("{:02}:{:02}",minute/60,minute%60),
            "days":(1..=7).filter(|d|mask&(1<<(d-1))!=0).collect::<Vec<u8>>(),"timezone":timezone,
            "enabled":enabled,"timezone_supported":zone.is_some(),"revision":r.get::<_,u32>(7)?,"next_at":next,
            "next_utc_offset_seconds":occurrence_offset(next, zone),"last_at":last,
            "last_utc_offset_seconds":occurrence_offset(last, zone),"last_count":r.get::<_,Option<u32>>(10)?}))
    })?.collect::<rusqlite::Result<Vec<_>>>()?;
    let choices = characters.iter().map(|choice| choice.choice(actor, signer)).collect::<Vec<_>>();
    Ok(json!({"schedules":rows,"characters":choices}))
}

fn cancel_pending(db: &Connection, id: &str) -> Result<BTreeSet<i64>> {
    let mut update = db.prepare(&format!("UPDATE gameplay_commands AS g SET status='cancelled',completed=unixepoch()
        WHERE g.expires>unixepoch() AND {AWAITING_DISPATCH}
          AND g.id IN (SELECT command FROM schedule_commands WHERE schedule=?1)
        RETURNING target"))?;
    Ok(update.query_map([id], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?)
}

pub(crate) fn pause_on_account_change(db: &rusqlite::Transaction<'_>, character: i64) -> Result<()> {
    let mut update = db.prepare("UPDATE schedules SET enabled=0,revision=revision+1
        WHERE character=?1 RETURNING id")?;
    let schedules = update.query_map([character], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for schedule in schedules {
        cancel_pending(db, &schedule)?;
    }
    Ok(())
}

pub async fn receipts(
    State(app): State<App>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Value>> {
    let actor = auth::user(&app, &headers).await?.id;
    app.db(move |db| {
        let tx = db.transaction()?;
        receipt_snapshot(&tx, actor, id).map(Json)
    }).await
}

pub(crate) fn receipt_snapshot(db: &Connection, actor: i64, id: Uuid) -> Result<Value> {
    let id = id.to_string();
    let scope = target_scope();
    let last: Option<i64> = db.query_row(
        "SELECT last_at FROM schedules WHERE id=?1 AND actor=?2",
        params![id, actor],
        |row| row.get(0),
    )?;
    let Some(at) = last else {
        return Ok(json!({"at": null, "commands": []}));
    };
    let status = receipt_status_sql();
    let mut query = db.prepare(&format!(
        "SELECT g.id,c.id,c.name,c.server,g.action,{status},g.completed,g.arrival_observed
         FROM gameplay_commands g JOIN schedule_commands s ON s.command=g.id
         JOIN sroster_character c ON c.id=g.target
         JOIN command_accounts a ON a.command=g.id AND a.account IS c.account_id
         WHERE g.actor=?1 AND g.request_id GLOB ?2 AND s.schedule=?3 AND {scope}
         ORDER BY c.server,c.name,c.id"
    ))?;
    let commands = query
        .query_map(params![actor, format!("schedule/{id}/{at}/*"), id], |row| {
            Ok(json!({"id":row.get::<_,String>(0)?, "character":row.get::<_,i64>(1)?,
                "name":row.get::<_,String>(2)?, "server":row.get::<_,String>(3)?,
                "action":row.get::<_,String>(4)?, "status":row.get::<_,String>(5)?,
                "completed":row.get::<_,Option<i64>>(6)?, "arrival_observed":row.get::<_,bool>(7)?}))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(json!({"at": at, "commands": commands}))
}

pub async fn preview(
    State(app): State<App>,
    headers: HeaderMap,
    Json(draft): Json<Draft>,
) -> Result<Json<Value>> {
    let actor = auth::writer(&app, &headers).await?.id;
    let signer = app.schedule_target_signer.clone();
    app.db(move |db| {
        let tx = db.transaction()?;
        preview_snapshot(&tx, actor, &draft, &signer, Utc::now().timestamp()).map(Json)
    }).await
}

pub(crate) fn preview_snapshot(
    db: &Connection, actor: i64, draft: &Draft, signer: &hmac::Key, now: i64,
) -> Result<Value> {
    let (minute, days, zone) = draft.recurrence()?;
    let target = require_target(db, actor, draft.character)?;
    if let (Some(target), Some(binding)) = (&target, draft.target_binding.as_deref()) {
        target.verify(actor, signer, binding)?;
    }
    let account = target.as_ref().and_then(|choice| choice.account);
    let selected_count = if target.is_some() {
        1
    } else {
        db.query_row("SELECT count(*) FROM sroster_character WHERE owner_id=?1", [actor], |row| row.get::<_, i64>(0))?
    };
    let eligible = eligible_targets(db, actor, draft.character, account, &draft.action, now)?;
    let next = draft.enabled.then(|| next_time(now, minute, days, zone)).transpose()?;
    let utc_offset = occurrence_offset(next, Some(zone));
    Ok(json!({"scope":draft.scope,"character":target.map(|choice| choice.choice(actor, signer)),"timezone":zone.name(),
        "selected_count":selected_count,"eligible_now":eligible.len(),"next_at":next,"utc_offset_seconds":utc_offset}))
}

pub async fn save(
    State(app): State<App>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(Edit { revision, draft }): Json<Edit>,
) -> Result<Json<Value>> {
    let actor = auth::writer(&app, &headers).await?.id;
    let id = id.to_string();
    let (minute, mask, zone) = draft.recurrence()?;
    let signer = app.schedule_target_signer.clone();
    let (revision, cancelled) = app.db(move|db|{
        let tx=db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let prior:Option<(i64,u32)>=tx.query_row("SELECT actor,revision FROM schedules WHERE id=?1",[&id],|r|Ok((r.get(0)?,r.get(1)?))).optional()?;
        if prior.is_some_and(|(owner,_)|owner!=actor){return Err(hidden());}
        if prior.map_or(0,|(_,r)|r)!=revision{return Err(conflict());}
        let target = require_target(&tx, actor, draft.character)?;
        if let Some(target) = &target {
            target.verify(actor, &signer, draft.target_binding.as_deref().ok_or_else(target_changed)?)?;
        }
        let account = target.and_then(|choice| choice.account);
        let revision=revision.checked_add(1).ok_or_else(conflict)?;
        let next = next_time(Utc::now().timestamp(), minute, mask, zone)?;
        let cancelled = cancel_pending(&tx, &id)?;
        tx.execute("INSERT INTO schedules(id,actor,character,action,minute,weekdays,timezone,enabled,revision,next_at)
            VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10) ON CONFLICT(id) DO UPDATE SET character=excluded.character,
            action=excluded.action,minute=excluded.minute,weekdays=excluded.weekdays,timezone=excluded.timezone,
            enabled=excluded.enabled,revision=excluded.revision,next_at=excluded.next_at",
            params![id,actor,draft.character,draft.action,minute,mask,zone.name(),draft.enabled,revision,next])?;
        if let Some(account) = account {
            tx.execute("INSERT INTO schedule_accounts(schedule,account) VALUES(?1,?2)
                ON CONFLICT(schedule) DO UPDATE SET account=excluded.account", params![id, account])?;
        } else {
            tx.execute("DELETE FROM schedule_accounts WHERE schedule=?1", [&id])?;
        }
        tx.commit()?;
        Ok((revision, cancelled))
    }).await?;
    let _ = app.view_changes.send(Change::Schedules(actor));
    notify_changed(&app, cancelled);
    Ok(Json(json!({"revision":revision})))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetEnabled {
    revision: u32,
    enabled: bool,
}

pub async fn set_enabled(
    State(app): State<App>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(change): Json<SetEnabled>,
) -> Result<Json<Value>> {
    let actor = auth::writer(&app, &headers).await?.id;
    let id = id.to_string();
    let (revision, cancelled) = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (revision, target, minute, days, zone, next_at, account): (u32, Option<i64>, u32, u8, String, i64, Option<i64>) =
            tx.query_row(
                "SELECT s.revision,s.character,s.minute,s.weekdays,s.timezone,s.next_at,a.account
                 FROM schedules s LEFT JOIN schedule_accounts a ON a.schedule=s.id WHERE s.id=?1 AND s.actor=?2",
                params![id, actor],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?, row.get(6)?)),
            )?;
        if revision != change.revision {
            return Err(conflict());
        }
        let next = if change.enabled {
            if require_target(&tx, actor, target)?.is_some_and(|choice| choice.account != account) {
                return Err(hidden());
            }
            next_time(Utc::now().timestamp(), minute, days, zone.parse().map_err(|_| invalid())?)?
        } else {
            next_at
        };
        let revision = revision.checked_add(1).ok_or_else(conflict)?;
        let cancelled = cancel_pending(&tx, &id)?;
        tx.execute(
            "UPDATE schedules SET enabled=?2,revision=?3,next_at=?4 WHERE id=?1",
            params![id, change.enabled, revision, next],
        )?;
        tx.commit()?;
        Ok((revision, cancelled))
    }).await?;
    let _ = app.view_changes.send(Change::Schedules(actor));
    notify_changed(&app, cancelled);
    Ok(Json(json!({"revision":revision})))
}

#[derive(Deserialize)]
pub struct Revision {
    revision: u32,
}

pub async fn remove(
    State(app): State<App>,
    Path(id): Path<Uuid>,
    Query(query): Query<Revision>,
    headers: HeaderMap,
) -> Result<StatusCode> {
    let actor = auth::writer(&app, &headers).await?.id;
    let cancelled = app.db(move |db| {
        let id = id.to_string();
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let revision: u32 = tx.query_row(
            "SELECT revision FROM schedules WHERE id=?1 AND actor=?2",
            params![id, actor],
            |r| r.get(0),
        )?;
        if revision != query.revision {
            return Err(conflict());
        }
        let cancelled = cancel_pending(&tx, &id)?;
        tx.execute("DELETE FROM schedules WHERE id=?1", [id])?;
        tx.commit()?;
        Ok(cancelled)
    })
    .await?;
    let _ = app.view_changes.send(Change::Schedules(actor));
    notify_changed(&app, cancelled);
    Ok(StatusCode::NO_CONTENT)
}

struct Due {
    id: String,
    actor: i64,
    character: Option<i64>,
    account: Option<i64>,
    action: String,
    minute: u32,
    days: u8,
    zone: String,
    at: i64,
}

#[derive(Default)]
pub(crate) struct TickChanges {
    actors: BTreeSet<i64>,
    pub(crate) targets: BTreeSet<i64>,
}

impl TickChanges {
    pub(crate) fn notify(self, app: &App) {
        for actor in self.actors {
            let _ = app.view_changes.send(Change::Schedules(actor));
        }
        notify_changed(app, self.targets);
    }
}

fn eligible_targets(
    db: &Connection, actor: i64, character: Option<i64>, account: Option<i64>, action: &str, now: i64,
) -> Result<Vec<(i64, i64)>> {
    let scope = target_scope();
    let mut query = db.prepare(&format!("SELECT c.id,c.installation_id
        FROM sroster_character c JOIN sroster_installation i ON i.id=c.installation_id
        WHERE {scope} AND ((?2 IS NULL AND c.owner_id=?1) OR (c.id=?2 AND c.account_id IS ?5)) AND i.revoked_at IS NULL
        AND {GAME_DISCONNECTED_AT} IS NULL
        AND unixepoch(c.received_at)>=?3-{ONLINE_SECONDS} AND json_extract(c.latest,'$.bot_controls')=1
        AND (?4!='return_to_town' OR json_extract(c.latest,'$.return_controls')=1)
        AND (?4!='disconnect' OR json_extract(c.latest,'$.disconnect_controls')=1)"))?;
    let rows = query.query_map(params![actor, character, now, action, account], |row| Ok((row.get(0)?, row.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub(crate) fn tick(db: &mut Connection, now: i64) -> Result<TickChanges> {
    let mut changed = TickChanges::default();
    if !db.query_row(
        "SELECT EXISTS(SELECT 1 FROM schedules WHERE enabled=1 AND next_at<=?1)",
        [now],
        |r| r.get::<_, bool>(0),
    )? {
        return Ok(changed);
    }
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let due=tx.prepare("SELECT s.id,s.actor,s.character,s.action,s.minute,s.weekdays,s.timezone,s.next_at,a.account
        FROM schedules s LEFT JOIN schedule_accounts a ON a.schedule=s.id
        WHERE s.enabled=1 AND s.next_at<=?1 ORDER BY s.next_at,s.id LIMIT 100")?
        .query_map([now],|r|Ok(Due{id:r.get(0)?,actor:r.get(1)?,character:r.get(2)?,action:r.get(3)?,minute:r.get(4)?,days:r.get(5)?,zone:r.get(6)?,at:r.get(7)?,account:r.get(8)?}))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for job in due {
        let Ok(zone) = job.zone.parse() else {
            changed.targets.extend(cancel_pending(&tx, &job.id)?);
            tx.execute(
                "UPDATE schedules SET enabled=0,revision=revision+1 WHERE id=?1",
                [&job.id],
            )?;
            changed.actors.insert(job.actor);
            continue;
        };
        let next = next_time(now, job.minute, job.days, zone)?;
        let mut count = 0;
        if now - job.at < 60 {
            let targets = eligible_targets(&tx, job.actor, job.character, job.account, &job.action, now)?;
            for (target, installation) in targets {
                let id = Uuid::new_v4().to_string();
                let key = format!("schedule/{}/{}/{}", job.id, job.at, target);
                let added=tx.execute("INSERT INTO gameplay_commands(id,request_id,actor,target,installation,action,status,created,expires)
                    VALUES(?1,?2,?3,?4,?5,?6,'queued',?7,?8) ON CONFLICT(actor,request_id) DO NOTHING",
                    params![id,key,job.actor,target,installation,job.action,now,job.at+60])?;
                if added == 1 {
                    tx.execute(
                        "INSERT INTO schedule_commands(schedule,command) VALUES(?1,?2)",
                        params![job.id, id],
                    )?;
                    count += 1;
                    changed.targets.insert(target);
                }
            }
        }
        tx.execute(
            "UPDATE schedules SET next_at=?2,last_at=?3,last_count=?4 WHERE id=?1",
            params![job.id, next, job.at, count],
        )?;
        changed.actors.insert(job.actor);
    }
    tx.commit()?;
    Ok(changed)
}

#[cfg(test)]
mod tests;
