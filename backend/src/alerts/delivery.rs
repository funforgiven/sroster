use super::{ITEM_WATCH, normalized_term, preferences, quiet};
use crate::{db::Result, history::{EVENT_ACCOUNT, EVENT_PRIVACY, StallSale}, roster::VISIBLE};
use rusqlite::{Connection, OptionalExtension, params};

pub(super) struct Source {
    pub(super) player: i64,
    pub(super) event: Option<i64>,
    pub(super) note: Option<String>,
    pub(super) reminder: Option<String>,
    pub(super) kind: String,
    pub(super) occurred_at: i64,
}

pub(super) enum Content {
    Test,
    Reminder,
    Event {
        character: i64,
        name: String,
        server: String,
        kind: String,
        amount: Option<i64>,
        stall_sale: Option<StallSale>,
    },
}

pub(super) fn content(db: &Connection, source: &Source) -> Result<Option<Content>> {
    match source.kind.as_str() {
        "test" => Ok(Some(Content::Test)),
        "reminder" => {
            let sql = format!("SELECT EXISTS(SELECT 1 FROM notes n JOIN note_reminders r ON r.note=n.id
                LEFT JOIN sroster_character c ON c.id=r.character
                WHERE n.owner=?1 AND n.id=?2 AND r.id=?3 AND r.fired=?4 AND
                (r.character IS NULL OR ({VISIBLE} AND EXISTS(
                    SELECT 1 FROM note_characters nc WHERE nc.note=n.id AND nc.character=r.character))))");
            let current: bool = db.query_row(
                &sql, params![source.player,source.note,source.reminder,source.occurred_at], |r|r.get(0),
            )?;
            Ok(current.then_some(Content::Reminder))
        }
        kind => {
            let rules = preferences(db, source.player)?;
            if kind != ITEM_WATCH && !rules.kinds.iter().any(|selected| selected == kind) {
                return Ok(None);
            }
            let sql = format!("SELECT c.id,c.name,c.server,e.amount,e.label,{} FROM character_events e
                JOIN sroster_character c ON c.id=e.character
                LEFT JOIN stall_sales s ON s.event=e.id AND ?4='stall_sale'
                WHERE e.id=?2 AND {EVENT_PRIVACY} AND {EVENT_ACCOUNT}
                AND (c.owner_id=?1 OR (?3 AND e.account IS c.account_id AND {VISIBLE}))
                AND NOT EXISTS(SELECT 1 FROM muted_group_alerts m WHERE m.player=?1 AND m.kind=?4 AND m.character=c.id)
                AND (e.kind!='entitlement_ending' OR EXISTS(SELECT 1 FROM premium_periods p
                    WHERE p.character=c.id AND p.account IS c.account_id AND p.expires_at>unixepoch()
                    AND json_extract(c.latest,'$.premium.period_ends_at')>unixepoch()
                    AND e.event_key=printf('premium:%d:%d:%d',p.account,p.cycle,e.amount))
                    OR EXISTS(SELECT 1 FROM vip_periods v
                    WHERE v.character=c.id AND v.account IS c.account_id AND v.expires_at>unixepoch()
                    AND json_extract(c.latest,'$.vip.period_ends_at')=v.expires_at
                    AND e.event_key=printf('vip:%d:%d:%d',v.account,v.expires_at,e.amount)))
                AND (e.kind!='no_progress' OR (e.account IS c.account_id
                    AND unixepoch(c.received_at)>=unixepoch()-90
                    AND EXISTS(SELECT 1 FROM sroster_installation i WHERE i.id=c.installation_id AND i.revoked_at IS NULL)
                    AND EXISTS(SELECT 1 FROM alert_no_progress_notices n WHERE n.event=e.id AND n.recipient=?1)))",
                StallSale::COLUMNS);
            let matched = db.query_row(
                &sql, params![source.player,source.event,rules.shared,kind],
                |r| Ok((Content::Event {
                    character:r.get(0)?, name:r.get(1)?, server:r.get(2)?, kind:kind.to_owned(),
                    amount: if matches!(kind, "level_up" | "no_progress" | "entitlement_ending") { r.get(3)? } else { None },
                    stall_sale: StallSale::from_row(r, 5)?,
                }, r.get::<_, Option<String>>(4)?)),
            ).optional()?;
            Ok(matched.filter(|(_, label)| {
                kind != ITEM_WATCH || label.as_deref().map(normalized_term).is_some_and(|label| {
                    rules.watch_terms.as_deref().unwrap_or_default().iter()
                        .any(|term| !term.is_empty() && label.contains(term.as_str()))
                })
            }).map(|(content, _)| content))
        }
    }
}

pub(super) fn audible(db: &Connection, source: &Source, now: i64) -> Result<bool> {
    Ok(source.kind == "test"
        || (quiet::permits(db,source.player,&source.kind,source.occurred_at)?
            && quiet::permits(db,source.player,&source.kind,now)?))
}

pub(super) fn label(kind: &str) -> &str {
    match kind {
        "game_disconnect" => "Disconnected from the game",
        "back_in_game" => "Back in game",
        "hunter" => "Hunter or trader nearby",
        "thief" => "Thief nearby",
        "offline" => "Character offline",
        "observed_bot_stop" => "Bot stopped on its own",
        "no_progress" => "Stuck: no progress",
        "level_up" => "Level up",
        "death" => "Died",
        "repeated_deaths" => "Three deaths in 30 minutes",
        "transport_death" => "Pet or transport died",
        "attack" => "Attacked by a player",
        "gm" => "GM nearby",
        "gm_message" => "GM message received",
        "private_message" => "Private message received",
        "unique" => "Unique spawned",
        "alchemy" => "Alchemy finished",
        "stall_sale" => "Stall sale",
        "entitlement_ending" => "Premium or VIP ending",
        "rare_drop" => "Rare equipment drop",
        "drop" => "Equipment drop",
        "drop_weapons" => "Weapon drop",
        "drop_armor" => "Armor drop",
        "drop_shields" => "Shield drop",
        "drop_accessories" => "Accessory drop",
        ITEM_WATCH => "Watched item acquired",
        _ => "Gameplay alert",
    }
}
