use super::{ApiError, Result};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct TrainingArea {
    profile: String,
    camp: Option<String>,
    camp_region: u16,
    camp_x: f64,
    camp_y: f64,
    radius: f64,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RadiusChange {
    expected: TrainingArea,
    radius: f32,
}

impl RadiusChange {
    pub(super) fn parse(value: Value) -> Result<Self> {
        let invalid = || {
            ApiError(
                StatusCode::BAD_REQUEST,
                "Invalid training radius or active camp.",
            )
        };
        let change: Self = serde_json::from_value(value).map_err(|_| invalid())?;
        let area = &change.expected;
        if !change.radius.is_finite()
            || change.radius <= 0.0
            || area.profile.chars().count() > 120
            || area.camp.as_ref().is_some_and(|c| c.chars().count() > 120)
            || area.radius < 0.0
            || area.camp_x.abs() > 1_000_000.0
            || area.camp_y.abs() > 1_000_000.0
        {
            return Err(invalid());
        }
        Ok(change)
    }

    fn matches(&self, report: &Value) -> bool {
        let area = &self.expected;
        report["profile"].as_str() == Some(&area.profile)
            && report["camp"].as_str() == area.camp.as_deref()
            && report["camp_region"].as_u64() == Some(u64::from(area.camp_region))
            && report["camp_x"].as_f64() == Some(area.camp_x)
            && report["camp_y"].as_f64() == Some(area.camp_y)
            && report["radius"].as_f64() == Some(area.radius)
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ProfileChange {
    expected_profile: String,
    profile: String,
}

impl ProfileChange {
    fn parse(parameters: Value) -> Result<Self> {
        let invalid = || ApiError(StatusCode::BAD_REQUEST, "Choose a distinct available profile.");
        let change: Self = serde_json::from_value(parameters).map_err(|_| invalid())?;
        if change.expected_profile == change.profile
            || !crate::telemetry::profile_name(&change.expected_profile)
            || !crate::telemetry::profile_name(&change.profile)
        {
            return Err(invalid());
        }
        Ok(change)
    }

    fn matches(&self, report: &Value) -> bool {
        report["profile"].as_str() == Some(self.expected_profile.as_str())
            && report["available_profiles"].as_array().is_some_and(|profiles| {
                profiles.iter().any(|value| value.as_str() == Some(self.profile.as_str()))
            })
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct AreaChange {
    expected_profile: String,
    expected_camp: Option<String>,
    revision: String,
    area: String,
}

impl AreaChange {
    fn parse(parameters: Value) -> Result<Self> {
        let invalid = || ApiError(StatusCode::BAD_REQUEST, "Choose a distinct available training area.");
        let change: Self = serde_json::from_value(parameters).map_err(|_| invalid())?;
        if !crate::telemetry::profile_name(&change.expected_profile)
            || !crate::telemetry::hex_revision(&change.revision)
            || !crate::telemetry::label(&change.area, 120)
            || change.expected_camp.as_deref().is_some_and(|camp| {
                !crate::telemetry::label(camp, 120) || camp == change.area.as_str()
            })
        {
            return Err(invalid());
        }
        Ok(change)
    }

    fn matches(&self, report: &Value) -> bool {
        report["profile"].as_str() == Some(self.expected_profile.as_str())
            && report["camp"].as_str() == self.expected_camp.as_deref()
            && report["training_area_revision"].as_str() == Some(self.revision.as_str())
            && report["training_area_options"].as_array().is_some_and(|areas| {
                areas.iter().any(|value| value.as_str() == Some(self.area.as_str()))
            })
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Trace {
    player: String,
}

impl Trace {
    fn parse(parameters: Value) -> Result<Self> {
        let invalid = || ApiError(StatusCode::BAD_REQUEST, "Choose a visible player to trace.");
        let trace: Self = serde_json::from_value(parameters).map_err(|_| invalid())?;
        if !crate::telemetry::trace_player(&trace.player) {
            return Err(invalid());
        }
        Ok(trace)
    }

    fn matches(&self, report: &Value) -> bool {
        report["dead"] != true
            && report["trace_targets"].as_array().is_some_and(|targets| {
                targets.iter().any(|target| target.as_str() == Some(self.player.as_str()))
            })
    }
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum ReverseMode {
    LastReturn,
    LastDeath,
    PartyMember,
    Place,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ReverseReturn {
    mode: ReverseMode,
    #[serde(skip_serializing_if = "Option::is_none")]
    target: Option<String>,
    expected_scrolls: u32,
}

impl ReverseReturn {
    fn parse(parameters: Value) -> Result<Self> {
        let invalid = || {
            ApiError(StatusCode::BAD_REQUEST, "Choose a valid reverse destination and scroll count.")
        };
        let command: Self = serde_json::from_value(parameters).map_err(|_| invalid())?;
        let valid_target = match (command.mode, command.target.as_deref()) {
            (ReverseMode::LastReturn | ReverseMode::LastDeath, None) => true,
            (ReverseMode::PartyMember, Some(name)) => crate::telemetry::trace_player(name),
            (ReverseMode::Place, Some(place)) => crate::telemetry::label(place, 120) && place == place.trim(),
            _ => false,
        };
        if !valid_target || command.expected_scrolls == 0 {
            return Err(invalid());
        }
        Ok(command)
    }

    fn matches(&self, report: &Value) -> bool {
        if report["dead"] == true || report["reverse_busy"] != false
            || report["reverse_scrolls"].as_u64() != Some(u64::from(self.expected_scrolls))
        {
            return false;
        }
        let choices = match self.mode {
            ReverseMode::LastReturn | ReverseMode::LastDeath => return true,
            ReverseMode::PartyMember => &report["reverse_party_targets"],
            ReverseMode::Place => &report["reverse_places"],
        };
        choices.as_array().is_some_and(|choices| {
            choices.iter().filter_map(Value::as_str).any(|name| Some(name) == self.target.as_deref())
        })
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Transition {
    expected_revision: String,
}

impl Transition {
    fn parse(parameters: Value) -> Result<Self> {
        let invalid = || ApiError(StatusCode::BAD_REQUEST, "Pass the current gameplay control revision.");
        let command: Self = serde_json::from_value(parameters).map_err(|_| invalid())?;
        if !crate::telemetry::hex_revision(&command.expected_revision) {
            return Err(invalid());
        }
        Ok(command)
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct TradeStart {
    expected_profile: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    expected_loop_revision: Option<String>,
}

impl TradeStart {
    fn parse(parameters: Value) -> Result<Self> {
        let invalid = || ApiError(StatusCode::BAD_REQUEST, "Pass the active profile for the trade loop.");
        let start: Self = serde_json::from_value(parameters).map_err(|_| invalid())?;
        if !crate::telemetry::profile_name(&start.expected_profile)
            || start.expected_loop_revision.as_deref().is_some_and(|revision| !crate::telemetry::hex_revision(revision))
        {
            return Err(invalid());
        }
        Ok(start)
    }

    fn matches(&self, report: &Value) -> bool {
        let revision = self.expected_loop_revision.as_deref();
        report["profile"].as_str() == Some(self.expected_profile.as_str())
            && match report.get("trade_loop") {
                Some(loop_state) => loop_state["runs"].as_u64().is_some_and(|count| count > 0)
                    && revision.is_some() && loop_state["revision"].as_str() == revision,
                None => revision.is_none(),
            }
    }
}

pub(crate) fn is_trade_loop_edit(action: &str, parameters: &Value) -> bool {
    action == "set_trade_options" && parameters.get("loop_order").is_some()
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct TradeLoopEdit {
    profile: String,
    expected_revision: String,
    loop_order: Vec<u32>,
}

impl TradeLoopEdit {
    fn parse(parameters: Value) -> Result<Self> {
        let invalid = || ApiError(StatusCode::BAD_REQUEST, "Pass the active profile and saved trade run order.");
        let edit: Self = serde_json::from_value(parameters).map_err(|_| invalid())?;
        let mut seen = std::collections::BTreeSet::new();
        if !crate::telemetry::profile_name(&edit.profile) || !crate::telemetry::hex_revision(&edit.expected_revision)
            || edit.loop_order.len() > super::TRADE_LOOP_EDIT_LIMIT as usize
            || !edit.loop_order.iter().all(|run| *run < super::TRADE_LOOP_EDIT_LIMIT && seen.insert(*run)) {
            return Err(invalid());
        }
        Ok(edit)
    }

    fn matches(&self, report: &Value) -> bool {
        let state = &report["trade_loop"];
        report["trade_loop_edit"] == true && report["trading"] == false
            && report["profile"] == self.profile.as_str() && state["revision"] == self.expected_revision.as_str()
            && state["runs"].as_u64().and_then(|count| u32::try_from(count).ok()).is_some_and(|count| {
                (1..=super::TRADE_LOOP_EDIT_LIMIT).contains(&count) && self.loop_order.iter().all(|run| *run < count)
                    && self.loop_order.iter().copied().ne(0..count)
            })
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct WalkTo {
    pub(super) expected_region: u16,
    pub(super) x: f64,
    pub(super) y: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) z: Option<f64>,
}

impl WalkTo {
    fn parse(parameters: Value) -> Result<Self> {
        let invalid = || ApiError(StatusCode::BAD_REQUEST, "Choose valid walkable coordinates.");
        let walk: Self = serde_json::from_value(parameters).map_err(|_| invalid())?;
        if !walk.x.is_finite()
            || !walk.y.is_finite()
            || walk.x.abs() > 1_000_000.0
            || walk.y.abs() > 1_000_000.0
            || walk.z.is_some_and(|z| !z.is_finite() || z.abs() > 1_000_000.0)
        {
            return Err(invalid());
        }
        Ok(walk)
    }

    fn matches(&self, report: &Value) -> bool {
        if report["walk_controls"] != true || report["botting"] != false || report["dead"] == true {
            return false;
        }
        let Some(region) = report["region"].as_u64().and_then(|r| u16::try_from(r).ok()) else {
            return false;
        };
        let (Some(cx), Some(cy)) = (report["x"].as_f64(), report["y"].as_f64()) else {
            return false;
        };
        let same_area = if region >= 0x8000 || self.expected_region >= 0x8000 {
            region == self.expected_region
        } else {
            crate::map::coordinates::MapArea::new(region, Some(cx), Some(cy))
                .contains(self.expected_region, self.x, self.y)
        };
        let distance = (self.x - cx).hypot(self.y - cy);
        same_area && distance.is_finite() && distance <= 500.0
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct UseTeleport {
    pub(super) expected_region: u16,
    pub(super) source_id: u32,
    pub(super) destination_id: u32,
    pub(super) label: String,
}

impl UseTeleport {
    pub(super) fn parse(parameters: Value) -> Result<Self> {
        let invalid = || ApiError(StatusCode::BAD_REQUEST, "Choose a valid usable teleport destination.");
        let tp: Self = serde_json::from_value(parameters).map_err(|_| invalid())?;
        if tp.source_id == 0
            || tp.destination_id == 0
            || !crate::telemetry::label(&tp.label, 120)
        {
            return Err(invalid());
        }
        Ok(tp)
    }

    fn matches(&self, report: &Value) -> bool {
        if report["teleport_controls"] != true || report["dead"] == true {
            return false;
        }
        let Some(region) = report["region"].as_u64().and_then(|r| u16::try_from(r).ok()) else {
            return false;
        };
        if region >= 0x8000 || self.expected_region >= 0x8000 {
            region == self.expected_region
        } else {
            true
        }
    }
}

fn transition_field(action: &str) -> Option<&'static str> {
    match action {
        "leave_party" => Some("leave_party_revision"),
        "job_suit_on" => Some("job_suit_on_revision"),
        "job_suit_off" => Some("job_suit_off_revision"),
        _ => None,
    }
}

pub(super) fn parameters(action: &str, value: Value) -> Result<Value> {
    if is_trade_loop_edit(action, &value) {
        return Ok(serde_json::json!(TradeLoopEdit::parse(value)?));
    }
    if crate::profile_settings::standalone::is_edit(action, &value) {
        return Ok(serde_json::json!(crate::profile_settings::standalone::Edit::parse(value)?));
    }
    if let Some(panel) = crate::profile_settings::Panel::for_action(action) {
        return crate::profile_settings::edit_parameters(panel, value);
    }
    if super::alchemy::ACTIONS.contains(&action) {
        return super::alchemy::parameters(action, value);
    }
    if transition_field(action).is_some() {
        return Ok(serde_json::json!(Transition::parse(value)?));
    }
    match action {
        super::training_script::ACTION => super::training_script::parameters(value),
        crate::profile_settings::training::EDIT_ACTION => crate::profile_settings::training::parameters(value),
        crate::profile_settings::conditions::EDIT_ACTION => crate::profile_settings::conditions::parameters(value),
        crate::profile_settings::flowers::EDIT_ACTION => {
            Ok(serde_json::json!(crate::profile_settings::flowers::Edit::parse(value)?))
        }
        crate::profile_settings::restore::ACTION => {
            Ok(serde_json::json!(crate::profile_settings::restore::Restore::parse(value)?))
        }
        crate::pick_rules::EDIT_ACTION => Ok(serde_json::json!(crate::pick_rules::Edit::parse(value)?)),
        crate::town_buy::EDIT_ACTION => Ok(serde_json::json!(crate::town_buy::Edit::parse(value)?)),
        crate::trade_items::EDIT_ACTION => Ok(serde_json::json!(crate::trade_items::Edit::parse(value)?)),
        crate::stall_rules::EDIT_ACTION => Ok(serde_json::json!(crate::stall_rules::Edit::parse(value)?)),
        crate::quest_catalog::rules::EDIT_ACTION => Ok(serde_json::json!(crate::quest_catalog::rules::Edit::parse(value)?)),
        "set_auto_mastery" => super::mastery::parameters(value),
        "set_training_radius" => Ok(serde_json::json!(RadiusChange::parse(value)?)),
        "set_training_area" => Ok(serde_json::json!(AreaChange::parse(value)?)),
        "set_profile" => Ok(serde_json::json!(ProfileChange::parse(value)?)),
        "start_trace" => Ok(serde_json::json!(Trace::parse(value)?)),
        "start_trade" => Ok(serde_json::json!(TradeStart::parse(value)?)),
        "walk_to" => Ok(serde_json::json!(WalkTo::parse(value)?)),
        "use_teleport" => Ok(serde_json::json!(UseTeleport::parse(value)?)),
        super::guild_donation::ACTION => super::guild_donation::parameters(value),
        super::guild_invite::ACTION => super::guild_invite::parameters(value),
        "reverse_return" => Ok(serde_json::json!(ReverseReturn::parse(value)?)),
        "start_bot" | "stop_bot" | "return_to_town" | "disconnect" | "sort_inventory" | "stop_trace" | "stop_trade"
            if value.as_object().is_some_and(|o| o.is_empty()) =>
        {
            Ok(value)
        }
        _ => Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Unknown gameplay command or parameters.",
        )),
    }
}

pub(super) fn enabled(action: &str, parameters: &Value, report: &Value) -> bool {
    if action == crate::pick_rules::EDIT_ACTION {
        return crate::pick_rules::Edit::parse(parameters.clone()).is_ok_and(|edit| edit.matches(report));
    }
    if report["bot_controls"] != true {
        return false;
    }
    if crate::profile_settings::standalone::is_edit(action, parameters) {
        return crate::profile_settings::standalone::Edit::parse(parameters.clone()).is_ok_and(|edit| edit.matches_report(report));
    }
    if is_trade_loop_edit(action, parameters) {
        return TradeLoopEdit::parse(parameters.clone()).is_ok_and(|edit| edit.matches(report));
    }
    if let Some(panel) = crate::profile_settings::Panel::for_action(action) {
        if super::matching_password::is_edit(parameters) {
            return super::matching_password::enabled(panel, parameters, report);
        }
        return crate::profile_settings::edit_enabled(panel, parameters, report);
    }
    if super::alchemy::ACTIONS.contains(&action) {
        return super::alchemy::enabled(action, parameters, report);
    }
    if let Some(field) = transition_field(action) {
        let expected_state = match action {
            "leave_party" => report["party_joined"] == true,
            "job_suit_on" => report["job_suit_worn"] == false && report["dead"] != true,
            "job_suit_off" => report["job_suit_worn"] == true && report["dead"] != true,
            _ => false,
        };
        return expected_state && Transition::parse(parameters.clone()).is_ok_and(|change| {
            report[field].as_str() == Some(change.expected_revision.as_str())
        });
    }
    match action {
        super::training_script::ACTION => super::training_script::Assignment::parse(parameters.clone())
            .is_ok_and(|assignment| assignment.matches(report)),
        crate::profile_settings::training::EDIT_ACTION => {
            crate::profile_settings::training::Edit::parse(parameters.clone())
                .is_ok_and(|edit| edit.matches(report))
        }
        crate::profile_settings::conditions::EDIT_ACTION => {
            crate::profile_settings::conditions::Edit::parse(parameters.clone())
                .is_ok_and(|edit| edit.matches(report))
        }
        crate::profile_settings::flowers::EDIT_ACTION => crate::profile_settings::flowers::Edit::parse(parameters.clone())
            .is_ok_and(|edit| edit.matches(report)),
        crate::town_buy::EDIT_ACTION => crate::town_buy::Edit::parse(parameters.clone())
            .is_ok_and(|edit| edit.matches(report)),
        crate::trade_items::EDIT_ACTION => crate::trade_items::Edit::parse(parameters.clone())
            .is_ok_and(|edit| edit.matches(report)),
        crate::stall_rules::EDIT_ACTION => crate::stall_rules::Edit::parse(parameters.clone())
            .is_ok_and(|edit| edit.matches(report)),
        crate::quest_catalog::rules::EDIT_ACTION => crate::quest_catalog::rules::Edit::parse(parameters.clone())
            .is_ok_and(|edit| edit.matches(report)),
        crate::profile_settings::restore::ACTION => crate::profile_settings::restore::Restore::parse(parameters.clone())
            .is_ok_and(|restore| restore.matches(report)),
        "set_auto_mastery" => super::mastery::enabled(parameters, report),
        "start_bot" | "stop_bot" => true,
        "return_to_town" => report["return_controls"] == true,
        "disconnect" => report["disconnect_controls"] == true,
        "sort_inventory" => report["sort_controls"] == true,
        "start_trace" => Trace::parse(parameters.clone()).is_ok_and(|trace| trace.matches(report)),
        "stop_trace" => report["stop_trace_controls"] == true,
        "start_trade" => report["start_trade_controls"] == true && report["trading"] != true
            && report["dead"] != true && TradeStart::parse(parameters.clone()).is_ok_and(|start| start.matches(report)),
        "stop_trade" => report["stop_trade_controls"] == true && report["trading"] != false,
        "walk_to" => WalkTo::parse(parameters.clone()).is_ok_and(|walk| walk.matches(report)),
        "use_teleport" => UseTeleport::parse(parameters.clone()).is_ok_and(|tp| tp.matches(report)),
        super::guild_donation::ACTION => super::guild_donation::enabled(parameters, report),
        super::guild_invite::ACTION => super::guild_invite::enabled(parameters, report),
        "reverse_return" => ReverseReturn::parse(parameters.clone()).is_ok_and(|command| command.matches(report)),
        "set_profile" => ProfileChange::parse(parameters.clone()).is_ok_and(|p| p.matches(report)),
        "set_training_area" => AreaChange::parse(parameters.clone()).is_ok_and(|p| p.matches(report)),
        "set_training_radius" => {
            report["radius_controls"] == true
                && RadiusChange::parse(parameters.clone()).is_ok_and(|p| p.matches(report))
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use crate::{auth, router, tests::fixture};
    use axum::{
        body::{Body, to_bytes},
        http::Request,
    };
    use serde_json::{Value, json};
    use tower::ServiceExt;

    #[tokio::test]
    async fn trade_run_order_requires_the_exact_saved_loop_and_current_economy_access() {
        let (_tmp, app, viewer) = fixture().await;
        let credential = format!("sroster_{}", auth::random());
        let digest = auth::digest(&credential);
        let revision = "a".repeat(64);
        let written = json!({"bot_controls":true,"profile":"Hunt","trading":false,"trade_loop_edit":true,
            "trade_loop":{"runs":3,"revision":revision,"private_fields":["never project this"]}});
        let latest = crate::telemetry::clean(114, written.as_object().unwrap());
        assert_eq!(latest["trade_loop"], json!({"runs":3,"revision":revision}));
        assert_eq!(latest["trade_loop_edit"], true);
        app.db(move |db| {
            db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
            db.execute("UPDATE sroster_character SET latest=?1 WHERE id=1", [json!(latest).to_string()])?;
            Ok(())
        }).await.unwrap();
        let service = router(app.clone());
        let queue = async |expected: &str, order: Value| {
            let request = Request::post("/api/characters/1/commands")
                .header("cookie", format!("sroster_session={viewer}"))
                .header("x-csrf-token", "fixture-csrf")
                .header("content-type", "application/json")
                .body(Body::from(json!({"action":"set_trade_options","request_id":uuid::Uuid::new_v4(),
                    "parameters":{"profile":"Hunt","expected_revision":expected,"loop_order":order}}).to_string())).unwrap();
            service.clone().oneshot(request).await.unwrap().status()
        };
        let claim = async || {
            let request = Request::post("/v1/commands/next")
                .header("authorization", format!("Bearer {credential}"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"server":"Legion","name":"Blade"}"#)).unwrap();
            let response = service.clone().oneshot(request).await.unwrap();
            assert_eq!(response.status(), 200);
            serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap()["command"].clone()
        };
        assert_eq!(queue(&revision, json!([2, 0])).await, 404);
        app.db(|db| {
            db.execute("UPDATE sroster_friendgrant SET permissions='[\"economy_settings\"]' WHERE character_id=1", [])?;
            Ok(())
        }).await.unwrap();
        assert_eq!(queue(&revision, json!([0, 0])).await, 400);
        assert_eq!(queue(&revision, json!([0, 1, 2])).await, 409);
        assert_eq!(queue(&revision, json!([3])).await, 409);
        assert_eq!(queue(&revision, json!([2, 0])).await, 202);
        let next = "b".repeat(64);
        let reordered = next.clone();
        app.db(move |db| {
            db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.trade_loop.revision',?1) WHERE id=1", [reordered])?;
            Ok(())
        }).await.unwrap();
        assert!(claim().await.is_null());
        assert_eq!(queue(&next, json!([2, 0])).await, 202);
        app.db(|db| {
            db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.trading',json('true')) WHERE id=1", [])?;
            Ok(())
        }).await.unwrap();
        assert!(claim().await.is_null());
        assert_eq!(queue(&next, json!([])).await, 409);
        app.db(|db| {
            db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.trading',json('false')) WHERE id=1", [])?;
            Ok(())
        }).await.unwrap();
        assert_eq!(queue(&next, json!([])).await, 202);
        let accepted = claim().await;
        assert_eq!(accepted["parameters"], json!({"profile":"Hunt","expected_revision":next,"loop_order":[]}));
        assert!(accepted.get("script").is_none());
    }

    #[tokio::test]
    async fn single_profile_switch_requires_the_reviewed_profile_and_current_native_choice() {
        let (_tmp, app, viewer) = fixture().await;
        let credential = format!("sroster_{}", auth::random());
        let digest = auth::digest(&credential);
        app.db(move |db| {
            db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
            db.execute_batch(r#"
                UPDATE sroster_character SET latest='{"bot_controls":true,"profile":"Camp","available_profiles":["","Camp","Town"]}' WHERE id=1;
            "#)?;
            Ok(())
        }).await.unwrap();
        let service = router(app.clone());
        let queue = async |from: &str, to: &str| {
            service.clone().oneshot(Request::post("/api/characters/1/commands")
                .header("cookie", format!("sroster_session={viewer}"))
                .header("x-csrf-token", "fixture-csrf").header("content-type", "application/json")
                .body(Body::from(json!({"action":"set_profile","request_id":uuid::Uuid::new_v4(),
                    "parameters":{"expected_profile":from,"profile":to}}).to_string())).unwrap())
                .await.unwrap().status()
        };
        assert_eq!(queue("Camp", "").await, 404);
        app.db(|db| {
            db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
            Ok(())
        }).await.unwrap();
        assert_eq!(queue("Town", "").await, 409);
        assert_eq!(queue("Camp", "town").await, 409);
        assert_eq!(queue("Camp", "Camp").await, 400);
        assert_eq!(queue("Camp", "Town").await, 202);
        app.db(|db| {
            db.execute("UPDATE sroster_character SET latest=json_remove(latest,'$.available_profiles[2]') WHERE id=1", [])?;
            Ok(())
        }).await.unwrap();
        assert_eq!(queue("Camp", "").await, 202);
        let claimed = service.oneshot(Request::post("/v1/commands/next")
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(r#"{"server":"Legion","name":"Blade"}"#)).unwrap()).await.unwrap();
        assert_eq!(claimed.status(), 200);
        let body: Value = serde_json::from_slice(&to_bytes(claimed.into_body(), 4096).await.unwrap()).unwrap();
        assert_eq!(body["command"]["parameters"], json!({"expected_profile":"Camp","profile":""}));
        app.db(|db| {
            assert!(db.prepare("SELECT 1 FROM gameplay_commands WHERE target=1 AND status='cancelled'")?.exists([])?);
            Ok(())
        }).await.unwrap();
    }

    #[tokio::test]
    async fn trade_start_is_bound_to_the_reviewed_loop_and_stop_is_independent() {
        let (_tmp, app, viewer) = fixture().await;
        let credential = format!("sroster_{}", auth::random());
        let digest = auth::digest(&credential);
        let report = json!({"bot_controls":true,"start_trade_controls":true,"stop_trade_controls":true,
            "trading":false,"botting":true,"profile":""});
        let latest = crate::telemetry::clean(114, report.as_object().unwrap());
        assert_eq!(latest["trading"], false);
        assert_eq!(latest["botting"], true);
        app.db(move |db| {
            db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
            db.execute("UPDATE sroster_character SET latest=?1 WHERE id=1", [json!(latest).to_string()])?;
            Ok(())
        }).await.unwrap();
        let service = router(app.clone());
        let queue = async |action: &str, parameters: Value| {
            service.clone().oneshot(Request::post("/api/characters/1/commands")
                .header("cookie", format!("sroster_session={viewer}"))
                .header("x-csrf-token", "fixture-csrf").header("content-type", "application/json")
                .body(Body::from(json!({"action":action,"request_id":uuid::Uuid::new_v4(),
                    "parameters":parameters}).to_string())).unwrap()).await.unwrap().status()
        };
        let claim = async || {
            let response = service.clone().oneshot(Request::post("/v1/commands/next")
                .header("authorization", format!("Bearer {credential}"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"server":"Legion","name":"Blade"}"#)).unwrap()).await.unwrap();
            assert_eq!(response.status(), 200);
            serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 4096).await.unwrap())
                .unwrap()["command"].clone()
        };
        let set_loop = async |sample: Option<Value>| {
            app.db(move |db| {
                db.execute("UPDATE sroster_character SET latest=CASE WHEN ?1 IS NULL THEN json_remove(latest,'$.trade_loop')
                    ELSE json_set(latest,'$.trade_loop',json(?1)) END WHERE id=1", [sample.map(|value| value.to_string())])?;
                Ok(())
            }).await.unwrap();
        };
        assert_eq!(queue("start_trade", json!({"expected_profile":""})).await, 404);
        app.db(|db| {
            db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
            Ok(())
        }).await.unwrap();
        assert_eq!(queue("stop_trade", json!({})).await, 409);
        assert_eq!(queue("start_trade", json!({"expected_profile":"Wrong"})).await, 409);
        assert_eq!(queue("start_trade", json!({"expected_profile":"","route":"unexpected"})).await, 400);

        let revision = "c".repeat(64);
        let replacement = "d".repeat(64);
        let mut observed = report;
        observed["trade_loop"] = json!({"runs":0,"revision":revision,"local_only":"Private path"});
        let empty = crate::telemetry::clean(114, observed.as_object().unwrap());
        assert_eq!(empty["trade_loop"], json!({"runs":0,"revision":revision}));
        observed["trade_loop"]["runs"] = json!(-1);
        assert!(!crate::telemetry::clean(114, observed.as_object().unwrap()).contains_key("trade_loop"));
        set_loop(Some(empty["trade_loop"].clone())).await;
        let reviewed = json!({"expected_profile":"","expected_loop_revision":revision});
        assert_eq!(queue("start_trade", reviewed.clone()).await, 409);
        set_loop(Some(json!({"runs":2,"revision":revision}))).await;
        assert_eq!(queue("start_trade", json!({"expected_profile":""})).await, 409);
        assert_eq!(queue("start_trade", json!({"expected_profile":"","expected_loop_revision":"invalid"})).await, 400);
        assert_eq!(queue("start_trade", json!({"expected_profile":"","expected_loop_revision":replacement})).await, 409);
        assert_eq!(queue("start_trade", reviewed.clone()).await, 202);
        set_loop(Some(json!({"runs":2,"revision":replacement}))).await;
        assert!(claim().await.is_null());

        set_loop(None).await;
        assert_eq!(queue("start_trade", reviewed).await, 409);
        assert_eq!(queue("start_trade", json!({"expected_profile":""})).await, 202);
        app.db(|db| {
            db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.profile','Trade','$.trading',json('true')) WHERE id=1", [])?;
            Ok(())
        }).await.unwrap();
        assert!(claim().await.is_null());
        assert_eq!(queue("stop_trade", json!({"expected_profile":"Trade"})).await, 400);
        assert_eq!(queue("stop_trade", json!({})).await, 202);
        app.db(|db| {
            db.execute("UPDATE sroster_character SET latest=json_remove(latest,'$.profile','$.trading','$.start_trade_controls') WHERE id=1", [])?;
            Ok(())
        }).await.unwrap();
        let stop = claim().await;
        assert_eq!(stop["action"], "stop_trade");
        assert_eq!(stop["parameters"], json!({}));
    }

    #[tokio::test]
    async fn party_and_suit_transitions_recheck_scope_state_and_the_action_revision() {
        let (_tmp, app, viewer) = fixture().await;
        let credential = format!("sroster_{}", auth::random());
        let digest = auth::digest(&credential);
        let party = "a".repeat(64);
        let worn = "b".repeat(64);
        let initial = json!({"bot_controls":true,"party_joined":true,"leave_party_revision":party,
            "job_suit_worn":true,"job_suit_off_revision":worn,"job_suit_on_revision":"bad"});
        let clean = crate::telemetry::clean(50, initial.as_object().unwrap());
        assert_eq!(clean["party_joined"], true);
        assert!(!clean.contains_key("job_suit_on_revision"));
        app.db(move |db| {
            db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
            db.execute("UPDATE sroster_character SET latest=?1 WHERE id=1", [json!(clean).to_string()])?;
            Ok(())
        }).await.unwrap();
        let service = router(app.clone());
        let submit = async |path: &str, data: Value| {
            service.clone().oneshot(Request::post(path)
                .header("cookie", format!("sroster_session={viewer}"))
                .header("x-csrf-token", "fixture-csrf").header("content-type", "application/json")
                .body(Body::from(data.to_string())).unwrap()).await.unwrap().status()
        };
        let claim = async || {
            let response = service.clone().oneshot(Request::post("/v1/commands/next")
                .header("authorization", format!("Bearer {credential}"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"server":"Legion","name":"Blade"}"#)).unwrap()).await.unwrap();
            assert_eq!(response.status(), 200);
            serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 4096).await.unwrap())
                .unwrap()["command"].clone()
        };
        let command = |action: &str, revision: &str| json!({"action":action,"request_id":uuid::Uuid::new_v4(),
            "parameters":{"expected_revision":revision}});
        let path = "/api/characters/1/commands";
        assert_eq!(submit(path, command("leave_party", &party)).await, 404);
        app.db(|db| {
            db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
            Ok(())
        }).await.unwrap();
        assert_eq!(submit(path, command("leave_party", &worn)).await, 409);
        assert_eq!(submit(path, command("job_suit_off", "bad")).await, 400);
        assert_eq!(submit(path, command("job_suit_on", &worn)).await, 409);
        assert_eq!(submit(path, command("leave_party", &party)).await, 202);
        app.db(|db| {
            db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.party_joined',json('false')) WHERE id=1", [])?;
            Ok(())
        }).await.unwrap();
        assert!(claim().await.is_null());
        assert_eq!(submit("/api/commands/batch", json!({"action":"job_suit_off","targets":[{
            "character":1,"request_id":uuid::Uuid::new_v4(),"parameters":{"expected_revision":worn}
        }]})).await, 202);
        let dispatched = claim().await;
        assert_eq!(dispatched["action"], "job_suit_off");
        assert_eq!(dispatched["parameters"]["expected_revision"], worn);
    }

    #[tokio::test]
    async fn trace_commands_recheck_targets_and_keep_stop_available_independently() {
        let (_tmp, app, viewer) = fixture().await;
        let credential = format!("sroster_{}", auth::random());
        let digest = auth::digest(&credential);
        let measurements = json!({
            "bot_controls":true, "botting":true, "tracing":false,
            "trace_targets":["Bard","Visitor","Bard"," Ghost","",{"name":"private fixture"}],
            "trace_targets_source":"spawns", "stop_trace_controls":true,
        });
        let latest = crate::telemetry::clean(114, measurements.as_object().unwrap());
        assert_eq!(latest["trace_targets"], json!(["Bard","Visitor"]));
        assert_eq!(latest["trace_targets_source"], "spawns");
        assert_eq!(latest["tracing"], false);
        assert_eq!(latest["botting"], true);
        app.db(move |db| {
            db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
            db.execute("UPDATE sroster_character SET latest=?1 WHERE id=1", [json!(latest).to_string()])?;
            Ok(())
        }).await.unwrap();
        let service = router(app.clone());
        let send = async |path: &str, data: Value| {
            service.clone().oneshot(Request::post(path)
                .header("cookie", format!("sroster_session={viewer}"))
                .header("x-csrf-token", "fixture-csrf")
                .header("content-type", "application/json")
                .body(Body::from(data.to_string())).unwrap()).await.unwrap().status()
        };
        let claim = async || {
            let response = service.clone().oneshot(Request::post("/v1/commands/next")
                .header("authorization", format!("Bearer {credential}"))
                .header("content-type", "application/json")
                .body(Body::from(json!({"server":"Legion","name":"Blade"}).to_string())).unwrap())
                .await.unwrap();
            assert_eq!(response.status(), 200);
            serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 8192).await.unwrap())
                .unwrap()["command"].clone()
        };
        let path = "/api/characters/1/commands";
        let start = |player: &str| json!({"action":"start_trace","request_id":uuid::Uuid::new_v4(),
            "parameters":{"player":player}});
        assert_eq!(send(path, start("Bard")).await, 404);
        app.db(|db| {
            db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
            Ok(())
        }).await.unwrap();
        assert_eq!(send(path, start(" Bard")).await, 400);
        assert_eq!(send(path, start("Ghost")).await, 409);
        assert_eq!(send(path, start("visitor")).await, 409);
        let batch = "/api/commands/batch";
        let trace = json!({"action":"start_trace","targets":[{"character":1,"request_id":uuid::Uuid::new_v4(),
            "parameters":{"player":"Visitor"}}]});
        assert_eq!(send(batch, trace).await, 202);
        app.db(|db| {
            db.execute("UPDATE sroster_character SET latest=json_remove(latest,'$.trace_targets') WHERE id=1", [])?;
            Ok(())
        }).await.unwrap();
        assert!(claim().await.is_null());
        assert_eq!(send(batch, json!({"action":"stop_trace","targets":[{"character":1,
            "request_id":uuid::Uuid::new_v4()}]})).await, 202);
        let stop = claim().await;
        assert_eq!(stop["action"], "stop_trace");
        assert_eq!(stop["parameters"], json!({}));
    }

    #[test]
    fn training_choices_require_a_complete_report_and_omit_native_paths() {
        let revision = "a".repeat(64);
        let mut report = json!({
            "bot_controls":true,"profile":"","camp":"Field",
            "training_area_options":["Forest","Field"],"training_area_revision":revision,
            "training_script_path":"private-fixture",
        });
        let clean = |report: &Value| crate::telemetry::clean(50, report.as_object().unwrap());
        let choices = clean(&report);
        assert_eq!(choices["training_area_options"], json!(["Field", "Forest"]));
        assert_eq!(choices["training_area_revision"], json!("a".repeat(64)));
        assert!(!choices.contains_key("training_script_path"));

        report["training_area_revision"] = json!("invalid");
        assert!(!clean(&report).contains_key("training_area_options"));
        report["training_area_revision"] = json!("a".repeat(64));
        report["training_area_options"] = json!(["Field", "Field"]);
        assert!(!clean(&report).contains_key("training_area_revision"));
        report["training_area_options"] = json!(["Field", "Forest"]);
        report["bot_controls"] = json!(false);
        assert!(!clean(&report).contains_key("training_area_options"));
    }

    #[tokio::test]
    async fn inventory_sort_rechecks_character_access_and_native_opt_in_at_dispatch() {
        let (_tmp, app, friend) = fixture().await;
        let service = router(app.clone());
        let credential = format!("sroster_{}", auth::random());
        let hash = auth::digest(&credential);
        app.db(move |db| {
            db.execute(
                "UPDATE sroster_installation SET credential_digest=?1",
                [hash],
            )?;
            db.execute(
                "UPDATE sroster_character SET latest='{\"bot_controls\":true}'",
                [],
            )?;
            Ok(())
        })
        .await
        .unwrap();
        let queue = async |parameters: Value| {
            let request = Request::post("/api/characters/1/commands")
                .header("cookie",format!("sroster_session={friend}"))
                .header("x-csrf-token","fixture-csrf")
                .header("content-type","application/json")
                .body(Body::from(json!({"action":"sort_inventory","request_id":uuid::Uuid::new_v4(),"parameters":parameters}).to_string())).unwrap();
            service.clone().oneshot(request).await.unwrap().status()
        };
        let claim = async || {
            let request = Request::post("/v1/commands/next")
                .header("authorization", format!("Bearer {credential}"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"Blade","server":"Legion"}"#))
                .unwrap();
            let response = service.clone().oneshot(request).await.unwrap();
            assert_eq!(response.status(), 200);
            let body: Value =
                serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap())
                    .unwrap();
            body["command"].clone()
        };
        assert_eq!(queue(json!({})).await, 404);
        app.db(|db| {
            db.execute("UPDATE sroster_friendgrant SET access='play'", [])?;
            Ok(())
        })
        .await
        .unwrap();
        assert_eq!(queue(json!({})).await, 409);
        let opt_in = async |enabled: bool| {
            app.db(move |db| {
                db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.sort_controls',json(?1))",[enabled.to_string()])?;
                Ok(())
            }).await.unwrap();
        };
        opt_in(true).await;
        assert_eq!(queue(json!({"container":"storage"})).await, 400);
        assert_eq!(queue(json!({})).await, 202);
        opt_in(false).await;
        assert!(claim().await.is_null());
        opt_in(true).await;
        assert_eq!(queue(json!({})).await, 202);
        app.db(|db| {
            db.execute("UPDATE sroster_friendgrant SET access='read'", [])?;
            Ok(())
        })
        .await
        .unwrap();
        assert!(claim().await.is_null());
        app.db(|db| {
            db.execute("UPDATE sroster_friendgrant SET access='play'", [])?;
            Ok(())
        })
        .await
        .unwrap();
        assert_eq!(queue(json!({})).await, 202);
        let dispatched = claim().await;
        assert_eq!(dispatched["action"], "sort_inventory");
        let id = dispatched["id"].as_str().unwrap();
        let receipt = async |id: &str| {
            let request = Request::get(format!("/api/characters/1/commands?id={id}"))
                .header("cookie", format!("sroster_session={friend}"))
                .body(Body::empty())
                .unwrap();
            service.clone().oneshot(request).await.unwrap()
        };
        let snapshot = async |id: &str| -> Value {
            let response = receipt(id).await;
            assert_eq!(response.status(), 200);
            serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap()
        };
        let in_flight = snapshot(id).await;
        assert_eq!(in_flight["commands"].as_array().unwrap().len(), 1);
        assert_eq!(in_flight["commands"][0]["id"], id);
        assert_eq!(in_flight["commands"][0]["status"], "dispatched");
        assert_eq!(snapshot(&uuid::Uuid::new_v4().to_string()).await["commands"], json!([]));

        let ack = Request::post(format!("/v1/commands/{id}/ack"))
            .header("authorization", format!("Bearer {credential}"))
            .header("content-type", "application/json")
            .body(Body::from(r#"{"name":"Blade","server":"Legion","success":true}"#))
            .unwrap();
        assert_eq!(service.clone().oneshot(ack).await.unwrap().status(), 204);
        assert_eq!(snapshot(id).await["commands"][0]["status"], "done");
        app.db(|db| {
            db.execute("DELETE FROM sroster_friendgrant WHERE character_id=1 AND grantee_id=2", [])?;
            Ok(())
        })
        .await
        .unwrap();
        assert_eq!(receipt(id).await.status(), 404);
    }

    #[tokio::test]
    async fn radius_write_requires_gameplay_scope_opt_in_and_matching_live_camp() {
        let (_tmp, app, friend) = fixture().await;
        let service = router(app.clone());
        let credential = format!("sroster_{}", auth::random());
        let hash = auth::digest(&credential);
        let expected = json!({"radius":35,"profile":"Training","camp":"Camp","camp_x":123.0,"camp_y":12.5,"camp_region":162});
        let mut latest = expected.clone();
        latest["bot_controls"] = json!(true);
        app.db(move |db| {
            db.execute(
                "UPDATE sroster_character SET latest=?1 WHERE id=1",
                [latest.to_string()],
            )?;
            db.execute(
                "UPDATE sroster_installation SET credential_digest=?1",
                [hash],
            )?;
            Ok(())
        })
        .await
        .unwrap();
        let send = |id, radius: f64| {
            Request::post("/api/characters/1/commands")
            .header("cookie",format!("sroster_session={friend}")).header("x-csrf-token","fixture-csrf")
            .header("content-type","application/json").body(Body::from(json!({"request_id":id,"action":"set_training_radius","parameters":{"expected":expected,"radius":radius}}).to_string())).unwrap()
        };
        let claim = || {
            Request::post("/v1/commands/next")
                .header("authorization", format!("Bearer {credential}"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"name":"Blade","server":"Legion"}"#))
                .unwrap()
        };
        let id = uuid::Uuid::new_v4();
        assert_eq!(
            service
                .clone()
                .oneshot(send(id, 36.0))
                .await
                .unwrap()
                .status(),
            404
        );
        app.db(|db| {
            db.execute("UPDATE sroster_friendgrant SET access='play'", [])?;
            Ok(())
        })
        .await
        .unwrap();
        assert_eq!(
            service
                .clone()
                .oneshot(send(id, 36.0))
                .await
                .unwrap()
                .status(),
            409
        );
        app.db(|db| {db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.radius_controls',json('true'))",[])?; Ok(())}).await.unwrap();
        assert_eq!(
            service
                .clone()
                .oneshot(send(id, 0.0))
                .await
                .unwrap()
                .status(),
            400
        );
        for _ in 0..2 {
            assert_eq!(
                service
                    .clone()
                    .oneshot(send(id, 36.0))
                    .await
                    .unwrap()
                    .status(),
                202
            );
        }
        assert_eq!(
            service
                .clone()
                .oneshot(send(id, 37.0))
                .await
                .unwrap()
                .status(),
            409
        );
        app.db(|db| {
            db.execute(
                "UPDATE sroster_character SET latest=json_set(latest,'$.camp','Other')",
                [],
            )?;
            Ok(())
        })
        .await
        .unwrap();
        let response = service.clone().oneshot(claim()).await.unwrap();
        let result: Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap();
        assert!(result["command"].is_null());
        app.db(|db| {
            db.execute(
                "UPDATE sroster_character SET latest=json_set(latest,'$.camp','Camp')",
                [],
            )?;
            Ok(())
        })
        .await
        .unwrap();
        assert_eq!(
            service
                .clone()
                .oneshot(send(uuid::Uuid::new_v4(), 36.0))
                .await
                .unwrap()
                .status(),
            202
        );
        let response = service.clone().oneshot(claim()).await.unwrap();
        let result: Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap();
        assert_eq!(result["command"]["parameters"]["radius"], 36.0);
        assert_eq!(result["command"]["parameters"]["expected"]["camp"], "Camp");
    }
}
