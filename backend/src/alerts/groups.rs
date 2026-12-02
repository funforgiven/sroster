use crate::{auth, db::{ApiError, App, Result}, live::Change};
use axum::{Json, extract::{Path, State}, http::{HeaderMap, StatusCode}};
use rusqlite::{Connection, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Serialize)]
struct Group {
    id: String,
    name: String,
    muted: Vec<String>,
}

#[derive(Serialize)]
pub struct GroupList {
    groups: Vec<Group>,
}

pub async fn list(State(app): State<App>, headers: HeaderMap) -> Result<Json<GroupList>> {
    let player = auth::user(&app, &headers).await?.id;
    Ok(Json(app.db(move |db| snapshot(db, player)).await?))
}

pub(crate) fn snapshot(db: &Connection, player: i64) -> Result<GroupList> {
    let mut query = db.prepare(
        "SELECT g.value->>'id',g.value->>'name',(
            SELECT json_group_array(kind) FROM alert_group_mutes m
            WHERE m.player=o.player AND m.group_id=g.value->>'id')
         FROM roster_organization o JOIN json_each(o.organization,'$.groups') g
         WHERE o.player=?1 ORDER BY g.key",
    )?;
    let rows = query.query_map([player], |row| Ok((
        row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?,
    )))?;
    let groups = rows.map(|row| {
        let (id, name, raw) = row?;
        Ok(Group { id, name, muted: super::parse_settings(&raw)? })
    }).collect::<Result<Vec<_>>>()?;
    Ok(GroupList { groups })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setting {
    muted: bool,
}

pub async fn set(
    State(app): State<App>,
    Path((group, kind)): Path<(Uuid, String)>,
    headers: HeaderMap,
    Json(setting): Json<Setting>,
) -> Result<StatusCode> {
    let player = auth::writer(&app, &headers).await?.id;
    if !super::KINDS.contains(&kind.as_str()) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Unknown alert rule."));
    }
    let group = group.to_string();
    let changed = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.query_row(
            "SELECT 1 FROM roster_organization o JOIN json_each(o.organization,'$.groups') g
             WHERE o.player=?1 AND g.value->>'id'=?2",
            params![player, group], |_| Ok(()),
        )?;
        if !super::preferences(&tx, player)?.kinds.contains(&kind) {
            return Err(ApiError(StatusCode::CONFLICT, "This alert is off in your general rules."));
        }
        let changed = if setting.muted {
            let changed = tx.execute("INSERT INTO alert_group_mutes VALUES(?1,?2,?3) ON CONFLICT DO NOTHING",
                params![player, group, kind])?;
            cancel_muted(&tx, player)?;
            changed
        } else {
            tx.execute("DELETE FROM alert_group_mutes WHERE player=?1 AND group_id=?2 AND kind=?3",
                params![player, group, kind])?
        };
        tx.commit()?;
        Ok(changed != 0)
    }).await?;
    if changed {
        let _ = app.view_changes.send(Change::AlertGroups(player));
    }
    Ok(StatusCode::NO_CONTENT)
}

pub(crate) fn roster_changed(db: &Connection, player: i64) -> Result<()> {
    db.execute(
        "DELETE FROM alert_group_mutes AS m WHERE m.player=?1 AND NOT EXISTS(
            SELECT 1 FROM roster_organization o JOIN json_each(o.organization,'$.groups') g
            WHERE o.player=?1 AND g.value->>'id'=m.group_id)",
        [player],
    )?;
    cancel_muted(db, player)
}

fn cancel_muted(db: &Connection, player: i64) -> Result<()> {
    for statement in [
        "UPDATE discord_alert_deliveries AS q SET state='cancelled' WHERE q.recipient=?1 AND q.state='queued'
         AND EXISTS(SELECT 1 FROM character_events e JOIN muted_group_alerts m ON m.character=e.character
                    WHERE e.id=q.event AND m.player=?1 AND m.kind=q.kind)",
        "UPDATE telegram_alert_deliveries AS q SET state='cancelled' WHERE q.recipient=?1 AND q.state='queued'
         AND EXISTS(SELECT 1 FROM character_events e JOIN muted_group_alerts m ON m.character=e.character
                    WHERE e.id=q.event AND m.player=?1 AND m.kind=q.kind)",
        "UPDATE push_alert_deliveries AS q SET state='cancelled' WHERE q.state='queued'
         AND q.device IN (SELECT id FROM push_devices WHERE player=?1)
         AND EXISTS(SELECT 1 FROM character_events e JOIN muted_group_alerts m ON m.character=e.character
                    WHERE e.id=q.event AND m.player=?1 AND m.kind=q.kind)",
    ] {
        db.execute(statement, [player])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
