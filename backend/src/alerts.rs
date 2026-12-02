mod credentials;
mod delivery;
pub(crate) mod disconnects;
pub mod discord;
pub mod groups;
pub(crate) mod no_progress;
pub mod presence;
pub mod push;
pub mod quiet;
pub mod telegram;

pub(crate) use delivery::cancel_without_grant;

use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashSet;

use crate::{
    auth,
    consignment::Sale as ConsignmentSale,
    db::{ApiError, App, Result},
    history::{EVENT_ACCOUNT, EVENT_PRIVACY, StallSale, item_acquisition},
    items::DROP_EVENT_KIND,
    live::Change,
    roster::VISIBLE,
};

const KINDS: &[&str] = &[
    "game_disconnect",
    "back_in_game",
    "login_queue",
    "hunter",
    "thief",
    "offline",
    "observed_bot_stop",
    "no_progress",
    "level_up",
    "death",
    "repeated_deaths",
    "transport_death",
    "attack",
    "gm",
    "gm_message",
    "private_message",
    "unique",
    "alchemy",
    "stall_sale",
    "consignment_sale",
    "entitlement_ending",
    "rare_drop",
    "drop",
    "drop_weapons",
    "drop_armor",
    "drop_shields",
    "drop_accessories",
];
const ITEM_WATCH: &str = "item_watch";
const WATCH_LIMIT: usize = 100;
const WATCH_TERM_LENGTH: usize = 120;
const DEFAULTS: &[&str] = &[
    "game_disconnect",
    "offline",
    "observed_bot_stop",
    "level_up",
    "death",
    "repeated_deaths",
    "transport_death",
    "attack",
    "gm",
    "unique",
    "rare_drop",
];
const PROGRESS_MINUTES: &[i64] = &[1, 5, 10, 15, 20, 30, 60];
const DEFAULT_PROGRESS_MINUTES: i64 = 15;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preferences {
    revision: i64,
    in_app: bool,
    shared: bool,
    kinds: Vec<String>,
    no_progress_minutes: Option<i64>,
    watch_terms: Option<Vec<String>>,
    // The existing SQLite watch_terms column supplies these normalized match keys.
    #[serde(skip)]
    watch_keys: Vec<String>,
}

fn normalized_term(term: &str, turkish: bool) -> String {
    crate::native_labels::lower_label(&term.split_whitespace().collect::<Vec<_>>().join(" "), turkish)
}

fn normalize_watch_terms(terms: &[String]) -> Result<Vec<String>> {
    let invalid = || ApiError(StatusCode::BAD_REQUEST, "Use up to 100 different item watch terms of 1 to 120 characters.");
    if terms.len() > WATCH_LIMIT {
        return Err(invalid());
    }
    let mut unique = HashSet::new();
    terms.iter().map(|raw| {
        let normalized = normalized_term(raw, false);
        if raw.chars().any(char::is_control) || normalized.is_empty()
            || raw.chars().count() > WATCH_TERM_LENGTH
            || !unique.insert((normalized.clone(), normalized_term(raw, true))) {
            return Err(invalid());
        }
        Ok(normalized)
    }).collect()
}

fn parse_settings<T: serde::de::DeserializeOwned>(raw: &str) -> Result<T> {
    serde_json::from_str(raw).map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Alert settings unavailable."))
}

fn preferences(db: &Connection, player: i64) -> Result<Preferences> {
    let row = db
        .query_row(
            "SELECT revision,in_app,shared,kinds,no_progress_minutes,watch_terms,watch_term_labels
             FROM alert_preferences WHERE player=?1",
            [player],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, bool>(1)?,
                    r.get::<_, bool>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, Option<String>>(6)?,
                ))
            },
        )
        .optional()?;
    let Some((revision, in_app, shared, raw, minutes, watch, labels)) = row else {
        return Ok(Preferences {
            revision: 0,
            in_app: true,
            shared: false,
            kinds: DEFAULTS.iter().map(|s| s.to_string()).collect(),
            no_progress_minutes: Some(DEFAULT_PROGRESS_MINUTES),
            watch_terms: Some(Vec::new()),
            watch_keys: Vec::new(),
        });
    };
    Ok(Preferences {
        revision,
        in_app,
        shared,
        no_progress_minutes: Some(minutes),
        kinds: parse_settings(&raw)?,
        watch_terms: labels.as_deref().map(parse_settings).transpose()?,
        watch_keys: parse_settings(&watch)?,
    })
}

pub async fn settings(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let player = auth::user(&app, &headers).await?.id;
    Ok(Json(app.db(move |db| settings_snapshot(db, player)).await?))
}

pub(crate) fn settings_snapshot(db: &Connection, player: i64) -> Result<Value> {
    preferences(db, player).map(options)
}

fn options(mut prefs: Preferences) -> Value {
    if prefs.watch_terms.is_none() {
        prefs.watch_terms = Some(prefs.watch_keys.clone());
    }
    json!({"settings":prefs,"available":KINDS,"no_progress_options":PROGRESS_MINUTES})
}

pub async fn save(
    State(app): State<App>,
    headers: HeaderMap,
    Json(mut prefs): Json<Preferences>,
) -> Result<Json<Value>> {
    let player = auth::writer(&app, &headers).await?.id;
    let mut unique = HashSet::new();
    if prefs
        .kinds
        .iter()
        .any(|k| !KINDS.contains(&k.as_str()) || !unique.insert(k))
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Unknown or duplicate alert rule.",
        ));
    }
    if prefs.no_progress_minutes.is_some_and(|minutes| !PROGRESS_MINUTES.contains(&minutes)) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Choose a supported no-progress duration."));
    }
    let watch_keys = prefs.watch_terms.as_deref().map(normalize_watch_terms).transpose()?;
    let saved=app.db(move|db|{
        let tx=db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let previous = preferences(&tx, player)?;
        if previous.revision != prefs.revision {
            return Err(ApiError(StatusCode::CONFLICT, "Alert settings changed in another session."));
        }
        // A full settings save can echo legacy display keys without supplying the lost spelling.
        if previous.watch_terms.is_none() && prefs.watch_terms.as_ref() == Some(&previous.watch_keys) {
            prefs.watch_terms = None;
        }
        let delivery_changed = prefs.shared != previous.shared || prefs.kinds != previous.kinds
            || prefs.watch_terms.as_ref().is_some_and(|terms| Some(terms) != previous.watch_terms.as_ref());
        prefs.revision += 1;
        prefs.no_progress_minutes = prefs.no_progress_minutes.or(previous.no_progress_minutes);
        prefs.watch_terms = prefs.watch_terms.or(previous.watch_terms);
        prefs.watch_keys = watch_keys.unwrap_or(previous.watch_keys);
        tx.execute("INSERT INTO alert_preferences(player,revision,in_app,shared,kinds,no_progress_minutes,watch_terms,watch_term_labels)
            VALUES(?1,?2,?3,?4,?5,?6,?7,?8)
            ON CONFLICT(player) DO UPDATE SET revision=excluded.revision,in_app=excluded.in_app,shared=excluded.shared,
                kinds=excluded.kinds,no_progress_minutes=excluded.no_progress_minutes,watch_terms=excluded.watch_terms,
                watch_term_labels=excluded.watch_term_labels",
            params![player,prefs.revision,prefs.in_app,prefs.shared,json!(prefs.kinds).to_string(),prefs.no_progress_minutes,
                json!(prefs.watch_keys).to_string(),prefs.watch_terms.as_ref().map(|terms| json!(terms).to_string())])?;
        if delivery_changed {
            delivery::cancel_withdrawn_rules(&tx, player, &prefs)?;
        }
        tx.commit()?;
        Ok(prefs)
    }).await?;
    let _ = app.view_changes.send(Change::AlertSettings(player));
    Ok(Json(options(saved)))
}

/// Run inside the transaction that first accepted the source event.
pub fn event(db: &Connection, event: i64, kind: &str) -> Result<bool> {
    let acquired = item_acquisition(kind);
    if !acquired && !KINDS.contains(&kind) {
        return Ok(false);
    }
    let mut changed = false;
    if acquired || matches!(kind, "drop" | "rare_drop") {
        let (drop_kind, category, name, locale): (String, Option<String>, Option<String>, Option<i64>) = db.query_row(
            &format!("SELECT {DROP_EVENT_KIND},d.category,e.label,e.game_locale FROM character_events e
             LEFT JOIN drop_items d ON d.event=e.id AND d.source='equipment' WHERE e.id=?1"),
            [event], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )?;
        if !acquired {
            changed |= deliver(db, event, &drop_kind, None)?;
        }
        let rule = match category.as_deref() {
            Some("weapons") => Some("drop_weapons"),
            Some("armor") => Some("drop_armor"),
            Some("shields") => Some("drop_shields"),
            Some("accessories") => Some("drop_accessories"),
            _ => None,
        };
        if let Some(rule) = rule {
            changed |= deliver(db, event, rule, None)?;
        }
        if let Some(label) = name {
            let recipients = watch_recipients(db, event, &label, locale)?;
            if !recipients.is_empty() {
                changed |= deliver(db, event, ITEM_WATCH, Some(&json!(recipients).to_string()))?;
            }
        }
    } else {
        changed |= deliver(db, event, kind, None)?;
    }
    if kind == "death" && let Some(source) = repeated_death_source(db, event)? {
        changed |= deliver(db, source, "repeated_deaths", None)?;
    }
    Ok(changed)
}

fn repeated_death_source(db: &Connection, event: i64) -> Result<Option<i64>> {
    // A late death can complete a window ending at a death already in History.
    Ok(db.query_row(
        "SELECT candidate.id FROM character_events new_death
         JOIN character_events candidate ON candidate.character=new_death.character
            AND candidate.account IS new_death.account AND candidate.kind='death'
            AND candidate.at BETWEEN new_death.at AND new_death.at+1800
            AND (candidate.at,candidate.id)>=(new_death.at,new_death.id)
         WHERE new_death.id=?1 AND EXISTS (
            SELECT 1 FROM character_events prior WHERE prior.character=candidate.character
                AND prior.account IS candidate.account AND prior.kind='death'
                AND prior.at BETWEEN candidate.at-1800 AND candidate.at
                AND (prior.at,prior.id)<=(candidate.at,candidate.id)
            LIMIT 1 OFFSET 2
         ) ORDER BY candidate.at,candidate.id LIMIT 1",
        [event],
        |row| row.get(0),
    ).optional()?)
}

// The account predicate is also checked when reading or dispatching a receipt.
const EVENT_RECIPIENTS: &str = "WITH source AS (
        SELECT e.id,e.at,e.account,e.kind,e.private_owner,c.id AS character,c.owner_id,c.account_id FROM character_events e
        JOIN sroster_character c ON c.id=e.character WHERE e.id=?1
        AND (e.kind NOT IN ('login_queue','stall_sale','consignment_sale','entitlement_ending','item_trade','item_pickup','item_purchase') OR e.account IS c.account_id)
    ), recipients AS (
        SELECT s.owner_id AS recipient FROM source s WHERE s.kind!='no_progress'
          AND (s.private_owner IS NULL OR (s.private_owner=s.owner_id AND s.account IS s.account_id))
        UNION SELECT g.grantee_id FROM source s JOIN active_character_grants g ON g.character_id=s.character
          JOIN alert_preferences p ON p.player=g.grantee_id AND p.shared=1
          WHERE s.kind!='no_progress' AND s.private_owner IS NULL AND s.account IS s.account_id
        UNION SELECT n.recipient FROM source s JOIN alert_no_progress_notices n ON n.event=s.id
          WHERE s.kind='no_progress'
    )";

const EVENT_RULE_MATCH: &str = "(CASE WHEN ?2='item_watch' THEN
    r.recipient IN (SELECT value FROM json_each(?4))
    ELSE EXISTS(SELECT 1 FROM json_each(coalesce(p.kinds,?3)) WHERE value=?2) END)
    AND NOT EXISTS(SELECT 1 FROM muted_group_alerts m WHERE m.player=r.recipient AND m.kind=?2 AND m.character=s.character)";

fn matches_watch_words(label: &str, locale: Option<i64>, keys: &[String], terms: Option<&[String]>) -> bool {
    if let Some(terms) = terms && crate::native_labels::search_locale(locale).is_some() {
        let label = normalized_term(label, true);
        terms.iter().map(|term| normalized_term(term, true))
            .any(|term| !term.is_empty() && label.contains(&term))
    } else {
        let label = normalized_term(label, false);
        keys.iter().any(|term| !term.is_empty() && label.contains(term.as_str()))
    }
}

fn watch_recipients(db: &Connection, event: i64, label: &str, locale: Option<i64>) -> Result<Vec<i64>> {
    let mut statement = db.prepare(&format!("{EVENT_RECIPIENTS}
        SELECT r.recipient,p.watch_terms,p.watch_term_labels FROM recipients r
        JOIN alert_preferences p ON p.player=r.recipient WHERE json_array_length(p.watch_terms)>0"))?;
    let mut rows = statement.query([event])?;
    let mut matched = Vec::new();
    while let Some(row) = rows.next()? {
        let keys: Vec<String> = parse_settings(&row.get::<_, String>(1)?)?;
        let terms: Option<Vec<String>> = row.get::<_, Option<String>>(2)?
            .as_deref().map(parse_settings).transpose()?;
        if matches_watch_words(label, locale, &keys, terms.as_deref()) {
            matched.push(row.get(0)?);
        }
    }
    Ok(matched)
}

fn deliver(db: &Connection, event: i64, kind: &str, watch_recipients: Option<&str>) -> Result<bool> {
    // All channels use the same current character scope and explicit shared-alert opt-in.
    let inserted = db.execute(&format!("{EVENT_RECIPIENTS}
    INSERT INTO gameplay_alerts(recipient,event,kind,at)
    SELECT r.recipient,s.id,?2,s.at FROM recipients r CROSS JOIN source s LEFT JOIN alert_preferences p ON p.player=r.recipient
    WHERE coalesce(p.in_app,1)=1 AND {EVENT_RULE_MATCH}
        AND (?2!='repeated_deaths' OR NOT EXISTS(SELECT 1 FROM gameplay_alerts a JOIN character_events d ON d.id=a.event
           WHERE a.recipient=r.recipient AND a.kind=?2 AND d.character=s.character AND d.account IS s.account AND abs(d.at-s.at)<1800))
    ON CONFLICT(recipient,event,kind) DO NOTHING"),params![event,kind,json!(DEFAULTS).to_string(),watch_recipients])?;
    let due = if kind == "game_disconnect" { disconnects::delivery_due(db, event)? } else { None };
    discord::enqueue_event(db, event, kind, watch_recipients, due)?;
    push::enqueue_event(db, event, kind, watch_recipients, due)?;
    telegram::enqueue_event(db, event, kind, watch_recipients, due)?;
    Ok(inserted > 0)
}

fn visible() -> String {
    format!(
        "a.recipient=?1 AND (a.event IS NULL OR ({VISIBLE} AND {EVENT_PRIVACY} AND {EVENT_ACCOUNT}
            AND (c.owner_id=?1 OR e.account IS c.account_id)))"
    )
}
const SOURCES: &str = "FROM gameplay_alerts a LEFT JOIN character_events e ON e.id=a.event
    LEFT JOIN sroster_character c ON c.id=e.character
    LEFT JOIN alert_disconnect_events d ON d.event=e.id AND a.kind='game_disconnect'";

pub async fn inbox(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    app.db(move |db| {
        let tx = db.transaction()?;
        inbox_snapshot(&tx, viewer).map(Json)
    }).await
}

pub(crate) fn inbox_snapshot(db: &Connection, viewer: i64) -> Result<Value> {
    let scope = visible();
    let groups = format!("WITH allowed AS (
            SELECT a.id,a.at,a.read_at,d.batch,c.id AS character,c.name,c.server {SOURCES} WHERE {scope}
        ), entries AS (
            SELECT min(id) AS id,max(at) AS at,min(read_at IS NOT NULL) AS is_read,batch,count(*) AS members
            FROM allowed GROUP BY batch,CASE WHEN batch IS NULL THEN id END
        )");
    let unread: i64 = db.query_row(
        &format!("{groups} SELECT count(*) FROM entries WHERE NOT is_read"),
        [viewer], |row| row.get(0),
    )?;
    let mut query = db.prepare(&format!("{groups}
        SELECT a.id,a.kind,g.at,g.is_read,c.id,c.name,c.server,e.label,e.amount,p.region,p.x,p.y,p.zone,
            CASE WHEN g.members>1 THEN (SELECT json_group_array(json_object('character',member.character,'name',member.name,'server',member.server))
                FROM (SELECT character,name,server FROM allowed WHERE batch=g.batch ORDER BY server,name,character) member) END,
            {},{},r.context AS death_context {SOURCES} JOIN entries g ON g.id=a.id
            LEFT JOIN map_event_positions p ON p.event=e.id LEFT JOIN stall_sales s ON s.event=e.id AND a.kind='stall_sale'
            LEFT JOIN consignment_sales cs ON cs.event=e.id AND a.kind='consignment_sale'
            LEFT JOIN death_recaps r ON r.event=e.id AND a.kind='death' AND e.account=c.account_id
            ORDER BY g.at DESC,a.id DESC LIMIT 100", StallSale::COLUMNS, ConsignmentSale::COLUMNS))?;
    let rows = query.query_map([viewer], |r| {
        let position = match (r.get::<_,Option<i64>>(9)?,r.get::<_,Option<f64>>(10)?,r.get::<_,Option<f64>>(11)?) {
            (Some(region), Some(x), Some(y)) => {
                let mut point = json!({"region":region,"x":x,"y":y});
                if let Some(zone) = r.get::<_, Option<String>>(12)? {
                    point["zone"] = json!(zone);
                }
                Some(point)
            }
            _ => None,
        };
        let characters = r.get::<_, Option<String>>(13)?.map(|raw| serde_json::from_str::<Value>(&raw)
            .map_err(|error| rusqlite::Error::FromSqlConversionFailure(13, rusqlite::types::Type::Text, Box::new(error))))
            .transpose()?;
        let stall_sale = StallSale::from_row(r, 14)?;
        let label: Option<String> = r.get(7)?;
        let consignment_sale = ConsignmentSale::from_row(r, label.clone())?;
        let mut receipt = json!({"id":r.get::<_,i64>(0)?,"kind":r.get::<_,String>(1)?,"at":r.get::<_,i64>(2)?,
            "read":r.get::<_,bool>(3)?,"character":r.get::<_,Option<i64>>(4)?,"name":r.get::<_,Option<String>>(5)?,"server":r.get::<_,Option<String>>(6)?,
            "characters":characters,"label":label,"amount":r.get::<_,Option<i64>>(8)?,"position":position,
            "stall_sale":stall_sale.as_ref().map(StallSale::view)});
        if let Some(sale) = consignment_sale {
            receipt["consignment_sale"] = json!(sale);
        }
        if let Some(summary) = crate::history::death_recap::Summary::from_row(r)? {
            receipt["death_summary"] = json!(summary);
        }
        Ok(receipt)
    })?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(json!({"unread":unread,"alerts":rows}))
}

pub async fn read(
    State(app): State<App>,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> Result<StatusCode> {
    let viewer = auth::writer(&app, &headers).await?.id;
    app.db(move |db| {
        let scope = visible();
        let changed = db.execute(
            &format!(
                "WITH requested AS (SELECT d.batch {SOURCES} WHERE a.id=?2 AND {scope})
                UPDATE gameplay_alerts SET read_at=coalesce(read_at,unixepoch()) WHERE id IN (
                    SELECT a.id {SOURCES} WHERE {scope} AND (a.id=?2 OR d.batch=(SELECT batch FROM requested))
                )"
            ),
            params![viewer, id],
        )?;
        if changed == 0 {
            return Err(ApiError(StatusCode::NOT_FOUND, "Alert unavailable."));
        }
        Ok(())
    })
    .await?;
    let _ = app.view_changes.send(Change::AlertInbox(Some(viewer)));
    Ok(StatusCode::NO_CONTENT)
}

pub async fn read_all(State(app): State<App>, headers: HeaderMap) -> Result<StatusCode> {
    let viewer = auth::writer(&app, &headers).await?.id;
    let updated = app.db(move |db| {
        Ok(db.execute(&format!("UPDATE gameplay_alerts SET read_at=unixepoch() WHERE id IN (
            SELECT a.id {SOURCES} WHERE {} AND a.read_at IS NULL)", visible()), [viewer])?)
    }).await?;
    if updated > 0 {
        let _ = app.view_changes.send(Change::AlertInbox(Some(viewer)));
    }
    Ok(StatusCode::NO_CONTENT)
}

pub async fn test_delivery(State(app): State<App>, headers: HeaderMap) -> Result<StatusCode> {
    let viewer = auth::writer(&app, &headers).await?.id;
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if !preferences(&tx, viewer)?.in_app {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "In-app alerts are disabled.",
            ));
        }
        tx.execute(
            "INSERT INTO gameplay_alerts(recipient,kind,at) VALUES(?1,'test',unixepoch())",
            [viewer],
        )?;
        tx.commit()?;
        Ok(())
    })
    .await?;
    let _ = app.view_changes.send(Change::AlertInbox(Some(viewer)));
    Ok(StatusCode::CREATED)
}

#[cfg(test)]
mod tests;
