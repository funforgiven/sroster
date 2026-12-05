use crate::{db::Result, history::EVENT_PRIVACY, organization::summary::Preferences};
use rusqlite::{Connection, params};
use serde_json::{Map, Value, json};

use super::{INSTALLATION_ACTIVE, VISIBLE};

pub(crate) const LAST_AT: &str = "(SELECT r.at FROM character_last_return r WHERE r.character=c.id
    AND r.owner=c.owner_id AND r.installation=c.installation_id AND r.account IS c.account_id)";

pub(crate) fn save(db: &Connection, character: i64, owner: i64, installation: i64, account: Option<i64>,
    at: i64, reason: &str, detail: Option<&str>) -> Result<()> {
    db.execute("INSERT INTO character_last_return(character,owner,installation,account,at,reason,detail)
        VALUES(?1,?2,?3,?4,?5,?6,?7) ON CONFLICT(character) DO UPDATE SET
        owner=excluded.owner,installation=excluded.installation,account=excluded.account,at=excluded.at,
        reason=excluded.reason,detail=excluded.detail WHERE owner!=excluded.owner OR installation!=excluded.installation
        OR account IS NOT excluded.account OR excluded.at>at
        OR (excluded.at=at AND excluded.reason IN ('dashboard','schedule'))",
        params![character, owner, installation, account, at, reason, detail])?;
    Ok(())
}

pub(crate) fn save_command(db: &Connection, command: &str) -> Result<()> {
    let (character,owner,installation,account,at,scheduled) = db.query_row(
        "SELECT c.id,c.owner_id,g.installation,a.account,g.completed,EXISTS(SELECT 1 FROM schedule_commands s WHERE s.command=g.id)
         FROM gameplay_commands g JOIN command_accounts a ON a.command=g.id
         JOIN sroster_character c ON c.id=g.target AND c.installation_id=g.installation AND c.account_id IS a.account
         WHERE g.id=?1 AND g.action='return_to_town' AND g.status='done' AND g.arrival_observed=1",
        [command], |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?,row.get(4)?,row.get::<_,bool>(5)?)))?;
    save(db, character, owner, installation, account, at, if scheduled {"schedule"} else {"dashboard"}, None)
}

pub(crate) fn backfill(db: &Connection) -> Result<()> {
    db.execute_batch("INSERT OR IGNORE INTO character_last_return(character,owner,installation,account,at,reason)
        SELECT character,owner,installation,account,at,reason FROM (
          SELECT observations.*,row_number() OVER (PARTITION BY character ORDER BY at DESC, priority DESC) AS rank
          FROM (
            SELECT n.character,n.owner,n.installation,n.account,n.at,'plugin' AS reason,0 AS priority
            FROM native_console_log n JOIN sroster_character c ON c.id=n.character AND c.owner_id=n.owner
              AND c.installation_id=n.installation AND n.account IS c.account_id WHERE n.kind='return_to_town_plugin'
            UNION ALL
            SELECT g.target,c.owner_id,g.installation,a.account,g.completed,
              CASE WHEN s.command IS NULL THEN 'dashboard' ELSE 'schedule' END,1
            FROM gameplay_commands g JOIN command_accounts a ON a.command=g.id
            JOIN sroster_character c ON c.id=g.target AND c.installation_id=g.installation AND c.account_id IS a.account
            LEFT JOIN schedule_commands s ON s.command=g.id WHERE g.action='return_to_town'
              AND g.status='done' AND g.arrival_observed=1 AND g.completed IS NOT NULL
          ) observations
        ) WHERE rank=1;")?;
    Ok(())
}

pub(crate) fn snapshot(db: &Connection, viewer: i64) -> Result<Value> {
    let now = chrono::Utc::now().timestamp();
    let mut chars = db.prepare(&format!(
        "SELECT c.id,c.server,r.at,r.reason,r.detail FROM sroster_character c LEFT JOIN character_last_return r
         ON r.character=c.id AND r.owner=c.owner_id AND r.account IS c.account_id AND r.installation=c.installation_id
         WHERE {VISIBLE} AND {INSTALLATION_ACTIVE} AND unixepoch(c.received_at)>=?2"))?;
    let prefs = Preferences::read(db, viewer)?;
    let mut returns = Map::new();
    let mut drops = Map::new();
    let mut counts = Map::new();
    let mut expires: Option<i64> = None;
    let mut items = db.prepare_cached(&format!("SELECT e.game_locale,e.amount,max(e.label),count(*),min(e.at) FROM character_events e
        JOIN sroster_character c ON c.id=e.character WHERE e.character=?2 AND e.account IS c.account_id AND {EVENT_PRIVACY}
        AND e.at BETWEEN ?3 AND ?4 AND e.kind IN ('drop','rare_drop','item_pickup') AND e.amount BETWEEN 1 AND 4294967295
        GROUP BY e.game_locale,e.amount ORDER BY count(*) DESC,e.amount,e.game_locale"))?;
    let mut rows = chars.query(params![viewer, now - 86400])?;
    while let Some(row) = rows.next()? {
        let id: i64 = row.get(0)?;
        let server: String = row.get(1)?;
        let last = if let Some(at) = row.get::<_,Option<i64>>(2)? {
            let mut value = json!({"at":at,"reason":row.get::<_,String>(3)?});
            if let Some(detail) = row.get::<_,Option<String>>(4)? { value["detail"] = json!(detail); }
            value
        } else { Value::Null };
        let mut choices = Vec::new();
        let mut total = 0_i64;
        let mut groups = items.query(params![viewer, id, now - 86400, now])?;
        while let Some(group) = groups.next()? {
            let locale: Option<i64> = group.get(0)?;
            let model: i64 = group.get(1)?;
            let count: i64 = group.get(3)?;
            if prefs.counts_drop(&server, locale, model) { total += count; }
            let end = group.get::<_,i64>(4)? + 86401;
            expires = Some(expires.map_or(end, |old| old.min(end)));
            choices.push(json!({"locale":locale,"model":model,"label":group.get::<_,Option<String>>(2)?,"count":count}));
        }
        returns.insert(id.to_string(), last);
        drops.insert(id.to_string(), json!(choices));
        counts.insert(id.to_string(), json!(total));
    }
    Ok(json!({"returns":returns,"drops":drops,"drop_counts":counts,"expires_at":expires}))
}
