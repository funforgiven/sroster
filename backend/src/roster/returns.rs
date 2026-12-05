use crate::{db::Result, history::EVENT_PRIVACY, items::DROP_EVENT_KIND, live_measurements::Measurements,
    organization::summary::{DropMode, DropPeriod, Preferences}, pick_rules};
use rusqlite::{Connection, params};
use serde_json::{Map, Value, json};

use super::{GAME_DISCONNECTED_AT, INSTALLATION_ACTIVE, ONLINE_SECONDS, VISIBLE};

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

pub(crate) fn snapshot(db: &Connection, viewer: i64, live: &Measurements) -> Result<Value> {
    let now = chrono::Utc::now().timestamp();
    let day = now - 86400;
    let prefs = Preferences::read(db, viewer)?;
    let mode = prefs.mode();
    let mut chars = db.prepare(&format!(
        "SELECT c.id,c.server,r.at,r.reason,r.detail,unixepoch(c.received_at),c.reported_at,
                CASE WHEN json_type(c.latest,'$.botting')='true' THEN c.latest->>'botting_since' END,
                {GAME_DISCONNECTED_AT} IS NULL
         FROM sroster_character c LEFT JOIN character_last_return r
         ON r.character=c.id AND r.owner=c.owner_id AND r.account IS c.account_id AND r.installation=c.installation_id
         WHERE {VISIBLE} AND {INSTALLATION_ACTIVE} AND unixepoch(c.received_at)>=?2"))?;
    let mut returns = Map::new();
    let mut drops = Map::new();
    let mut counts = Map::new();
    let mut expires: Option<i64> = None;
    let mut items = db.prepare_cached(&format!("SELECT e.game_locale,e.amount,max(e.label) FILTER (WHERE e.at>=?5),
            count(*) FILTER (WHERE e.at>=?5),min(e.at) FILTER (WHERE e.at>=?5),
            count(*) FILTER (WHERE e.at>=?6),count(*) FILTER (WHERE e.at>=?6 AND {DROP_EVENT_KIND}='rare_drop'),
            CASE WHEN e.game_locale IS NULL THEN NULL WHEN p.model IS NULL THEN 0 ELSE p.enabled END
        FROM character_events e JOIN sroster_character c ON c.id=e.character LEFT JOIN drop_items d ON d.event=e.id
        LEFT JOIN pick_rule_pickups p ON p.character=c.id AND p.model=e.amount AND e.game_locale=?7
        WHERE e.character=?2 AND e.account IS c.account_id AND {EVENT_PRIVACY}
        AND e.at BETWEEN ?3 AND ?4 AND e.kind IN ('drop','rare_drop','item_pickup') AND e.amount BETWEEN 1 AND 4294967295
        GROUP BY e.game_locale,e.amount ORDER BY 4 DESC,e.amount,e.game_locale"))?;
    let mut rows = chars.query(params![viewer, day])?;
    while let Some(row) = rows.next()? {
        let id: i64 = row.get(0)?;
        let server: String = row.get(1)?;
        let last_at: Option<i64> = row.get(2)?;
        let last = if let Some(at) = last_at {
            let mut value = json!({"at":at,"reason":row.get::<_,String>(3)?});
            if let Some(detail) = row.get::<_,Option<String>>(4)? { value["detail"] = json!(detail); }
            value
        } else { Value::Null };
        let seen: i64 = row.get(5)?;
        let start = match prefs.drop_period {
            DropPeriod::Day => Some(day),
            DropPeriod::Run if row.get::<_,bool>(8)? && now <= seen + ONLINE_SECONDS => {
                let reported = row.get::<_,i64>(6)?;
                let (observed, since) = match live.botting_run_at_or_before(db, id, now)? {
                    Some(current) => (current.observed_at, current.since),
                    None => (reported, row.get::<_,Option<i64>>(7)?),
                };
                // A return after the last botting observation ends that run. A new positive
                // observation establishes the next interval, even when phBot stayed enabled.
                since.filter(|since| *since > 0 && *since <= observed && last_at.is_none_or(|at| at <= observed))
                    .map(|since| since.max(last_at.unwrap_or(since)))
            }
            DropPeriod::Run => None,
        };
        let filter_locale = if mode.uses_pick_filter() { pick_rules::pickup_locale(db, viewer, id)? } else { None };
        let mut total = start.filter(|_| !mode.uses_pick_filter() || filter_locale.is_some()).map(|_| 0_i64);
        let mut choices = Vec::new();
        let mut groups = items.query(params![viewer, id, day.min(start.unwrap_or(day)), now, day, start, filter_locale])?;
        while let Some(group) = groups.next()? {
            let locale: Option<i64> = group.get(0)?;
            let model: i64 = group.get(1)?;
            let count = if matches!(mode, DropMode::Rare | DropMode::PickFilterRare) { group.get::<_,i64>(6)? } else { group.get(5)? };
            if count > 0 && total.is_some() {
                let include = match mode {
                    DropMode::Selected => Some(prefs.selects_model(&server, locale, model)),
                    DropMode::PickFilter | DropMode::PickFilterRare => group.get::<_,Option<bool>>(7)?,
                    DropMode::All | DropMode::Rare => Some(true),
                };
                total = total.zip(include).map(|(sum, include)| if include { sum + count } else { sum });
            }
            if let Some(first) = group.get::<_,Option<i64>>(4)? {
                let end = first + 86401;
                expires = Some(expires.map_or(end, |old| old.min(end)));
                choices.push(json!({"locale":locale,"model":model,"label":group.get::<_,Option<String>>(2)?,"count":group.get::<_,i64>(3)?}));
            }
        }
        returns.insert(id.to_string(), last);
        drops.insert(id.to_string(), json!(choices));
        counts.insert(id.to_string(), json!(total));
    }
    Ok(json!({"returns":returns,"drops":drops,"drop_counts":counts,"drop_mode":mode,"drop_period":prefs.drop_period,"expires_at":expires}))
}
