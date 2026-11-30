use axum::http::StatusCode;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    db::{ApiError, Result},
    map::routes,
    telemetry::{hex_revision, label, profile_name},
};

pub(super) const ACTION: &str = "assign_training_script";

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Assignment {
    profile: String,
    camp: String,
    expected_revision: String,
    script_id: i64,
}

impl Assignment {
    pub(super) fn parse(value: Value) -> Result<Self> {
        let invalid = || ApiError(StatusCode::BAD_REQUEST, "Invalid training script assignment.");
        let assignment: Self = serde_json::from_value(value).map_err(|_| invalid())?;
        if !profile_name(&assignment.profile) || !label(&assignment.camp, 120)
            || !hex_revision(&assignment.expected_revision) || assignment.script_id <= 0
        {
            return Err(invalid());
        }
        Ok(assignment)
    }

    pub(super) fn matches(&self, report: &Value) -> bool {
        report["profile"].as_str() == Some(self.profile.as_str())
            && report["camp"].as_str() == Some(self.camp.as_str())
            && report["training_script_revision"].as_str() == Some(self.expected_revision.as_str())
    }
}

pub(super) fn parameters(value: Value) -> Result<Value> {
    Ok(json!(Assignment::parse(value)?))
}

pub(super) fn source(db: &Connection, actor: i64, target: i64, request: &Value) -> Result<String> {
    let assignment = Assignment::parse(request.clone())?;
    let script: Option<String> = db.query_row(
        "SELECT s.script FROM saved_route_scripts s
         JOIN sroster_character c ON c.id=?2 AND c.server=s.server
         WHERE s.player=?1 AND s.id=?3",
        params![actor, target, assignment.script_id],
        |row| row.get(0),
    ).optional()?;
    let script = script.ok_or(ApiError(StatusCode::NOT_FOUND, "Saved route unavailable."))?;
    routes::training_script(&script)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{auth, router, tests::fixture};
    use axum::{body::{Body, to_bytes}, http::Request};
    use tower::ServiceExt;

    #[tokio::test]
    async fn assignment_rechecks_owned_server_script_before_claim_and_keeps_source_out_of_receipts() {
        let (_tmp, app, player) = fixture().await;
        let token = format!("sroster_{}", auth::random());
        let hash = auth::digest(&token);
        let at = chrono::Utc::now().timestamp() - 4;
        app.db(move |db| {
            db.execute("UPDATE sroster_installation SET credential_digest=?1", [hash])?;
            db.execute("UPDATE sroster_character SET reported_at=?1", [at - 1])?;
            db.execute_batch("INSERT INTO saved_route_scripts VALUES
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

    #[test]
    fn native_materialization_removes_comments_and_excludes_unsupported_syntax() {
        assert_eq!(routes::training_script("  # comment\n WALK, -1, 2.5, 3, 4\nteleport,GATE_CH,GATE_WC\n").unwrap(),
            "walk,-1,2.5,3,4\nteleport,GATE_CH,GATE_WC\n");
        for script in [
            "walk,1,2,3\nteleport,GATE_CH,GATE_WC|OTHER",
            "walk,1,2,3\nwait,1\rwait,2",
            "walk,1,2,3\ncast,Owned skill",
        ] {
            assert!(routes::training_script(script).is_err());
        }
    }
}
