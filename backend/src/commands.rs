mod actions;
pub(crate) mod guild_donation;
pub(crate) mod guild_invite;
pub(crate) mod matching_password;
mod training_script;
pub(crate) mod alchemy;
pub(crate) mod mastery;
pub mod batch;
use crate::{
    auth,
    db::{ApiError, App, Result},
    live_measurements::Measurements,
    roster::{GAME_DISCONNECTED_AT, VISIBLE},
    sharing::permissions,
};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub(crate) const TRADE_LOOP_EDIT_LIMIT: u32 = 128;
pub(crate) const AWAITING_DISPATCH: &str = "(g.status='queued' OR (g.status='dispatched' AND EXISTS (
    SELECT 1 FROM command_dispatch d WHERE d.command=g.id AND d.authorized=0)))";
pub(crate) const SHARED_PICK_RECEIPT: &str =
    "(g.action='edit_pick_rules' AND json_extract(g.parameters,'$.scope') IS 'locale_shared')";

pub(crate) fn receipt_status_sql() -> String {
    format!("CASE WHEN g.expires<=unixepoch() AND {AWAITING_DISPATCH} THEN 'expired'
                  WHEN g.expires<=unixepoch() AND g.status='dispatched' THEN 'unconfirmed' ELSE g.status END")
}

pub(crate) fn notify_changed(app: &App, targets: impl IntoIterator<Item = i64>) {
    for target in targets {
        let _ = app.view_changes.send(crate::live::Change::Commands(target));
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewCommand {
    action: String,
    request_id: uuid::Uuid,
    #[serde(default = "empty_parameters")]
    parameters: Value,
}
fn empty_parameters() -> Value {
    json!({})
}

#[derive(Deserialize)]
pub struct Target {
    pub(crate) server: String,
    pub(crate) name: String,
}

#[derive(Deserialize)]
pub struct ClaimTarget {
    #[serde(flatten)]
    target: Target,
    game_session: Option<String>,
    #[serde(default)]
    authorize_dispatch: bool,
}

#[derive(Deserialize)]
pub struct DispatchTarget {
    #[serde(flatten)]
    target: Target,
    game_session: String,
}

#[derive(Deserialize)]
pub struct Ack {
    server: String,
    name: String,
    success: bool,
    #[serde(default)]
    arrival_observed: bool,
}

#[derive(Deserialize)]
pub struct ReceiptFilter {
    id: Option<uuid::Uuid>,
}

fn hidden() -> ApiError {
    ApiError(StatusCode::NOT_FOUND, "Target unavailable.")
}

fn command_access(action: &str, parameters: &Value) -> String {
    permissions::write_scope(required_permissions(action, parameters))
}

pub(crate) fn cancel_without_grant(db: &Connection, owner: i64, actor: i64) -> Result<Vec<(String, i64)>> {
    let mut query = db.prepare(
        &format!("SELECT g.id,g.target,g.action,g.parameters
         FROM sroster_character c JOIN gameplay_commands g ON g.target=c.id
         WHERE c.owner_id=?1 AND g.actor=?2 AND g.expires>unixepoch()
           AND {AWAITING_DISPATCH}"),
    )?;
    let pending = query.query_map(params![owner, actor], |row| Ok((
        row.get::<_, String>(0)?, row.get::<_, i64>(1)?, row.get::<_, String>(2)?,
        stored_json(row.get(3)?)?,
    )))?.collect::<rusqlite::Result<Vec<_>>>()?;

    let mut cancelled = Vec::new();
    for (id, target, action, parameters) in pending {
        let access = command_access(&action, &parameters);
        let allowed: bool = db.query_row(
            &format!("SELECT EXISTS(SELECT 1 FROM sroster_character c WHERE c.id=?2 AND {access})"),
            params![actor, target], |row| row.get(0),
        )?;
        if !allowed {
            db.execute("UPDATE gameplay_commands SET status='cancelled',completed=unixepoch() WHERE id=?1", [&id])?;
            cancelled.push((id, target));
        }
    }
    Ok(cancelled)
}

pub(crate) fn publish_grant_cancellations(app: &App, cancelled: Vec<(String, i64)>) {
    let targets = cancelled.into_iter().map(|(id, target)| {
        app.matching_passwords.discard(&id);
        target
    }).collect::<BTreeSet<_>>();
    notify_changed(app, targets);
}

pub(crate) fn withdraw_browser_commands(db: &Connection, session: &str) -> Result<()> {
    db.execute("UPDATE command_browser_sessions SET browser_session=NULL WHERE browser_session=?1", [session])?;
    Ok(())
}

fn required_permissions(action: &str, parameters: &Value) -> &'static [&'static str] {
    use permissions::*;
    match action {
        "start_bot" | "stop_bot" | "return_to_town" | "disconnect" | "set_profile"
        | "start_trace" | "stop_trace" | "reverse_return" | "walk_to" | "use_teleport" => &[RUN_BOT],
        "set_training_radius" | "set_training_area" | crate::profile_settings::training::EDIT_ACTION
        | crate::profile_settings::conditions::EDIT_ACTION | crate::profile_settings::flowers::EDIT_ACTION => &[TRAINING],
        training_script::ACTION if parameters["scope"] == "lure" => &[ATTACK],
        training_script::ACTION => &[TRAINING],
        "set_training" if crate::profile_settings::standalone::is_edit(action, parameters) => {
            if crate::profile_settings::standalone::writes_local_action(parameters) { &[CONDITIONS, RUN_BOT] } else { &[CONDITIONS] }
        }
        "set_training" => match parameters["changes"].as_object() {
            Some(changes) if changes.contains_key("loop.ConditionExecuteDuringScript") => {
                if changes.len() == 1 { &[CONDITIONS] } else { &[CONDITIONS, TRAINING] }
            }
            _ => &[TRAINING],
        },
        "set_attack" | "set_trace" => &[ATTACK],
        "set_protection" => &[PROTECTION],
        "set_town" | crate::town_buy::EDIT_ACTION => &[TOWN],
        "set_pick_filter" | crate::pick_rules::EDIT_ACTION => &[PICK_FILTER],
        "set_bot_notifications" => &[NOTIFICATIONS],
        "leave_party" | "set_party" | "set_guild" | "set_academy" | guild_invite::ACTION => &[SOCIAL],
        guild_donation::ACTION => &[SOCIAL, USE_ITEMS],
        "set_quest_options" | "set_trade_options" | "set_stall_options" | "set_auto_mastery"
        | crate::quest_catalog::rules::EDIT_ACTION | crate::trade_items::EDIT_ACTION | crate::stall_rules::EDIT_ACTION => &[ECONOMY],
        "set_auto_configure" | "set_pet" | "set_exchange" | crate::profile_settings::restore::ACTION => &[OTHER],
        "sort_inventory" | "start_trade" | "stop_trade" | "job_suit_on" | "job_suit_off" => &[USE_ITEMS],
        action if alchemy::ACTIONS.contains(&action) => &[USE_ITEMS],
        _ => &[],
    }
}

pub async fn list(
    State(app): State<App>,
    Path(id): Path<i64>,
    headers: HeaderMap,
    Query(filter): Query<ReceiptFilter>,
) -> Result<Json<Value>> {
    let user = auth::user(&app, &headers).await?;
    app.db(move|db|{
        let tx=db.transaction()?;
        snapshot(&tx, user.id, id, filter.id).map(Json)
    }).await
}

pub(crate) fn snapshot(tx: &Connection, viewer: i64, id: i64, receipt: Option<uuid::Uuid>) -> Result<Value> {
        let (owner,account):(i64,Option<i64>)=tx.query_row(&format!("SELECT c.owner_id,c.account_id FROM sroster_character c WHERE {VISIBLE} AND c.id=?2"),params![viewer,id],|r|Ok((r.get(0)?,r.get(1)?)))?;
        let status = receipt_status_sql();
        let mut q=tx.prepare(&format!("SELECT id,action,{status},
            created,completed,json_remove(parameters,'$.password_proof'),arrival_observed FROM gameplay_commands g WHERE target=?1 AND (?2 OR EXISTS
              (SELECT 1 FROM command_accounts a WHERE a.command=g.id AND a.account IS ?3))
              AND (NOT {SHARED_PICK_RECEIPT} OR (?2 AND g.actor=?4))
              AND (?5 IS NULL OR g.id=?5) ORDER BY rowid DESC LIMIT 20"))?;
        let receipt=receipt.map(|id|id.to_string());
        let rows=q.query_map(params![id,viewer==owner,account,viewer,receipt],|r|Ok(json!({"id":r.get::<_,String>(0)?,"action":r.get::<_,String>(1)?,"status":r.get::<_,String>(2)?,
            "created":r.get::<_,i64>(3)?,"completed":r.get::<_,Option<i64>>(4)?,"parameters":stored_json(r.get(5)?)?,
            "arrival_observed":r.get::<_,bool>(6)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(json!({"commands":rows}))
}

pub async fn queue(
    State(app): State<App>,
    Path(id): Path<i64>,
    headers: HeaderMap,
    Json(req): Json<NewCommand>,
) -> Result<(StatusCode, Json<Value>)> {
    let user = auth::writer(&app, &headers).await?;
    let parameters = actions::parameters(&req.action, req.parameters)?;
    let measurements = app.live_measurements.clone();
    let command = app
        .db(move |db| {
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let command = enqueue(&tx, &measurements, &user, id, &req.action, req.request_id, &parameters)?;
            tx.commit()?;
            Ok(command)
        })
        .await?;
    notify_changed(&app, [id]);
    Ok((StatusCode::ACCEPTED, Json(json!({"id":command}))))
}

// Single and bulk actions use the same checks inside the caller's transaction.
fn enqueue(
    db: &Connection,
    measurements: &Measurements,
    user: &auth::User,
    character: i64,
    action: &str,
    request_id: uuid::Uuid,
    parameters: &Value,
) -> Result<String> {
    let session = user.session_digest();
    let (actor, _, _) = auth::deletion::live_unlocked(db, session)?;
    if actor != user.id {
        return Err(auth::unauthenticated());
    }
    let key = request_id.to_string();
    let access = command_access(action, parameters);
    let sql = format!("SELECT c.installation_id,unixepoch()-unixepoch(c.received_at),
        i.revoked_at IS NULL AND {GAME_DISCONNECTED_AT} IS NULL,c.latest
        FROM sroster_character c JOIN sroster_installation i ON i.id=c.installation_id WHERE {access} AND c.id=?2");
    let (installation, age, active, latest): (i64, i64, bool, Value) = db
        .query_row(&sql, params![actor, character], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, stored_json(r.get(3)?)?))
        })
        .optional()?
        .ok_or_else(hidden)?;
    let prior = db.query_row("SELECT id,target,action,parameters FROM gameplay_commands WHERE actor=?1 AND request_id=?2",
        params![actor, key], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?, stored_json(r.get(3)?)?))).optional()?;
    if let Some((old, target, previous, old_parameters)) = prior {
        if target == character && action == previous && parameters == &old_parameters {
            return Ok(old);
        }
        return Err(ApiError(StatusCode::CONFLICT, "Request ID already used."));
    }
    if age > 90 || !active || !control_enabled(db, measurements, character, action, parameters, latest)?
        || !matches_saved_frame(db, action, actor, character, parameters)?
    {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "The target is offline, the control is disabled, or the setting has changed.",
        ));
    }
    if action == training_script::ACTION {
        training_script::source(db, actor, character, parameters)?;
    }
    if action == guild_donation::ACTION && guild_donation::already_used(db, character, parameters)? {
        return Err(ApiError(StatusCode::CONFLICT, "A donation already used this guild observation."));
    }
    if action == guild_invite::ACTION && guild_invite::pending(db, character)? {
        return Err(ApiError(StatusCode::CONFLICT, "A guild invitation is already pending."));
    }
    let cmd = uuid::Uuid::new_v4().to_string();
    db.execute("INSERT INTO gameplay_commands (id,request_id,actor,target,installation,action,parameters,status,created,expires)
        VALUES (?1,?2,?3,?4,?5,?6,?7,'queued',unixepoch(),unixepoch()+60)",
        params![cmd, key, actor, character, installation, action, parameters.to_string()])?;
    db.execute("INSERT INTO command_browser_sessions(command,browser_session) VALUES(?1,?2)", params![cmd,session])?;
    Ok(cmd)
}

fn stored_json(raw: String) -> rusqlite::Result<Value> {
    serde_json::from_str(&raw).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
    })
}

fn control_enabled(db: &Connection, measurements: &Measurements, character: i64, action: &str,
    parameters: &Value, mut report: Value,
) -> Result<bool> {
    let state: &[&str] = match action {
        "start_trade" | "stop_trade" => &["trading", "dead"],
        "set_trade_options" if actions::is_trade_loop_edit(action, parameters) => &["trading"],
        "start_trace" | "job_suit_on" | "job_suit_off" | "reverse_return" => &["dead"],
        _ => return Ok(actions::enabled(action, parameters, &report)),
    };
    if let Some(fields) = report.as_object_mut() {
        let sample = measurements.current_values(db, character)?;
        let values = sample.as_ref().map(|sample| &sample.values);
        for &key in state {
            if let Some(value) = values.and_then(|values| values.get(key)).and_then(Value::as_bool) {
                fields.insert(key.into(), Value::Bool(value));
            }
        }
        let scoped_fields: &[&str] = match action {
            "start_trace" if fields.get("trace_targets_live") == Some(&Value::Bool(true)) => &["trace_targets"],
            "job_suit_on" | "job_suit_off" if fields.get("job_suit_live") == Some(&Value::Bool(true)) =>
                &crate::live_measurements::JOB_SUIT_FIELDS,
            "reverse_return" if fields.get("reverse_controls_live") == Some(&Value::Bool(true)) =>
                &crate::live_measurements::REVERSE_LIVE_FIELDS,
            _ => &[],
        };
        for &key in scoped_fields {
            fields.remove(key);
            if let Some(value) = values.and_then(|values| values.get(key)) {
                fields.insert(key.into(), value.clone());
            }
        }
    }
    Ok(actions::enabled(action, parameters, &report))
}

fn matches_saved_frame(db: &Connection, action: &str, actor: i64, character: i64, parameters: &Value) -> Result<bool> {
    if actions::is_trade_loop_edit(action, parameters) {
        return Ok(true); // The current report carries the revision of the entire native list.
    }
    if matching_password::is_edit(parameters) {
        return matching_password::matches_frame(db, action, character, parameters);
    }
    if action == training_script::ACTION {
        return training_script::Assignment::parse(parameters.clone())?.matches_saved_target(db, character);
    }
    if action == crate::pick_rules::EDIT_ACTION {
        return crate::pick_rules::matches_saved_edit(db, actor, character, parameters);
    }
    if action == crate::town_buy::EDIT_ACTION {
        return crate::town_buy::matches_saved_edit(db, character, parameters);
    }
    if action == crate::trade_items::EDIT_ACTION {
        return crate::trade_items::matches_saved_edit(db, character, parameters);
    }
    if action == crate::stall_rules::EDIT_ACTION {
        return crate::stall_rules::matches_saved_edit(db, character, parameters);
    }
    if action == crate::quest_catalog::rules::EDIT_ACTION {
        return crate::quest_catalog::rules::matches_saved_edit(db, character, parameters);
    }
    if action == "set_auto_mastery" {
        return mastery::matches_saved_edit(db, character, parameters);
    }
    if action == "use_teleport" {
        let tp = actions::UseTeleport::parse(parameters.clone())?;
        return crate::world3d::scene::teleport_allowed(
            db,
            character,
            tp.expected_region,
            tp.source_id,
            tp.destination_id,
        );
    }
    crate::profile_settings::matches_saved_frame(db, action, character, parameters)
}

pub(crate) fn target(db: &Connection, hash: &str, server: &str, name: &str) -> Result<(i64, i64)> {
    let install: i64 = db
        .query_row(
            "SELECT id FROM sroster_installation WHERE credential_digest=?1 AND revoked_at IS NULL",
            [hash],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(auth::unauthenticated)?;
    let id = db
        .query_row(
            "SELECT id FROM sroster_character WHERE installation_id=?1 AND server=?2 AND name=?3
        AND unixepoch(received_at)>=unixepoch()-90",
            params![install, server, name],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(hidden)?;
    Ok((install, id))
}

fn check_game_session(db: &Connection, character: i64, installation: i64, session: &str) -> Result<()> {
    let current: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM social_frames f JOIN sroster_character c ON c.id=f.character
         WHERE c.id=?1 AND f.installation=?2 AND f.account IS c.account_id AND f.session=?3
           AND f.game_disconnected_at IS NULL)",
        params![character, installation, session], |row| row.get(0),
    )?;
    if !current {
        return Err(ApiError(StatusCode::CONFLICT, "The publisher game session has not been accepted."));
    }
    Ok(())
}

fn can_dispatch(db: &Connection, measurements: &Measurements, command: &str, actor: i64, character: i64,
    action: &str, parameters: &Value,
) -> Result<bool> {
    let access = command_access(action, parameters);
    let latest = db.query_row(
        &format!("SELECT c.latest FROM sroster_character c
          JOIN command_accounts a ON a.command=?3 AND a.account IS c.account_id
          LEFT JOIN social_frames f ON f.character=c.id AND f.installation=c.installation_id AND f.account IS c.account_id
          WHERE {access} AND c.id=?2 AND f.game_disconnected_at IS NULL
            AND (a.game_session IS NULL OR a.game_session=f.session)
            AND NOT EXISTS (
                SELECT 1 FROM command_browser_sessions b WHERE b.command=a.command AND NOT EXISTS (
                    SELECT 1 FROM web_sessions s LEFT JOIN dashboard_pins p ON p.player=s.player
                    LEFT JOIN dashboard_unlocks u ON u.session=s.digest
                    WHERE s.digest=b.browser_session AND s.player=?1 AND s.expires>unixepoch()
                        AND (p.player IS NULL OR u.session IS NOT NULL)))"),
        params![actor, character, command], |row| stored_json(row.get(0)?),
    ).optional()?;
    let Some(report) = latest else { return Ok(false) };
    Ok(control_enabled(db, measurements, character, action, parameters, report)?
        && matches_saved_frame(db, action, actor, character, parameters)?)
}

pub async fn next(
    State(app): State<App>,
    headers: HeaderMap,
    Json(ClaimTarget { target: me, game_session, authorize_dispatch }): Json<ClaimTarget>,
) -> Result<Json<Value>> {
    let hash = crate::telemetry::installation_hash(&headers)?;
    if (authorize_dispatch && game_session.is_none())
        || game_session.as_deref().is_some_and(|session| !crate::social::valid_session(session))
    {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid gameplay command session."));
    }
    let secrets = app.matching_passwords.clone();
    let measurements = app.live_measurements.clone();
    let (id, updated, command)=app.db(move|db|{
        let tx=db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (installation,id)=target(&tx,&hash,&me.server,&me.name)?;
        if let Some(session) = game_session.as_deref() {
            check_game_session(&tx, id, installation, session)?;
        }
        // Failed deliveries never re-run. A later request can explicitly queue a new command.
        let mut updated = false;
        loop{
            let row:Option<(String,String,i64,i64,Value)>=tx.query_row("SELECT id,action,actor,expires,parameters FROM gameplay_commands
                WHERE target=?1 AND installation=?2 AND status='queued' AND expires>unixepoch() ORDER BY rowid LIMIT 1",
                params![id,installation],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,stored_json(r.get(4)?)?))).optional()?;
            let Some((cmd,action,actor,expires,mut parameters))=row else {tx.commit()?; return Ok((id, updated, Value::Null));};
            updated = true;
            let password_change = matching_password::is_edit(&parameters);
            if !can_dispatch(&tx, &measurements, &cmd, actor, id, &action, &parameters)? {
                if password_change { secrets.discard(&cmd); }
                tx.execute("UPDATE gameplay_commands SET status='cancelled',completed=unixepoch() WHERE id=?1",[cmd])?;
                continue;
            }
            let password = if password_change {
                let Some(password) = secrets.take(&tx, &cmd, actor)? else {
                    tx.execute("UPDATE gameplay_commands SET status='cancelled',completed=unixepoch() WHERE id=?1",[cmd])?;
                    continue;
                };
                if let Some(fields) = parameters.as_object_mut() { fields.remove("password_proof"); }
                Some(password)
            } else { None };
            let script = if action == training_script::ACTION {
                match training_script::source(&tx, actor, id, &parameters) {
                    Ok(script) => script,
                    Err(error) if matches!(error.0, StatusCode::BAD_REQUEST | StatusCode::NOT_FOUND) => {
                        tx.execute("UPDATE gameplay_commands SET status='cancelled',completed=unixepoch() WHERE id=?1",[cmd])?;
                        continue;
                    }
                    Err(error) => return Err(error),
                }
            } else { None };
            tx.execute("UPDATE gameplay_commands SET status='dispatched' WHERE id=?1",[&cmd])?;
            let dispatch_session = game_session.as_deref().filter(|_| authorize_dispatch);
            if let Some(session) = dispatch_session {
                tx.execute("INSERT INTO command_dispatch(command,game_session) VALUES(?1,?2)", params![cmd,session])?;
            }
            tx.commit()?;
            let mut result=json!({"id":cmd,"action":action,"parameters":parameters,"expires":expires,"server":me.server,"name":me.name});
            if dispatch_session.is_some() {
                result["authorize_dispatch"] = json!(true);
                if action == "return_to_town" {
                    result["observe_return_arrival"] = json!(true);
                } else if action == "reverse_return" && result["parameters"]["mode"] == "party_member" {
                    result["observe_party_reverse_arrival"] = json!(true);
                }
            }
            if let Some(script) = script {
                result["script"]=json!(script);
            }
            if let Some(password) = password {
                result["matching_password"] = json!(password);
            }
            return Ok((id, updated, result));
        }
    }).await?;
    if updated {
        notify_changed(&app, [id]);
    }
    Ok(Json(json!({"command":command})))
}

pub async fn authorize(
    State(app): State<App>,
    Path(cmd): Path<uuid::Uuid>,
    headers: HeaderMap,
    Json(DispatchTarget { target: me, game_session }): Json<DispatchTarget>,
) -> Result<StatusCode> {
    let hash = crate::telemetry::installation_hash(&headers)?;
    if !crate::social::valid_session(&game_session) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid gameplay command session."));
    }
    let cmd = cmd.to_string();
    let measurements = app.live_measurements.clone();
    let (id, allowed) = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (installation, id) = target(&tx, &hash, &me.server, &me.name)?;
        check_game_session(&tx, id, installation, &game_session)?;
        let (actor, action, parameters): (i64, String, Value) = tx.query_row(
            "SELECT g.actor,g.action,g.parameters FROM gameplay_commands g JOIN command_dispatch d ON d.command=g.id
             WHERE g.id=?1 AND g.target=?2 AND g.installation=?3 AND g.status='dispatched'
               AND g.expires>unixepoch() AND d.game_session=?4 AND d.authorized=0",
            params![cmd, id, installation, game_session], |row| Ok((row.get(0)?, row.get(1)?, stored_json(row.get(2)?)?)),
        ).optional()?.ok_or_else(hidden)?;
        let mut allowed = can_dispatch(&tx, &measurements, &cmd, actor, id, &action, &parameters)?;
        if allowed && action == training_script::ACTION {
            match training_script::source(&tx, actor, id, &parameters) {
                Ok(_) => {},
                Err(error) if matches!(error.0, StatusCode::BAD_REQUEST | StatusCode::NOT_FOUND) => allowed = false,
                Err(error) => return Err(error),
            }
        }
        if allowed {
            tx.execute("UPDATE command_dispatch SET authorized=1 WHERE command=?1", [&cmd])?;
        } else {
            tx.execute("UPDATE gameplay_commands SET status='cancelled',completed=unixepoch() WHERE id=?1", [&cmd])?;
        }
        tx.commit()?;
        Ok((id, allowed))
    }).await?;
    if !allowed {
        notify_changed(&app, [id]);
        return Err(ApiError(StatusCode::FORBIDDEN, "Gameplay command is no longer authorized."));
    }
    Ok(StatusCode::NO_CONTENT)
}

pub async fn ack(
    State(app): State<App>,
    Path(cmd): Path<String>,
    headers: HeaderMap,
    Json(result): Json<Ack>,
) -> Result<StatusCode> {
    let hash = crate::telemetry::installation_hash(&headers)?;
    if result.arrival_observed && !result.success {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Arrival requires successful gameplay readback."));
    }
    let (id, updated, reminders_changed) = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (install, id) = target(&tx, &hash, &result.server, &result.name)?;
        let state = if result.success { "done" } else { "failed" };
        let action:Option<String> = tx.query_row(
            "UPDATE gameplay_commands SET status=?1,completed=unixepoch(),arrival_observed=?7
             WHERE id=?2 AND target=?3 AND installation=?4 AND status='dispatched'
                AND (?1='failed' OR NOT EXISTS(SELECT 1 FROM command_dispatch d WHERE d.command=?2 AND d.authorized=0))
                AND (NOT ?7 OR (expires>unixepoch() AND (
                    (action='reverse_return' AND json_extract(parameters,'$.mode')='place')
                    OR ((action='return_to_town' OR (action='reverse_return' AND json_extract(parameters,'$.mode')='party_member'))
                        AND EXISTS(
                        SELECT 1 FROM command_dispatch d
                        JOIN social_frames f ON f.character=?3 AND f.installation=?4 AND f.session=d.game_session
                        JOIN sroster_character c ON c.id=f.character AND c.account_id IS f.account
                        JOIN command_accounts a ON a.command=d.command AND a.account IS f.account
                        WHERE d.command=?2 AND d.authorized=1 AND f.game_disconnected_at IS NULL
                    ))
                )))
                AND ((action NOT IN (?5,?6,'reverse_return') AND json_type(parameters,'$.password_change') IS NULL)
                    OR EXISTS(SELECT 1 FROM command_accounts a JOIN sroster_character c
                    ON c.id=?3 AND c.account_id IS a.account WHERE a.command=?2)) RETURNING action",
            params![state, cmd, id, install, guild_donation::ACTION, guild_invite::ACTION, result.arrival_observed], |r|r.get(0)
        ).optional()?;
        if result.success {
            if let Some(action)=action.as_deref() {crate::history::command(&tx,id,&cmd,action)?;}
        }
        let mut reminders_changed = false;
        match action.as_deref(){
            Some("return_to_town") if result.arrival_observed => {
                crate::roster::returns::save_command(&tx, &cmd)?;
            },
            Some("stop_bot") if result.success => {
                let same_account:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM command_accounts a JOIN sroster_character c
                    ON c.id=?1 AND c.account_id IS a.account WHERE a.command=?2)",params![id,cmd],|r|r.get(0))?;
                if same_account {reminders_changed = crate::reminders::bot_stopped(&tx,id,chrono::Utc::now().timestamp())?;}
            },
            Some(_) => {},
            None => {
                let already:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM gameplay_commands
                    WHERE id=?1 AND target=?2 AND installation=?3 AND status=?4 AND arrival_observed=?7
                    AND ((action NOT IN (?5,?6,'reverse_return') AND NOT (?7 AND action='return_to_town'))
                    OR EXISTS(SELECT 1 FROM command_accounts a JOIN sroster_character c
                        ON c.id=?2 AND c.account_id IS a.account WHERE a.command=?1)))",
                    params![cmd,id,install,state,guild_donation::ACTION,guild_invite::ACTION,result.arrival_observed],|r|r.get(0))?;
                if !already{return Err(hidden());}
            }
        }
        tx.commit()?;
        Ok((id, action.is_some(), reminders_changed))
    })
    .await?;
    if updated {
        notify_changed(&app, [id]);
    }
    if reminders_changed {
        let _ = app.view_changes.send(crate::live::Change::ReminderInbox(None));
    }
    Ok(StatusCode::NO_CONTENT)
}
