use axum::http::StatusCode;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    db::{ApiError, Result},
    map::routes,
    profile_settings::{lure, training},
    telemetry::{hex_revision, label, profile_name},
};

pub(super) const ACTION: &str = "assign_training_script";

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Scope {
    Saved,
    Lure,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Assignment {
    profile: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    camp: Option<String>,
    expected_revision: String,
    script_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    local_script_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    scope: Option<Scope>,
}

impl Assignment {
    pub(super) fn parse(value: Value) -> Result<Self> {
        let invalid = || ApiError(StatusCode::BAD_REQUEST, "Invalid script assignment.");
        if value.get("script_id").is_none() {
            return Err(invalid());
        }
        let has_camp = value.get("camp").is_some();
        let assignment: Self = serde_json::from_value(value).map_err(|_| invalid())?;
        let valid_scope = match assignment.scope {
            Some(Scope::Lure) => !has_camp && assignment.script_id.is_none(),
            _ => assignment.camp.as_deref().is_some_and(|camp| label(camp, 120)),
        };
        if !profile_name(&assignment.profile) || !valid_scope
            || !hex_revision(&assignment.expected_revision)
            || assignment.script_id.is_some_and(|id| id <= 0)
            || (assignment.script_id.is_none() && assignment.scope.is_none())
            || assignment.local_script_id.as_deref().is_some_and(|id| !hex_revision(id)
                || assignment.scope.is_none() || assignment.script_id.is_some())
        {
            return Err(invalid());
        }
        Ok(assignment)
    }

    pub(super) fn matches(&self, report: &Value) -> bool {
        report["profile"].as_str() == Some(self.profile.as_str())
            && match self.scope {
                Some(Scope::Saved) => report["saved_training_script_revision"].as_str()
                    == Some(self.expected_revision.as_str()),
                Some(Scope::Lure) => report["lure_script_revision"].as_str()
                    == Some(self.expected_revision.as_str()),
                None => report["camp"].as_str() == self.camp.as_deref()
                    && report["training_script_revision"].as_str() == Some(self.expected_revision.as_str()),
            }
    }

    pub(super) fn matches_saved_target(&self, db: &Connection, character: i64) -> Result<bool> {
        match self.scope {
            None => return Ok(true),
            Some(Scope::Lure) => return lure::matches_script(
                db, character, &self.profile, &self.expected_revision, self.local_script_id.as_deref(),
            ),
            Some(Scope::Saved) => {},
        }
        let Some(camp) = self.camp.as_deref() else { return Ok(false); };
        let clear = self.script_id.is_none() && self.local_script_id.is_none();
        if !training::has_script_target(db, character, &self.profile, &self.expected_revision, camp, clear)? {
            return Ok(false);
        }
        match self.local_script_id.as_deref() {
            Some(id) => training::has_local_script(db, character, id, camp),
            None => Ok(true),
        }
    }
}

pub(super) fn parameters(value: Value) -> Result<Value> {
    Ok(json!(Assignment::parse(value)?))
}

pub(super) fn source(db: &Connection, actor: i64, target: i64, request: &Value) -> Result<Option<String>> {
    let assignment = Assignment::parse(request.clone())?;
    let Some(script_id) = assignment.script_id else { return Ok(None) };
    let script: Option<(String, bool)> = db.query_row(
        "SELECT s.script,json_extract(c.latest,'$.training_named_gates') IS 1 FROM saved_route_scripts s
         JOIN sroster_character c ON c.id=?2 AND c.server=s.server
         WHERE s.player=?1 AND s.id=?3",
        params![actor, target, script_id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    ).optional()?;
    let (script, named_gates) = script.ok_or(ApiError(StatusCode::NOT_FOUND, "Saved route unavailable."))?;
    let script = routes::training_script(&script)?;
    if script.needs_named_gates && (!matches!(assignment.scope, Some(Scope::Saved)) || !named_gates) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Named teleports require a saved training area and an updated Sroster plugin."));
    }
    Ok(Some(script.text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{auth, router, tests::fixture};
    use axum::{body::{Body, to_bytes}, http::Request};
    use tower::ServiceExt;

    #[tokio::test]
    async fn lure_assignment_checks_current_private_catalog_and_supports_clear() {
        let (_tmp, app, player) = fixture().await;
        let token = format!("sroster_{}", auth::random());
        let digest = auth::digest(&token);
        let at = chrono::Utc::now().timestamp() - 4;
        app.db(move |db| {
            db.execute("UPDATE sroster_installation SET credential_digest=?1", [digest])?;
            db.execute("UPDATE sroster_character SET reported_at=?1", [at - 1])?;
            Ok(())
        }).await.unwrap();
        let api = router(app.clone());
        let send = async |path: &str, value: Value| api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {token}")).header("content-type", "application/json")
            .body(Body::from(value.to_string())).unwrap()).await.unwrap();
        let report = |at, revision: &str| json!({"version":1,"server":"Legion","name":"Blade","at":at,
            "level":114,"profile":"Hunt","bot_controls":true,"lure_script_revision":revision});
        let frame = |at, revision: &str, assigned, choices: Value| json!({"server":"Legion","name":"Blade","at":at,
            "profile":"Hunt","lure_script":{"assigned":assigned,"revision":revision,"local_scripts":choices}});
        let revision = "a".repeat(64);
        let after = "b".repeat(64);
        let local_id = "c".repeat(64);
        let choices = json!([{"id":local_id,"label":"Patrol"}]);
        let request = json!({"scope":"lure","profile":"Hunt","expected_revision":revision,"script_id":null,"local_script_id":local_id});
        let clear = |revision: &str| json!({"scope":"lure","profile":"Hunt","expected_revision":revision,"script_id":null});
        assert_eq!(send("/v1/report", report(at, &revision)).await.status(), 204);
        assert_eq!(send("/v1/attack", frame(at, &after, false, choices.clone())).await.status(), 409);
        assert_eq!(send("/v1/attack", frame(at, &revision, false, choices.clone())).await.status(), 204);
        let read = async || {
            let response = api.clone().oneshot(Request::get("/api/characters/1/attack")
                .header("cookie", format!("sroster_session={player}")).body(Body::empty()).unwrap()).await.unwrap();
            assert_eq!(response.status(), 200);
            let data: Value = serde_json::from_slice(&to_bytes(response.into_body(), 65536).await.unwrap()).unwrap();
            data["lure_script"].clone()
        };
        let queue = async |parameters: Value| api.clone().oneshot(Request::post("/api/characters/1/commands")
            .header("cookie", format!("sroster_session={player}")).header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(json!({"action":ACTION,"request_id":uuid::Uuid::new_v4(),"parameters":parameters})
                .to_string())).unwrap()).await.unwrap().status();
        assert_eq!(read().await, json!({"assigned":false,"revision":null,"local_scripts":null}));
        assert_eq!(queue(request.clone()).await, 404);
        app.db(|db| {
            db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
            Ok(())
        }).await.unwrap();
        assert_eq!(read().await, json!({"assigned":false,"revision":revision,"local_scripts":choices}));
        assert_eq!(queue(clear(&revision)).await, 409);
        for (key, value) in [("camp", json!("Hill")), ("script_id", json!(1)), ("path", json!("C:/private.txt"))] {
            let mut invalid = request.clone();
            invalid[key] = value;
            assert_eq!(queue(invalid).await, 400);
        }
        let mut other = request.clone();
        other["local_script_id"] = json!("d".repeat(64));
        assert_eq!(queue(other).await, 409);
        let target = json!({"server":"Legion","name":"Blade"});
        let claim = async || {
            let response = send("/v1/commands/next", target.clone()).await;
            let data: Value = serde_json::from_slice(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap();
            data["command"].clone()
        };
        assert_eq!(queue(request.clone()).await, 202);
        let delivered = claim().await;
        assert_eq!(delivered["parameters"], request);
        assert!(delivered.get("script").is_none());
        assert_eq!(queue(request.clone()).await, 202);
        assert_eq!(send("/v1/report", report(at + 1, &revision)).await.status(), 204);
        assert_eq!(send("/v1/attack", frame(at + 1, &revision, false, json!([]))).await.status(), 204);
        assert!(claim().await.is_null());
        assert_eq!(read().await["local_scripts"], json!([]));
        assert_eq!(send("/v1/report", report(at + 2, &after)).await.status(), 204);
        assert!(read().await["revision"].is_null());
        assert_eq!(send("/v1/attack", frame(at + 2, &after, true, json!([]))).await.status(), 204);
        assert_eq!(queue(request).await, 409);
        assert_eq!(queue(clear(&after)).await, 202);
        assert_eq!(claim().await["parameters"], clear(&after));
    }

    #[tokio::test]
    async fn assignment_rechecks_owned_server_script_before_claim_and_keeps_source_out_of_receipts() {
        let (_tmp, app, player) = fixture().await;
        let token = format!("sroster_{}", auth::random());
        let hash = auth::digest(&token);
        let at = chrono::Utc::now().timestamp() - 4;
        app.db(move |db| {
            db.execute("UPDATE sroster_installation SET credential_digest=?1", [hash])?;
            db.execute("UPDATE sroster_character SET reported_at=?1", [at - 1])?;
            db.execute_batch("INSERT INTO saved_route_scripts(id,player,server,name,script,created_at) VALUES
                (1,2,'Legion','Walk','# fixture' || char(10) || 'WALK, 15, -8, 0' || char(10) || 'wait,300',1),
                (2,1,'Legion','Owner route','walk,40,50,0',1),
                (3,2,'Other','Different server','walk,1,2,3',1),
                (4,2,'Legion','Plugin command','walk,1,2,3' || char(10) || 'custom_plugin_action,1',1),
                (5,2,'Legion','Deleted route','walk,9,8,7',1);")?;
            Ok(())
        }).await.unwrap();
        let api = router(app.clone());
        let send = async |path: &str, value: Value| api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {token}")).header("content-type","application/json")
            .body(Body::from(value.to_string())).unwrap()).await.unwrap();
        let revision = "a".repeat(64);
        let enqueue = async |script_id, camp: &str| api.clone().oneshot(Request::post("/api/characters/1/commands")
            .header("cookie", format!("sroster_session={player}")).header("x-csrf-token","fixture-csrf")
            .header("content-type","application/json")
            .body(Body::from(json!({"action":ACTION,"request_id":uuid::Uuid::new_v4(),"parameters":{
                "profile":"Hunt","camp":camp,"expected_revision":revision,"script_id":script_id
            }}).to_string())).unwrap()).await.unwrap().status();
        assert_eq!(send("/v1/report", json!({"version":1,"server":"Legion","name":"Blade","at":at,"level":114,
            "profile":"Hunt","camp":"Field","bot_controls":true,"training_script_revision":revision})).await.status(),204);
        assert_eq!(enqueue(1_i64, "Field").await, 404);
        app.db(|db| {
            db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
            Ok(())
        }).await.unwrap();
        assert_eq!(enqueue(1, "Wrong camp").await, 409);
        assert_eq!(enqueue(2, "Field").await, 404);
        assert_eq!(enqueue(3, "Field").await, 404);
        assert_eq!(enqueue(4, "Field").await, 400);
        assert_eq!(enqueue(5, "Field").await, 202);
        assert_eq!(enqueue(1, "Field").await, 202);
        app.db(|db| {
            db.execute("DELETE FROM saved_route_scripts WHERE id=5", [])?;
            Ok(())
        }).await.unwrap();
        let claim = send("/v1/commands/next", json!({"server":"Legion","name":"Blade"})).await;
        assert_eq!(claim.status(), 200);
        let claimed: Value = serde_json::from_slice(&to_bytes(claim.into_body(), 4096).await.unwrap()).unwrap();
        assert_eq!(claimed["command"]["script"], "walk,15,-8,0\nwait,300\n");
        assert_eq!(claimed["command"]["parameters"]["script_id"], 1);
        let response = api.oneshot(Request::get("/api/characters/1/commands")
            .header("cookie", format!("sroster_session={player}"))
            .body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(response.status(), 200);
        let list: Value = serde_json::from_slice(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap();
        let commands = list["commands"].as_array().unwrap();
        assert_eq!(commands.len(), 2);
        assert!(commands.iter().all(|command| command.get("script").is_none() && command["parameters"].get("script").is_none()));
        assert!(commands.iter().any(|command| command["status"] == "cancelled"));
    }

    #[tokio::test]
    async fn saved_assignment_and_clear_require_a_matching_saved_area_and_separate_opt_in() {
        let (_tmp, app, player) = fixture().await;
        let token = format!("sroster_{}", auth::random());
        let hash = auth::digest(&token);
        let at = chrono::Utc::now().timestamp() - 4;
        app.db(move |db| {
            db.execute("UPDATE sroster_installation SET credential_digest=?1", [hash])?;
            db.execute("UPDATE sroster_character SET reported_at=?1", [at - 1])?;
            db.execute_batch("INSERT INTO saved_route_scripts(id,player,server,name,script,created_at) VALUES
                (1,2,'Legion','Walk','walk,15,-8,0',1),
                (2,1,'Legion','Owner route','walk,40,50,0',1),
                (3,2,'Legion','Ferry route','WALK,1,2,3' || char(10) || 'teleport, İskele Görevlisi, Ferry Ticket Seller Tayun',1);")?;
            Ok(())
        }).await.unwrap();
        let api = router(app.clone());
        let send = async |path: &str, value: Value| api.clone().oneshot(Request::post(path)
            .header("authorization", format!("Bearer {token}")).header("content-type", "application/json")
            .body(Body::from(value.to_string())).unwrap()).await.unwrap();
        let queue = async |action: &str, parameters: Value| api.clone().oneshot(Request::post("/api/characters/1/commands")
            .header("cookie", format!("sroster_session={player}")).header("x-csrf-token", "fixture-csrf")
            .header("content-type", "application/json")
            .body(Body::from(json!({"action":action,"request_id":uuid::Uuid::new_v4(),"parameters":parameters})
                .to_string())).unwrap()).await.unwrap().status();
        let saved = "a".repeat(64);
        let next = "b".repeat(64);
        let login = "9".repeat(32);
        let report = |at, revision: &str, camp: &str| json!({"version":1,"server":"Legion","name":"Blade","at":at,
            "level":114,"profile":"Hunt","camp":camp,"bot_controls":true,"game_session":login,
            "saved_training_script_revision":revision});
        let areas = json!([
            {"name":"Field","enabled":true,"has_script":false},
            {"name":"Hill","enabled":false,"has_script":true},
            {"name":"Unknown","enabled":false,"has_script":null},
        ]);
        let parameters = |camp: &str, script_id: Option<i64>| json!({"profile":"Hunt","camp":camp,"scope":"saved",
            "expected_revision":saved,"script_id":script_id});
        let read_training = async || {
            let response = api.clone().oneshot(Request::get("/api/characters/1/training")
                .header("cookie", format!("sroster_session={player}"))
                .body(Body::empty()).unwrap()).await.unwrap();
            assert_eq!(response.status(), 200);
            serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 16000).await.unwrap()).unwrap()
        };
        let read_named_route = async || {
            let response = api.clone().oneshot(Request::get("/api/characters/1/routes/3")
                .header("cookie", format!("sroster_session={player}"))
                .body(Body::empty()).unwrap()).await.unwrap();
            assert_eq!(response.status(), 200);
            serde_json::from_slice::<Value>(&to_bytes(response.into_body(), 16000).await.unwrap()).unwrap()
        };
        let local_id = "c".repeat(64);
        let native_id = "d".repeat(64);
        let choices = json!([{"id":local_id,"label":"Walk scripts / Kuzey geçidi"}]);
        let native_choices = json!([{"id":native_id,"label":"Hill","assignment":{"kind":"local","id":local_id}}]);
        let mut from_pc = parameters("Field", None);
        from_pc["local_script_id"] = json!(local_id);
        let mut from_area = parameters("Field", None);
        from_area["local_script_id"] = json!(native_id);
        let frame = |at, local_scripts| json!({"server":"Legion","name":"Blade","at":at,
            "profile":"Hunt","areas":areas,"area_revision":saved,"local_scripts":local_scripts});
        let published = send("/v1/report", report(at, &saved, "Field")).await;
        assert_eq!(published.status(), 204);
        assert_eq!(published.headers()["x-sroster-training-script-assignments"], "1");
        assert_eq!(queue(ACTION, parameters("Hill", Some(1))).await, 404);
        app.db(|db| {
            db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
            Ok(())
        }).await.unwrap();
        assert_eq!(queue(ACTION, parameters("Hill", Some(1))).await, 409);
        assert_eq!(queue(ACTION, from_pc.clone()).await, 409);
        let mut private_choice = choices.clone();
        private_choice[0]["path"] = json!("C:/Local fixture/kuzey.txt");
        assert_eq!(send("/v1/training", frame(at, private_choice)).await.status(), 422);
        assert_eq!(send("/v1/training", frame(at, choices.clone())).await.status(), 204);
        assert!(read_training().await["saved_area_scripts"].is_null());
        for invalid in [
            json!([{"id":native_id,"label":"Field"}]),
            json!([{"id":native_id,"label":"Missing"}]),
            json!([{"id":local_id,"label":"Hill"}]),
            json!([{"id":native_id,"label":"Hill"},{"id":next,"label":"Hill"}]),
            json!([{"id":native_id,"label":"Hill","assignment":{"kind":"local","id":next}}]),
        ] {
            let mut sample = frame(at, choices.clone());
            sample["saved_area_scripts"] = invalid;
            assert_eq!(send("/v1/training", sample).await.status(), 400);
        }
        let mut sample = frame(at, choices.clone());
        sample["saved_area_scripts"] = json!([{"id":native_id,"label":"Hill","assignment":{
            "kind":"local","id":local_id,"path":"C:/Local fixture/kuzey.txt"}}]);
        assert_eq!(send("/v1/training", sample.clone()).await.status(), 422);
        sample["saved_area_scripts"] = json!([{"id":native_id,"label":"Hill","assignment":{"kind":"inline"}}]);
        assert_eq!(send("/v1/training", sample.clone()).await.status(), 204);
        assert_eq!(read_training().await["saved_area_scripts"][0]["assignment"], json!({"kind":"inline"}));
        sample["saved_area_scripts"] = native_choices.clone();
        assert_eq!(send("/v1/training", sample).await.status(), 204);
        let observed = read_training().await;
        assert_eq!(observed["area_revision"], saved.as_str());
        assert_eq!(observed["local_scripts"], choices);
        assert_eq!(observed["saved_area_scripts"], native_choices);
        assert_eq!(queue("edit_training_area", json!({"profile":"Hunt","expected_revision":saved,
            "changes":{"operation":"create","name":"New","position":{"region":1,"x":1,"y":2,"z":3},
                "radius":10,"pick_radius":10}})).await, 409);
        assert_eq!(queue(ACTION, parameters("Hill", Some(2))).await, 404);
        assert_eq!(queue(ACTION, parameters("Unknown", Some(1))).await, 409);
        assert_eq!(queue(ACTION, parameters("Missing", Some(1))).await, 409);
        assert_eq!(queue(ACTION, parameters("Field", None)).await, 409);
        let mut both = from_pc.clone();
        both["script_id"] = json!(1);
        assert_eq!(queue(ACTION, both).await, 400);
        let mut unknown_local = from_pc.clone();
        unknown_local["local_script_id"] = json!("f".repeat(64));
        assert_eq!(queue(ACTION, unknown_local).await, 409);
        let mut self_copy = from_area.clone();
        self_copy["camp"] = json!("Hill");
        assert_eq!(queue(ACTION, self_copy).await, 409);
        let mut omitted = parameters("Hill", None);
        omitted.as_object_mut().unwrap().remove("script_id");
        assert_eq!(queue(ACTION, omitted).await, 400);

        let target = json!({"server":"Legion","name":"Blade"});
        assert_eq!(queue(ACTION, parameters("Hill", Some(1))).await, 202);
        let claim = send("/v1/commands/next", target.clone()).await;
        let result: Value = serde_json::from_slice(&to_bytes(claim.into_body(), 4096).await.unwrap()).unwrap();
        assert_eq!(result["command"]["parameters"], parameters("Hill", Some(1)));
        assert_eq!(result["command"]["script"], "walk,15,-8,0\n");
        assert_eq!(queue(ACTION, parameters("Hill", None)).await, 202);
        let claim = send("/v1/commands/next", target.clone()).await;
        let result: Value = serde_json::from_slice(&to_bytes(claim.into_body(), 4096).await.unwrap()).unwrap();
        assert_eq!(result["command"]["parameters"], parameters("Hill", None));
        assert!(result["command"].get("script").is_none());

        assert_eq!(queue(ACTION, from_pc.clone()).await, 202);
        let claim = send("/v1/commands/next", target.clone()).await;
        let result: Value = serde_json::from_slice(&to_bytes(claim.into_body(), 4096).await.unwrap()).unwrap();
        assert_eq!(result["command"]["parameters"], from_pc);
        assert!(result["command"].get("script").is_none());
        assert_eq!(queue(ACTION, from_area.clone()).await, 202);
        let claim = send("/v1/commands/next", target.clone()).await;
        let result: Value = serde_json::from_slice(&to_bytes(claim.into_body(), 4096).await.unwrap()).unwrap();
        assert_eq!(result["command"]["parameters"], from_area);
        assert!(result["command"].get("script").is_none());

        let named_route = parameters("Hill", Some(3));
        let old = read_named_route().await;
        assert_eq!(old["training_compatible"], false);
        assert_eq!(old["training_requires_publisher_update"], true);
        assert_eq!(old["preview"]["teleports"], 1);
        assert_eq!(queue(ACTION, named_route.clone()).await, 400);
        let refresh_named_support = async |stamp, supports_names| {
            let mut latest = report(stamp, &saved, "Field");
            latest["training_named_gates"] = json!(supports_names);
            assert_eq!(send("/v1/report", latest).await.status(), 204);
            let mut sample = frame(stamp, choices.clone());
            sample["saved_area_scripts"] = native_choices.clone();
            assert_eq!(send("/v1/training", sample).await.status(), 204);
        };

        refresh_named_support(at + 1, true).await;
        let supported = read_named_route().await;
        assert_eq!(supported["training_compatible"], true);
        assert_eq!(supported["training_requires_publisher_update"], false);
        assert_eq!(queue(ACTION, named_route.clone()).await, 202);
        refresh_named_support(at + 2, false).await;
        let claim = send("/v1/commands/next", target.clone()).await;
        let result: Value = serde_json::from_slice(&to_bytes(claim.into_body(), 4096).await.unwrap()).unwrap();
        assert!(result["command"].is_null());
        assert_eq!(read_named_route().await["training_requires_publisher_update"], true);

        refresh_named_support(at + 3, true).await;
        assert_eq!(queue(ACTION, named_route.clone()).await, 202);
        let claim = send("/v1/commands/next", target.clone()).await;
        let result: Value = serde_json::from_slice(&to_bytes(claim.into_body(), 4096).await.unwrap()).unwrap();
        assert_eq!(result["command"]["parameters"], named_route);
        assert_eq!(result["command"]["script"], "walk,1,2,3\nteleport,İskele Görevlisi,Ferry Ticket Seller Tayun\n");

        app.db(|db| {
            db.execute("UPDATE sroster_friendgrant SET access='read' WHERE character_id=1", [])?;
            Ok(())
        }).await.unwrap();
        assert!(read_training().await["local_scripts"].is_null());
        assert!(read_training().await["saved_area_scripts"].is_null());
        assert_eq!(queue(ACTION, from_pc.clone()).await, 404);
        assert_eq!(queue(ACTION, from_area.clone()).await, 404);
        app.db(|db| {
            db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
            Ok(())
        }).await.unwrap();
        assert_eq!(queue(ACTION, from_pc.clone()).await, 202);
        assert_eq!(queue(ACTION, from_area.clone()).await, 202);
        assert_eq!(send("/v1/report", report(at + 4, &saved, "Field")).await.status(), 204);
        assert_eq!(send("/v1/training", frame(at + 4, json!([]))).await.status(), 204);
        let claim = send("/v1/commands/next", target.clone()).await;
        let result: Value = serde_json::from_slice(&to_bytes(claim.into_body(), 4096).await.unwrap()).unwrap();
        assert!(result["command"].is_null());
        assert_eq!(queue(ACTION, from_pc.clone()).await, 409);
        assert_eq!(queue(ACTION, from_area).await, 409);

        assert_eq!(queue(ACTION, parameters("Hill", None)).await, 202);
        assert_eq!(send("/v1/report", report(at + 5, &next, "Hill")).await.status(), 204);
        let claim = send("/v1/commands/next", target).await;
        let result: Value = serde_json::from_slice(&to_bytes(claim.into_body(), 4096).await.unwrap()).unwrap();
        assert!(result["command"].is_null());

        refresh_named_support(at + 6, true).await;
        assert_eq!(read_training().await["local_scripts"], choices);
        assert_eq!(send("/v1/events", json!({"server":"Legion","name":"Blade","at":at+6,"events":[
            {"id":uuid::Uuid::new_v4(),"at":at+6,"kind":"game_disconnect","disconnect_session":login}
        ]})).await.status(), 204);
        let disconnected = read_training().await;
        assert!(disconnected["local_scripts"].is_null());
        assert!(disconnected["saved_area_scripts"].is_null());
        assert_eq!(disconnected["areas"][1]["has_script"], true);
        assert_eq!(queue(ACTION, from_pc.clone()).await, 409);

        let mut reconnected = report(at + 7, &next, "Field");
        reconnected["game_session"] = json!("8".repeat(32));
        assert_eq!(send("/v1/report", reconnected).await.status(), 204);
        assert!(read_training().await["local_scripts"].is_null());
        let new_id = "e".repeat(64);
        let new_choices = json!([{"id":new_id,"label":"Walk scripts / Kuzey geçidi"}]);
        let mut current_frame = frame(at + 7, new_choices.clone());
        current_frame["area_revision"] = json!(next);
        assert_eq!(send("/v1/training", current_frame).await.status(), 204);
        assert_eq!(read_training().await["local_scripts"], new_choices);
        from_pc["expected_revision"] = json!(next);
        assert_eq!(queue(ACTION, from_pc.clone()).await, 409);
        from_pc["local_script_id"] = json!(new_id);
        assert_eq!(queue(ACTION, from_pc).await, 202);
    }

    #[test]
    fn native_materialization_removes_comments_and_excludes_unsupported_syntax() {
        let gate_codes = routes::training_script("  # comment\n WALK, -1, 2.5, 3, 4\nteleport,GATE_CH,GATE_WC\n").unwrap();
        assert_eq!(gate_codes.text, "walk,-1,2.5,3,4\nteleport,GATE_CH,GATE_WC\n");
        assert!(!gate_codes.needs_named_gates);
        let ferry = routes::training_script("walk,1,2,3\r\nTelePort, Doji'nin İskelesi , Tayun (Doğu)\r\n").unwrap();
        assert_eq!(ferry.text, "walk,1,2,3\nteleport,Doji'nin İskelesi,Tayun (Doğu)\n");
        assert!(ferry.needs_named_gates);
        for script in [
            "walk,1,2,3\nteleport,GATE_CH,GATE_WC|OTHER",
            "walk,1,2,3\nteleport,Gate\u{2028}extra,Other",
            "walk,1,2,3\nteleport,Gate\tname,Other",
            "walk,1,2,3\nteleport,Gate,Other,Extra",
            "walk,1,2,3\nwait,1\rwait,2",
            "walk,1,2,3\ncast,Owned skill",
        ] {
            assert!(routes::training_script(script).is_err());
        }
    }
}
