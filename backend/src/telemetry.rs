use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode, header},
};
use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

use crate::{
    alerts::presence,
    auth,
    db::{ApiError, App, Result},
    gold::storage::ExactStorage,
};

fn bad() -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, "Invalid character report.")
}

fn session_events(input: &Value) -> Option<Value> {
    let started_at = input["started_at"].as_i64().filter(|at| *at > 0)?;
    let count = |key: &str| input[key].as_u64().and_then(|n| u32::try_from(n).ok());
    let (deaths, drops, rare_drops) = (count("deaths")?, count("drops")?, count("rare_drops")?);
    (rare_drops <= drops).then(|| json!({"started_at":started_at,"deaths":deaths,"drops":drops,"rare_drops":rare_drops}))
}
pub fn label(s: &str, max: usize) -> bool {
    !s.trim().is_empty() && s.chars().count() <= max && !s.chars().any(char::is_control)
}

pub(crate) fn profile_name(name: &str) -> bool {
    name.is_empty()
        || (label(name, 120)
            && !name.ends_with([' ', '.'])
            && !name.chars().any(|ch| "<>:\"/\\|?*".contains(ch)))
}
pub(crate) fn hex_revision(value: &str) -> bool {
    value.len() == 64
        && value.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
pub(crate) fn trace_player(name: &str) -> bool {
    label(name, 64) && name == name.trim()
}
fn number(v: &Value) -> bool {
    v.as_f64().is_some_and(|n| n.abs() <= 1e16)
}

fn stock_count(v: &Value) -> bool {
    v.as_u64().is_some_and(|n| n <= 9_007_199_254_740_991)
}

fn trade_transport_choices(input: &Value) -> Option<Vec<Value>> {
    let rows = input.as_array().filter(|rows| rows.len() <= 128)?;
    let mut models = BTreeSet::new();
    rows.iter().map(|row| {
        let model = row["model"].as_u64().and_then(|id| u32::try_from(id).ok())
            .filter(|&id| id > 0 && models.insert(id))?;
        let name = row["name"].as_str().filter(|name| label(name, 120))?;
        Some(json!({"model":model,"name":name}))
    }).collect()
}

type Sample = (i64, i64, f64, Option<f64>, f64);
const XP_RATE_WINDOW_SECONDS: i64 = 330;
// Allow one 30-second report cycle and scheduling jitter. Individual live
// frames must still meet their six-second lease during the handoff.
const MAX_SNAPSHOT_HANDOFF_SECONDS: i64 = 45;
pub(crate) const REPORT_CLOCK_SKEW: i64 = 75;

#[derive(Deserialize)]
pub struct Report {
    pub version: i64,
    pub at: i64,
    pub name: String,
    pub server: String,
    pub level: i64,
    pub game_account_id: Option<i64>,
    #[serde(flatten)]
    pub measurements: Map<String, Value>,
}

pub(crate) fn clean(level: i64, input: &Map<String, Value>) -> Map<String, Value> {
    clean_with_instances(level, input, crate::items::EquipmentInstance::stored)
}

fn clean_with_instances(
    level: i64,
    input: &Map<String, Value>,
    instance: impl Fn(&Value) -> crate::items::EquipmentInstance,
) -> Map<String, Value> {
    let mut out = Map::new();
    out.insert("level".into(), json!(level));
    if let Some(activity) = input.get("bot_activity").and_then(Value::as_str).filter(|s| label(s, 96)) {
        out.insert("bot_activity".into(), json!(activity));
    }
    if let Some(build) = input.get("native_asset_build").and_then(Value::as_str).filter(|build| hex_revision(build)) {
        out.insert("native_asset_build".into(), json!(build));
    }
    if let Some(revision) = input.get("quest_catalog_revision").and_then(Value::as_str).filter(|revision| hex_revision(revision)) {
        out.insert("quest_catalog_revision".into(), json!(revision));
    }
    if let Some(revision) = input.get("quest_rules_revision").and_then(Value::as_str).filter(|revision| hex_revision(revision)) {
        out.insert("quest_rules_revision".into(), json!(revision));
    }
    if let Some(revision) = input.get("pick_rules_revision").and_then(Value::as_str).filter(|revision| hex_revision(revision)) {
        out.insert("pick_rules_revision".into(), json!(revision));
        if input.get("pick_rules_ez") == Some(&Value::Bool(true)) {
            out.insert("pick_rules_ez".into(), json!(true));
        }
    }
    if let Some(source) = input.get("pick_rules_source").and_then(Value::as_str)
        .filter(|source| matches!(*source, "personal" | "locale_shared" | "unconfirmed"))
    {
        out.insert("pick_rules_source".into(), json!(source));
    }
    if let Some(revision) = input.get("town_buy_revision").and_then(Value::as_str).filter(|revision| hex_revision(revision)) {
        out.insert("town_buy_revision".into(), json!(revision));
    }
    if let Some(revision) = input.get("trade_items_revision").and_then(Value::as_str).filter(|revision| hex_revision(revision)) {
        out.insert("trade_items_revision".into(), json!(revision));
    }
    if let Some(revision) = input.get("stall_rules_revision").and_then(Value::as_str).filter(|revision| hex_revision(revision)) {
        out.insert("stall_rules_revision".into(), json!(revision));
    }
    for key in [
        "hp",
        "mp",
        "hp_max",
        "mp_max",
        "xp",
        "max_xp",
        "sp",
        "durability",
        "x",
        "y",
        "gold",
        "bank_gold",
        "free_slots",
        "party_size",
        "radius",
    ] {
        if let Some(v) = input.get(key).filter(|v| number(v)) {
            out.insert(key.into(), v.clone());
        }
    }
    if let Some(scrolls) = input.get("scrolls").filter(|count| stock_count(count)) {
        out.insert("scrolls".into(), scrolls.clone());
    }
    if let Some(radius) = input
        .get("pick_radius")
        .and_then(Value::as_f64)
        .filter(|r| r.is_finite() && *r >= 0.0)
    {
        out.insert("pick_radius".into(), json!(radius));
    }
    if let Some(ratio) = input.get("exp_ratio").and_then(Value::as_f64).filter(|ratio| (0.0..=100.0).contains(ratio)) {
        out.insert("exp_ratio".into(), json!(ratio));
    }
    if let Some(gold) = input.get("gold_per_loop").and_then(Value::as_i64)
        .filter(|gold| (-9_007_199_254_740_991..=9_007_199_254_740_991).contains(gold))
    {
        out.insert("gold_per_loop".into(), json!(gold));
    }
    if let Some(native) = input.get("native_sp").and_then(Value::as_object) {
        let mut readings = Map::new();
        for field in ["per_minute", "per_hour", "gained"] {
            if let Some(value) = native.get(field).filter(|value| {
                value.as_f64().is_some_and(|number| number.abs() <= 9_007_199_254_740_991.0)
            }) {
                readings.insert(field.into(), value.clone());
            }
        }
        if !readings.is_empty() {
            out.insert("native_sp".into(), Value::Object(readings));
        }
    }
    for key in ["job_xp", "job_max_xp", "kill_count"] {
        if let Some(v) = input
            .get(key)
            .and_then(Value::as_u64)
            .filter(|v| *v <= 9_007_199_254_740_991)
        {
            out.insert(key.into(), json!(v));
        }
    }
    if let Some(events) = input.get("session_events").and_then(session_events) {
        out.insert("session_events".into(), events);
    }
    if let Some(goods) = input.get("job_goods").and_then(Value::as_object) {
        let mut counts = Map::new();
        for source in ["pouch_units", "transport_units"] {
            if let Some(units) = goods
                .get(source)
                .and_then(Value::as_u64)
                .filter(|units| *units <= 9_007_199_254_740_991)
            {
                counts.insert(source.into(), json!(units));
            }
        }
        if !counts.is_empty() {
            out.insert("job_goods".into(), Value::Object(counts));
        }
    }
    for key in ["job_level", "game_locale"] {
        if let Some(value) = input.get(key).and_then(Value::as_u64).filter(|v| (1..=255).contains(v)) {
            out.insert(key.into(), json!(value));
        }
    }
    if let Some(model) = input
        .get("model")
        .and_then(Value::as_u64)
        .filter(|id| (1..=u32::MAX as u64).contains(id))
    {
        out.insert("model".into(), json!(model));
    }
    for key in ["region", "camp_region"] {
        if let Some(region) = input
            .get(key)
            .and_then(Value::as_i64)
            .filter(|r| (-32768..=65535).contains(r))
        {
            out.insert(key.into(), json!(region.rem_euclid(65536)));
        }
    }
    for key in ["camp_x", "camp_y", "camp_z", "z"] {
        if let Some(value) = input
            .get(key)
            .and_then(Value::as_f64)
            .filter(|n| n.abs() <= 1_000_000.0)
        {
            out.insert(key.into(), json!(value));
        }
    }
    for key in [
        "weapon", "shield", "zone", "camp", "role", "job_name", "job_type", "guild",
    ] {
        if let Some(v) = input
            .get(key)
            .and_then(Value::as_str)
            .filter(|v| label(v, 120))
        {
            out.insert(key.into(), json!(v));
        }
    }
    // phBot names its default profile with the empty string.
    if let Some(profile) = input
        .get("profile")
        .and_then(Value::as_str)
        .filter(|p| p.is_empty() || label(p, 120))
    {
        out.insert("profile".into(), json!(profile));
    }
    if out.get("profile").and_then(Value::as_str).is_some_and(profile_name)
        && let Some(loop_state) = input.get("trade_loop")
        && let Some(runs) = loop_state["runs"].as_u64().and_then(|count| u32::try_from(count).ok())
        && let Some(revision) = loop_state["revision"].as_str().filter(|revision| hex_revision(revision))
    {
        out.insert("trade_loop".into(), json!({"runs":runs,"revision":revision}));
        if (1..=crate::commands::TRADE_LOOP_EDIT_LIMIT).contains(&runs)
            && input.get("bot_controls").and_then(Value::as_bool) == Some(true)
            && input.get("trade_loop_edit").and_then(Value::as_bool) == Some(true) {
            out.insert("trade_loop_edit".into(), json!(true));
        }
    }
    if out.get("game_locale").and_then(Value::as_u64) == Some(22)
        && let Some(choices) = input.get("trade_transport_choices").and_then(trade_transport_choices)
    {
        out.insert("trade_transport_choices".into(), json!(choices));
    }
    if out.get("game_locale").and_then(Value::as_u64) == Some(22)
        && input.get("combat_live").and_then(Value::as_bool) == Some(true)
    {
        out.insert("combat_live".into(), json!(true));
        if let Some(run) = input.get("combat_run").and_then(Value::as_str).filter(|run| crate::social::valid_session(run)) {
            out.insert("combat_run".into(), json!(run));
        }
    }
    if out.contains_key("profile") && let Some(maps) = input.get("stall_empty_item_maps").and_then(Value::as_array) {
        let known: Vec<_> = ["items", "consignment"].into_iter().filter(|key| maps.iter().any(|value| value == *key)).collect();
        if !known.is_empty() {
            out.insert("stall_empty_item_maps".into(), json!(known));
        }
    }
    if let Some(profiles) = input.get("available_profiles").and_then(Value::as_array) {
        let safe = profiles.iter().take(128).filter_map(Value::as_str)
            .filter(|name| profile_name(name)).collect::<BTreeSet<_>>();
        if !safe.is_empty() {
            out.insert("available_profiles".into(),json!(safe));
        }
    }
    for key in [
        "dead",
        "bot_controls",
        "radius_controls",
        "return_controls",
        "disconnect_controls",
        "sort_controls",
        "stop_trace_controls",
        "start_trade_controls",
        "stop_trade_controls",
        "route_walk",
        "route_walk_world",
        "route_teleports",
        "walk_controls",
        "teleport_controls",
        "radar_sampling",
        "message_alerts",
        "stall_sale_observation",
        "stall_stock_observation",
        "party_loot_observation",
        "town_shops_live",
        "item_watch_observation",
        "guild_can_invite",
        "consignment_observation",
        "botting",
        "tracing",
        "trading",
        "continuous_snapshot",
    ] {
        if let Some(v) = input.get(key).and_then(Value::as_bool) {
            out.insert(key.into(), json!(v));
        }
    }
    if out.contains_key("profile") && out.contains_key("pick_rules_revision")
        && input.get("pick_rules_source").is_none_or(|source| matches!(source.as_str(), Some("personal" | "locale_shared")))
        && input.get("pick_rules_edit").and_then(Value::as_bool) == Some(true)
    {
        out.insert("pick_rules_edit".into(), json!(true));
        if input.get("pick_rules_bulk_edit") == Some(&Value::Bool(true)) {
            out.insert("pick_rules_bulk_edit".into(), json!(true));
        }
        if input.get("pick_rules_sound_edit") == Some(&Value::Bool(true)) {
            out.insert("pick_rules_sound_edit".into(), json!(true));
        }
    }
    if out.get("bot_controls").and_then(Value::as_bool) == Some(true)
        && out.contains_key("town_buy_revision")
        && input.get("town_buy_edit").and_then(Value::as_bool) == Some(true)
    {
        out.insert("town_buy_edit".into(), json!(true));
    }
    if out.get("bot_controls").and_then(Value::as_bool) == Some(true)
        && out.contains_key("trade_items_revision") && input.get("trade_items_edit").and_then(Value::as_bool) == Some(true)
    {
        out.insert("trade_items_edit".into(), json!(true));
    }
    if out.get("bot_controls").and_then(Value::as_bool) == Some(true)
        && out.contains_key("stall_rules_revision") && input.get("stall_rules_edit").and_then(Value::as_bool) == Some(true)
    {
        out.insert("stall_rules_edit".into(), json!(true));
    }
    if out.get("bot_controls").and_then(Value::as_bool) == Some(true)
        && out.contains_key("profile") && out.contains_key("quest_catalog_revision") && out.contains_key("quest_rules_revision")
        && input.get("quest_rules_edit").and_then(Value::as_bool) == Some(true)
    {
        out.insert("quest_rules_edit".into(), json!(true));
        if input.get("quest_rules_bulk").and_then(Value::as_bool) == Some(true) {
            out.insert("quest_rules_bulk".into(), json!(true));
        }
    }
    if out.get("bot_controls").and_then(Value::as_bool) == Some(true)
        && out.get("profile").and_then(Value::as_str).is_some_and(profile_name)
        && let Some(backups) = input.get("profile_backups").and_then(crate::profile_settings::restore::project)
    {
        out.insert("profile_backups".into(), backups);
    }
    if out.get("bot_controls").and_then(Value::as_bool) == Some(true)
        && out.get("profile").and_then(Value::as_str).is_some_and(profile_name)
        && let Some(revision) = input
            .get("training_area_revision")
            .and_then(Value::as_str)
            .filter(|v| hex_revision(v))
        && let Some(names) = input
            .get("training_area_options")
            .and_then(Value::as_array)
            .filter(|names| names.len() <= 128)
    {
        let options = names
            .iter()
            .filter_map(Value::as_str)
            .filter(|name| label(name, 120))
            .collect::<BTreeSet<_>>();
        if !options.is_empty()
            && options.len() == names.len()
            && out.get("camp").and_then(Value::as_str).is_none_or(|camp| options.contains(camp))
        {
            out.insert("training_area_options".into(), json!(options));
            out.insert("training_area_revision".into(), json!(revision));
        }
    }
    if out.get("bot_controls").and_then(Value::as_bool) == Some(true) {
        for key in ["trace_targets_live", "reverse_controls_live"] {
            if input.get(key).and_then(Value::as_bool) == Some(true) {
                out.insert(key.into(), Value::Bool(true));
            }
        }
    }
    if out.get("bot_controls").and_then(Value::as_bool) == Some(true)
        && let Some(names) = input.get("trace_targets").and_then(Value::as_array)
        && let Some(source @ ("nearby" | "spawns" | "party")) =
            input.get("trace_targets_source").and_then(Value::as_str)
    {
        let targets = names
            .iter()
            .take(128)
            .filter_map(Value::as_str)
            .filter(|name| trace_player(name))
            .collect::<BTreeSet<_>>();
        out.insert("trace_targets".into(), json!(targets));
        out.insert("trace_targets_source".into(), json!(source));
    }
    if out.get("bot_controls").and_then(Value::as_bool) == Some(true)
        && let Some(scrolls) = input.get("reverse_scrolls").and_then(Value::as_u64)
            .filter(|&n| u32::try_from(n).is_ok())
        && let Some(busy) = input.get("reverse_busy").and_then(Value::as_bool)
    {
        out.insert("reverse_scrolls".into(), json!(scrolls));
        out.insert("reverse_busy".into(), json!(busy));
        for (key, limit) in [("reverse_party_targets", 64), ("reverse_places", 120)] {
            if let Some(values) = input.get(key).and_then(Value::as_array) {
                let mut seen = BTreeSet::new();
                let names = values.iter().take(128).filter_map(Value::as_str)
                    .filter(|name| label(name, limit) && *name == name.trim() && seen.insert(*name))
                    .collect::<Vec<_>>();
                out.insert(key.into(), json!(names));
            }
        }
    }
    if out.get("bot_controls").and_then(Value::as_bool) == Some(true) {
        if out.get("profile").and_then(Value::as_str).is_some_and(profile_name)
            && out.get("camp").and_then(Value::as_str).is_some()
            && let Some(revision) = input.get("training_script_revision")
                .and_then(Value::as_str).filter(|v| hex_revision(v))
        {
            out.insert("training_script_revision".into(), json!(revision));
        }
        if out.get("profile").and_then(Value::as_str).is_some_and(profile_name) {
            for field in ["training_area_edit_revision", "training_conditions_edit_revision",
                "training_flowers_edit_revision", "saved_training_script_revision", "standalone_conditions_revision"] {
                if let Some(revision) = input.get(field).and_then(Value::as_str).filter(|v| hex_revision(v)) {
                    out.insert(field.into(), json!(revision));
                }
            }
            if out.contains_key("saved_training_script_revision") && input.get("training_named_gates").and_then(Value::as_bool) == Some(true) {
                out.insert("training_named_gates".into(), json!(true));
            }
        }
        if let Some(revision) = input.get("mastery_edit_revision").and_then(Value::as_str).filter(|v| hex_revision(v)) {
            out.insert("mastery_edit_revision".into(), json!(revision));
        }
        use crate::profile_settings::Panel;
        Panel::Protection.advertise(input, &mut out);
        Panel::Attack.advertise(input, &mut out);
        if out.get("profile").and_then(Value::as_str).is_some_and(profile_name)
            && let Some(revision) = input.get("lure_script_revision").and_then(Value::as_str).filter(|value| hex_revision(value))
        {
            out.insert("lure_script_revision".into(), json!(revision));
        }
        for field in ["attack_player_list_edit", "attack_skill_list_edit", "attack_lure_member_edit",
            "attack_nearby_buff_member_edit"] {
            if out.contains_key("attack_edit_revision") && input.get(field).and_then(Value::as_bool) == Some(true) {
                out.insert(field.into(), json!(true));
            }
        }
        Panel::Town.advertise(input, &mut out);
        Panel::PickFilter.advertise(input, &mut out);
        Panel::Party.advertise(input, &mut out);
        Panel::Training.advertise(input, &mut out);
        Panel::Trace.advertise(input, &mut out);
        Panel::AutoConfigure.advertise(input, &mut out);
        Panel::BotNotifications.advertise(input, &mut out);
        Panel::Pet.advertise(input, &mut out);
        Panel::QuestOptions.advertise(input, &mut out);
        Panel::TradeOptions.advertise(input, &mut out);
        Panel::StallOptions.advertise(input, &mut out);
        Panel::Exchange.advertise(input, &mut out);
        Panel::Academy.advertise(input, &mut out);
        Panel::Guild.advertise(input, &mut out);
        for field in ["leave_party_revision", "job_suit_on_revision", "job_suit_off_revision"] {
            if let Some(revision) = input.get(field).and_then(Value::as_str).filter(|v| hex_revision(v)) {
                out.insert(field.into(), json!(revision));
            }
        }
        if let Some(joined) = input.get("party_joined").and_then(Value::as_bool) {
            out.insert("party_joined".into(), json!(joined));
        }
        if let Some(worn) = input.get("job_suit_worn").and_then(Value::as_bool) {
            out.insert("job_suit_worn".into(), json!(worn));
            if let Some(name) = input.get("job_suit_name").and_then(Value::as_str).filter(|v| label(v, 120)) {
                out.insert("job_suit_name".into(), json!(name));
            }
        }
        if out.get("game_locale").and_then(Value::as_u64) == Some(22)
            && input.get("job_suit_live").and_then(Value::as_bool) == Some(true) {
            out.insert("job_suit_live".into(), json!(true));
        }
        if let Some(values) = input.get("alchemy_plus_items").and_then(Value::as_object) {
            let choices = values.iter().filter(|(slot, value)| {
                slot.parse::<u8>().is_ok_and(|n| n >= 13 && n.to_string() == slot.as_str())
                    && value.as_str().is_some_and(hex_revision)
            }).map(|(slot, value)| (slot.clone(), value.clone())).collect::<Map<String, Value>>();
            out.insert("alchemy_plus_items".into(), Value::Object(choices));
        }
        for field in ["alchemy_start_revision", "alchemy_clear_revision"] {
            if let Some(revision) = input.get(field).and_then(Value::as_str).filter(|v| hex_revision(v)) {
                out.insert(field.into(), json!(revision));
            }
        }
        for field in ["alchemy_running", "stop_alchemy_controls"] {
            if let Some(value) = input.get(field).and_then(Value::as_bool) {
                out.insert(field.into(), json!(value));
            }
        }
        if let Some(rows) = input.get("alchemy_queue").and_then(Value::as_array).filter(|rows| rows.len() <= 32) {
            let mut slots = BTreeSet::new();
            let queue: Vec<_> = rows.iter().filter_map(|row| {
                let slot = row["slot"].as_u64().filter(|n| (13..=255).contains(n))?;
                let name = row["name"].as_str().filter(|name| label(name, 120))?;
                let target = row["target"].as_u64().filter(|n| (1..=255).contains(n))?;
                let ready = row["ready"].as_bool()?;
                slots.insert(slot).then(|| json!({"slot":slot,"name":name,"target":target,"ready":ready}))
            }).collect();
            out.insert("alchemy_queue".into(), json!(queue));
        }
    }
    if let Some(value) = input.get("buffs") {
        let buffs = value.as_array().filter(|rows| rows.len() <= 80
            && rows.iter().all(|row| row.as_str().is_some_and(|name| label(name, 120))));
        out.insert("buffs".into(), buffs.map_or(Value::Null, |rows| Value::Array(rows.clone())));
    }
    if let Some(list) = input.get("mobs").and_then(Value::as_array) {
        out.insert("mobs".into(), json!(list.iter().take(80).filter_map(Value::as_str)
            .filter(|name| label(name, 120)).collect::<Vec<_>>()));
    } else if input.get("mobs").is_some_and(Value::is_null) {
        out.insert("mobs".into(), Value::Null);
    }
    for key in ["potions", "masteries"] {
        if let Some(object) = input.get(key).and_then(Value::as_object) {
            let filtered: Map<_, _> = object
                .iter()
                .take(32)
                .filter(|(name, value)| {
                    if key == "potions" && name.as_str() == "vigor" {
                        stock_count(value)
                    } else {
                        label(name, 120) && number(value)
                    }
                })
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            out.insert(key.into(), Value::Object(filtered));
        }
    }
    if let Some(items) = input.get("inventory").and_then(Value::as_array) {
        let mut slots = BTreeMap::new();
        for item in items.iter().take(256) {
            let Some(slot) = item["slot"].as_i64().filter(|v| (13..256).contains(v)) else {
                continue;
            };
            let Some(name) = item["name"].as_str().filter(|v| label(v, 120)) else {
                continue;
            };
            let mut row = json!({"slot":slot,"name":name});
            if let Some(model) = item["model"]
                .as_u64()
                .filter(|id| (1..=u32::MAX as u64).contains(id))
            {
                row["model"] = json!(model);
                if let Some(code) = item["code"].as_str().filter(|code| code.is_ascii() && label(code, 120)) {
                    row["code"] = json!(code);
                }
                if let Some(facts) = crate::items::Facts::read(&item["facts"]) {
                    row["facts"] = json!(facts);
                }
                if item["quantity"].as_u64() == Some(1) && item["plus"].as_u64().is_some_and(|plus| plus <= 255) {
                    if let Value::Object(fields) = json!(instance(item)) {
                        for (key, value) in fields {
                            row[key] = value;
                        }
                    }
                }
            }
            for field in ["quantity", "plus", "durability"] {
                if let Some(n) = item[field].as_u64().filter(|n| *n <= 1_000_000_000_000) {
                    row[field] = json!(n);
                }
            }
            slots.insert(slot, row);
        }
        out.insert(
            "inventory".into(),
            json!(slots.into_values().collect::<Vec<_>>()),
        );
    }
    out
}

fn experience(samples: &mut Vec<Sample>, report: &Report, values: &mut Map<String, Value>) {
    // Accepted timestamps advance in whole seconds, bounding this window to 331 samples.
    samples.retain(|(at, ..)| report.at.saturating_sub(*at) <= XP_RATE_WINDOW_SECONDS);
    let Some(xp) = values.get("xp").and_then(Value::as_f64) else {
        return;
    };
    let mut total = 0.0;
    if let Some(&(_, prev_level, prev_xp, prev_max, prev_total)) = samples.last() {
        let gain = if report.level == prev_level {
            xp - prev_xp
        } else if report.level == prev_level + 1 {
            prev_max
                .filter(|v| *v > 0.0)
                .map_or(-1.0, |max| max - prev_xp + xp)
        } else {
            -1.0
        };
        if gain < 0.0 {
            samples.clear();
        } else {
            total = prev_total + gain;
        }
    }
    samples.push((
        report.at,
        report.level,
        xp,
        values.get("max_xp").and_then(Value::as_f64),
        total,
    ));
    let first = samples[0];
    let elapsed = report.at - first.0;
    if elapsed >= 60 {
        values.insert(
            "xp_rate".into(),
            json!((total - first.4) * 60.0 / elapsed as f64),
        );
    }
}

#[derive(Default)]
pub struct Previous {
    pub installation: Option<i64>,
    pub account: Option<i64>,
    pub at: i64,
    pub received: i64,
    pub xp_samples: String,
    pub dead: Option<bool>,
    pub botting: Option<bool>,
    pub tracing: Option<bool>,
    pub botting_since: Option<i64>,
    pub level: Option<i64>,
    pub gold: Option<i64>,
    pub bank_gold: Option<i64>,
    pub guild: Option<String>,
    pub job_level: Option<i64>,
    pub job_type: Option<String>,
    pub job_xp: Option<i64>,
    pub job_max_xp: Option<i64>,
    pub game_session: Option<String>,
    pub game_disconnected_at: Option<i64>,
    pub overview_since: Option<i64>,
    pub xp: Option<f64>,
    pub max_xp: Option<f64>,
    pub sp: Option<f64>,
    pub kills: Option<i64>,
}

impl Previous {
    pub(crate) fn measured(at: i64, latest: &Value) -> Self {
        Self {
            at,
            level: latest["level"].as_i64(),
            xp: latest["xp"].as_f64(),
            max_xp: latest["max_xp"].as_f64(),
            sp: latest["sp"].as_f64(),
            gold: latest["gold"].as_i64(),
            kills: latest["kill_count"].as_i64(),
            job_level: latest["job_level"].as_i64(),
            job_type: latest["job_type"].as_str().map(str::to_owned),
            job_xp: latest["job_xp"].as_i64(),
            job_max_xp: latest["job_max_xp"].as_i64(),
            ..Self::default()
        }
    }
}

enum ReportOutcome {
    Duplicate,
    Accepted,
    RejectedAdmission { owner: i64, rejection: crate::admissions::Rejection },
}

#[cfg(test)]
pub fn save(db: &mut Connection, token_hash: String, report: Report, now: i64) -> Result<bool> {
    match persist_report(db, token_hash, report, now, None)? {
        ReportOutcome::Duplicate => Ok(false),
        ReportOutcome::Accepted => Ok(true),
        ReportOutcome::RejectedAdmission { rejection, .. } => {
            Err(ApiError(StatusCode::FORBIDDEN, rejection.reason))
        }
    }
}

fn persist_report(db: &mut Connection, token_hash: String, report: Report, now: i64,
    live: Option<&crate::live_measurements::Measurements>,
) -> Result<ReportOutcome> {
    if report.version != 1
        || report.at.abs_diff(now) > REPORT_CLOCK_SKEW as u64
        || !(1..=255).contains(&report.level)
        || !label(&report.name, 120)
        || !label(&report.server, 120)
        || report.game_account_id.is_some_and(|n| n <= 0)
    {
        return Err(bad());
    }
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let publisher = crate::installations::Publisher::for_report(&tx, &token_hash, now)?;
    let (install, owner) = (publisher.id, publisher.owner);
    let stored = tx.query_row(
        "SELECT c.reported_at,unixepoch(c.received_at),c.xp_samples,c.account_id,c.latest,c.installation_id,
         f.session,c.id,f.game_disconnected_at
         FROM sroster_character c LEFT JOIN social_frames f ON f.character=c.id
             AND f.installation=c.installation_id AND f.account IS c.account_id
         WHERE c.owner_id=?1 AND c.server=?2 AND c.name=?3",
        params![owner,report.server,report.name], |r| {
            let raw:String=r.get(4)?;
            let latest:Value=serde_json::from_str(&raw).map_err(|e|rusqlite::Error::FromSqlConversionFailure(4,rusqlite::types::Type::Text,Box::new(e)))?;
            Ok((r.get::<_,i64>(7)?, Previous{installation:r.get(5)?,received:r.get(1)?,xp_samples:r.get(2)?,account:r.get(3)?,
                dead:latest["dead"].as_bool(),botting:latest["botting"].as_bool(),botting_since:latest["botting_since"].as_i64(),
                tracing:latest["tracing"].as_bool(),
                bank_gold:latest["bank_gold"].as_i64(),
                guild:latest["guild"].as_str().map(str::to_owned),
                game_session:r.get(6)?,game_disconnected_at:r.get(8)?,overview_since:latest["overview_since"].as_i64(),
                ..Previous::measured(r.get(0)?,&latest)}))
        }
    ).optional()?;
    let previous_id = stored.as_ref().map(|(id, _)| *id);
    let previous = stored.map(|(_, previous)| previous);
    if previous.is_none()
        && let Some(rejection) = crate::admissions::check_new(&tx, &publisher, &report, now)?
    {
        tx.commit()?;
        return Ok(ReportOutcome::RejectedAdmission { owner, rejection });
    }
    if let Some(old) = &previous {
        if report.at == old.at {
            if publisher.is_replacement() {
                return Err(ApiError(StatusCode::CONFLICT, "A newer report is required to activate the replacement credential."));
            }
            return Ok(ReportOutcome::Duplicate);
        }
        if report.at < old.at {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "Report is older than the stored report.",
            ));
        }
    }
    let account: Option<i64> = if let Some(number) = report.game_account_id {
        tx.execute("INSERT INTO sroster_gameaccount(owner_id,server,number) VALUES (?1,?2,?3) ON CONFLICT(owner_id,server,number) DO NOTHING",params![owner,report.server,number])?;
        Some(tx.query_row(
            "SELECT id FROM sroster_gameaccount WHERE owner_id=?1 AND server=?2 AND number=?3",
            params![owner, report.server, number],
            |r| r.get(0),
        )?)
    } else {
        None
    };
    let previous_state = previous.as_ref().filter(|p| p.account == account);
    let session = report.measurements.get("game_session").and_then(Value::as_str)
        .filter(|session| crate::social::valid_session(session));
    let continuous = previous_state.filter(|old| old.game_session.as_deref() == session
        && old.installation == Some(install) && now - old.received <= 90 && report.at - old.at <= 90);
    let mut samples = match continuous {
        Some(p) => serde_json::from_str(&p.xp_samples)
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Invalid XP history."))?,
        None => Vec::new(),
    };
    let mut measurements = clean_with_instances(report.level, &report.measurements, |item| {
        if account.zip(session).is_some() {
            crate::items::EquipmentInstance::reported(&item["roll_source"])
        } else {
            Default::default()
        }
    });
    if let Some((_, session)) = account.zip(session)
        && let Some(epoch) = report.measurements.get("location_epoch").and_then(Value::as_u64)
            .and_then(|epoch| u32::try_from(epoch).ok())
    {
        measurements.insert("location_epoch".into(), json!(epoch));
        measurements.insert("position_motion".into(), json!(crate::live_measurements::position_motion(session, u64::from(epoch))));
    }
    if measurements.get("session_events").and_then(|events| events["started_at"].as_i64())
        .is_some_and(|start| start > report.at)
    {
        measurements.remove("session_events");
    }
    experience(&mut samples, &report, &mut measurements);
    if account.zip(session).is_some()
        && measurements.get("bot_controls") == Some(&Value::Bool(true))
        && measurements.get("dead") == Some(&Value::Bool(false))
        && let Some(frame) = report.measurements.get("guild_donation").and_then(|raw| {
            crate::commands::guild_donation::observation(raw, measurements.get("guild").and_then(Value::as_str))
        })
    {
        measurements.insert("guild_donation".into(), frame);
    }
    if account.zip(session).is_some()
        && measurements.get("bot_controls") == Some(&Value::Bool(true))
        && measurements.get("guild_can_invite") == Some(&Value::Bool(true))
        && measurements.get("dead") == Some(&Value::Bool(false))
        && let Some(frame) = report.measurements.get("guild_invite").and_then(|raw| {
            crate::commands::guild_invite::observation(raw, measurements.get("guild").and_then(Value::as_str), &report.name)
        })
    {
        measurements.insert("guild_invite".into(), frame);
    }
    let premium = crate::premium::read(&report, account, session);
    if let Some(premium) = premium.as_ref() {
        measurements.insert("premium".into(), premium.view());
    }
    let vip = crate::entitlements::read_vip(&report, account, session);
    if let Some(vip) = vip.as_ref() {
        measurements.insert("vip".into(), vip.view());
    }
    let ping = crate::history::ping::read(&report, account, session);
    if let Some(ping) = ping.as_ref() {
        measurements.insert("ping".into(), json!(ping));
    }
    let same_run = continuous.filter(|_| session.is_some());
    if measurements.get("continuous_snapshot").and_then(Value::as_bool) == Some(true)
        && let Some(previous) = same_run.filter(|old| old.game_disconnected_at.is_none()
            && report.at - old.at <= MAX_SNAPSHOT_HANDOFF_SECONDS && now - old.received <= MAX_SNAPSHOT_HANDOFF_SECONDS)
    {
        measurements.insert("previous_snapshot_at".into(), json!(previous.at));
    }
    let progress_prior = continuous.filter(|prior| prior.game_disconnected_at.is_none());
    let botting_spans = match (live, previous_id, progress_prior.and_then(|prior| prior.botting)) {
        (Some(live), Some(id), Some(running)) => live.settled_botting_spans(&tx, id, report.at, running)?,
        _ => None,
    };
    let stop_started = if measurements.get("botting").and_then(Value::as_bool) == Some(false)
        && let Some(previous) = continuous.filter(|old| old.game_disconnected_at.is_none())
        && let Some(id) = previous_id
    {
        let live_botting = match live.filter(|_| same_run.is_some()) {
            Some(live) => live.botting_at_or_before(&tx, id, report.at)?,
            None => None,
        };
        let last_stop = presence::last_live_stop(&tx, id, previous.at)?;
        match live_botting {
            Some(sample) => (sample.running && last_stop.is_none_or(|sequence| sample.sequence > sequence))
                .then_some(sample.received_at),
            None => (previous.botting == Some(true) && last_stop.is_none()).then_some(previous.received),
        }
    } else { None };
    if session.is_some() {
        let since = same_run.and_then(|old| old.overview_since).unwrap_or(report.at);
        measurements.insert("overview_since".into(), json!(since));
    }
    if measurements.get("botting").and_then(Value::as_bool) == Some(true) {
        let run = match (live, same_run, previous_id) {
            (Some(live), Some(_), Some(id)) => live.botting_run_at_or_before(&tx, id, report.at)?,
            _ => None,
        };
        let since = match run {
            Some(run) => run.since.unwrap_or(report.at),
            None => continuous.filter(|prior| prior.botting == Some(true))
                .map_or(report.at, |prior| prior.botting_since.unwrap_or(prior.at)),
        };
        measurements.insert("botting_since".into(), json!(since));
        measurements.insert("botting_seconds".into(), json!(report.at - since));
    }
    let measurements = Value::Object(measurements);
    if let Some((id, prior)) = previous_id.zip(previous.as_ref())
        && now > prior.received + crate::roster::ONLINE_SECONDS
    {
        // The sweep may not have run since the deadline, including after a receiver restart.
        presence::settle_timeouts(&tx, now, Some(id))?;
        crate::reminders::settle_due(&tx, now, Some(id))?;
    }
    let target:i64=tx.query_row("INSERT INTO sroster_character (owner_id,server,name,installation_id,account_id,reported_at,received_at,latest,xp_samples)
        VALUES (?1,?2,?3,?4,?5,?6,datetime(?7,'unixepoch'),?8,?9)
        ON CONFLICT(owner_id,server,name) DO UPDATE SET installation_id=excluded.installation_id,
        account_id=excluded.account_id, reported_at=excluded.reported_at,received_at=excluded.received_at,
        latest=excluded.latest,xp_samples=excluded.xp_samples RETURNING id",
        params![owner,report.server,report.name,install,account,report.at,now,measurements.to_string(),json!(samples).to_string()],|r|r.get(0))?;
    if previous.as_ref().is_some_and(|prior| prior.account != account) {
        crate::schedules::pause_on_account_change(&tx, target)?;
    }
    crate::social::bind_report(
        &tx, target, install, account, measurements["guild"].as_str(),
        report.measurements.get("game_session").and_then(Value::as_str),
    )?;
    if previous_state.is_some_and(|old| old.installation == Some(install) && old.game_session.as_deref() != session) {
        crate::market::close_stall(&tx, target, install, account)?;
    }
    crate::market::record_native(&tx, target, install, account, &report, session)?;
    crate::consignment::record(&tx, target, install, account, &report, session)?;
    crate::containers::record_avatar(&tx, (target, install, account), &report, session, same_run.is_some())?;
    if previous.as_ref().is_some_and(|old| old.installation != Some(install) || old.account != account
        || old.game_session.as_deref() != session) {
        crate::containers::reset_session_containers(&tx, target)?;
        crate::map::native::cancel_pending(&tx, target)?;
        crate::map::radar::sampling::clear(&tx, target)?;
    }
    if let Some(premium) = premium {
        premium.record(&tx, target, now)?;
    }
    if let Some(vip) = vip {
        vip.record(&tx, target, now)?;
    }
    if let Some((ping, account)) = ping.zip(account) {
        ping.record(&tx, target, account, report.at)?;
    }
    crate::activity::save(&tx, target, report.at, report.measurements.get("activity"))?;
    crate::console::native_log::record(&tx, target, owner, install, account, report.at,
        report.measurements.get("native_log"))?;
    crate::history::record_report(
        &tx,
        target,
        account,
        report.at,
        now,
        previous.as_ref(),
        &measurements,
    )?;
    if let Some(((account, session), settlements)) = account.zip(session).zip(report.measurements.get("gold_exchange_events"))
        && measurements["game_locale"].as_i64() == Some(i64::from(crate::social::VSRO_LOCALE)) {
        crate::gold::exchange::record(&tx, (target, install, account), session, report.at, settlements,
            same_run, measurements["gold"].as_i64())?;
    }
    let native_prior = previous_state.filter(|p| p.installation == Some(install) && now - p.received <= 90);
    let pending_storage = report.measurements.get("storage_transfer_events");
    let exact_storage = if let Some((account, session)) = account.zip(session)
        && measurements["game_locale"].as_i64() == Some(i64::from(crate::social::VSRO_LOCALE))
        && !previous_state.is_some_and(|old| old.game_session.as_deref() == Some(session) && old.game_disconnected_at.is_some())
    {
        crate::gold::storage::record(&tx, (target,install,account), session, report.at, same_run, &measurements, pending_storage)?
    } else if pending_storage.is_some() {
        ExactStorage::UNCONFIRMED
    } else {
        ExactStorage::Absent
    };
    if let Some(prior) = native_prior {
        if !matches!(exact_storage, ExactStorage::Present { personal: true, .. })
            && let Some(candidate) = report.measurements.get("storage_deposit") {
            crate::gold::confirm_deposit(&tx, target, report.at, prior, &measurements, candidate)?;
        }
        if let Some(evidence) = report.measurements.get("gold_pickup") {
            crate::gold::record_pickup(&tx, target, report.at, prior, &measurements, evidence)?;
        }
    }
    let storage_confirmed = match (exact_storage, same_run.zip(report.measurements.get("storage_movement"))) {
        (ExactStorage::Present { complete, .. }, _) => complete,
        (ExactStorage::Absent, Some((prior, evidence))) =>
            crate::gold::confirm_storage_movement(&tx, target, report.at, prior, &measurements, evidence)?,
        (ExactStorage::Absent, None) => !report.measurements.contains_key("storage_movement"),
    };
    let stall_sales = crate::gold::stall::record(&tx, (target, install, account), &report, &measurements, same_run)?;
    crate::gold::town::record(
        &tx, target, report.at, native_prior, &measurements, &report.measurements,
        crate::gold::town::Evidence { storage_confirmed, stall_sales },
    )?;
    crate::progress::record(
        &tx,
        target,
        account,
        report.at,
        progress_prior,
        &measurements,
        crate::progress::job_progress(progress_prior.filter(|_| session.is_some()), &measurements),
        botting_spans.as_deref(),
    )?;
    if let Some(balance) = measurements["gold"].as_i64().filter(|gold| *gold >= 0) {
        crate::gold::sample(&tx, target, account, report.at, balance)?;
    }
    crate::progress::hourly(&tx, target, account, report.at)?;
    presence::report(&tx, target, now)?;
    if let Some(prior_received) = stop_started {
        presence::Stop {
            character: target, installation: install, account, session,
            observed_at: report.at, prior_received, received_at: now,
        }.full_report(&tx)?;
    }
    crate::alerts::no_progress::report(
        &tx,
        crate::alerts::no_progress::Observation {
            character: target,
            installation: install,
            account,
            at: report.at,
            received: now,
            session: report.measurements.get("game_session").and_then(Value::as_str),
            previous: previous_state,
            measurements: &measurements,
        },
    )?;
    crate::chat::outgoing::record(&tx, target, report.at, &report.measurements)?;
    crate::reminders::report(
        &tx,
        target,
        now,
        &measurements,
        previous_state.is_some_and(|p| p.dead == Some(false)),
        stop_started.is_some(),
    )?;
    publisher.accept(&tx, &token_hash, now)?;
    tx.commit()?;
    Ok(ReportOutcome::Accepted)
}

#[derive(Deserialize)]
pub struct ReportTarget {
    pub server: String,
    pub name: String,
    pub at: i64,
}

impl ReportTarget {
    /// Resolve auxiliary telemetry only against the report that established its scope.
    pub fn resolve(&self, db: &Connection, hash: &str) -> Result<(i64, i64, Option<i64>)> {
        self.resolve_with_age(db, hash, REPORT_CLOCK_SKEW)
    }

    pub fn resolve_with_age(
        &self,
        db: &Connection,
        hash: &str,
        max_age: i64,
    ) -> Result<(i64, i64, Option<i64>)> {
        let now = Utc::now().timestamp();
        if !(now - max_age..=now + REPORT_CLOCK_SKEW).contains(&self.at)
            || !label(&self.server, 120)
            || !label(&self.name, 120)
        {
            return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid report target."));
        }
        let installation: i64 = db.query_row(
            "SELECT id FROM sroster_installation WHERE credential_digest=?1 AND revoked_at IS NULL",
            [hash], |r| r.get(0)
        ).optional()?.ok_or_else(auth::unauthenticated)?;
        db.query_row(
            "SELECT id,installation_id,account_id FROM sroster_character WHERE installation_id=?1 AND server=?2 AND name=?3 AND reported_at=?4",
            params![installation,self.server,self.name,self.at], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?))
        ).optional()?.ok_or(ApiError(StatusCode::CONFLICT, "Publish the matching character report first."))
    }
}

pub fn installation_hash(headers: &HeaderMap) -> Result<String> {
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .filter(|v| v.len() == 51 && v.starts_with("sroster_"))
        .ok_or_else(auth::unauthenticated)?;
    Ok(auth::digest(token))
}

pub async fn ingest(
    State(app): State<App>,
    headers: HeaderMap,
    body: std::result::Result<Json<Report>, axum::extract::rejection::JsonRejection>,
) -> Result<impl axum::response::IntoResponse> {
    let hash = installation_hash(&headers)?;
    let Json(report) = body.map_err(|e| match e.status() {
        StatusCode::PAYLOAD_TOO_LARGE => {
            ApiError(StatusCode::PAYLOAD_TOO_LARGE, "Report too large.")
        }
        StatusCode::UNSUPPORTED_MEDIA_TYPE => {
            ApiError(StatusCode::UNSUPPORTED_MEDIA_TYPE, "Send application/json.")
        }
        _ => bad(),
    })?;
    let live = app.live_measurements.clone();
    match app.db(move |db| persist_report(db, hash, report, Utc::now().timestamp(), Some(&live))).await? {
        ReportOutcome::Duplicate => {}
        ReportOutcome::Accepted => app.notify(),
        ReportOutcome::RejectedAdmission { owner, rejection } => {
            if rejection.changed {
                crate::admissions::notify(&app, owner);
            }
            return Err(ApiError(StatusCode::FORBIDDEN, rejection.reason));
        }
    }
    Ok((StatusCode::NO_CONTENT, [
        (crate::console::native_log::CAPABILITY_HEADER, "1"),
        (crate::console::native_log::NAVIGATION_HEADER, "1"),
        (crate::console::native_log::SCRIPT_TELEPORT_HEADER, "1"),
        ("x-sroster-live-stall-sales", "1"),
        ("x-sroster-live-cargo", "1"),
        ("x-sroster-inventory-renewal", "1"),
        ("x-sroster-live-storage", "1"),
        ("x-sroster-live-storage-same-second", "1"),
        ("x-sroster-live-avatar", "1"),
        ("x-sroster-condition-functions", "1"),
        ("x-sroster-condition-job-suit", "1"),
        ("x-sroster-training-script-assignments", "1"),
        ("x-sroster-live-guild", "1"),
        ("x-sroster-live-academy", "1"),
        ("x-sroster-live-quests", "1"),
        ("x-sroster-quest-objectives", "1"),
        ("x-sroster-live-town-shops", "1"),
        ("x-sroster-live-players", "1"),
        ("x-sroster-party-regions", "1"),
        ("x-sroster-live-level-ups", "1"),
        ("x-sroster-live-alchemy-attempts", "1"),
        ("x-sroster-live-combat", "1"),
        ("x-sroster-live-combat-archive", "1"),
        ("x-sroster-live-combat-hit-metrics", "1"),
        ("x-sroster-live-combat-target", "1"),
        ("x-sroster-live-direct-dps", "1"),
    ]))
}
