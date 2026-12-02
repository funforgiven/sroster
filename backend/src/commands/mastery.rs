use std::collections::HashSet;

use axum::http::StatusCode;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{ApiError, Result};
use crate::telemetry::{hex_revision, label, profile_name};

#[derive(Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct AutoMastery {
    pub(crate) gap: u8,
    pub(crate) masteries: Vec<String>,
    pub(crate) skills: Vec<String>,
}

fn names(values: &[String], maximum: usize, unique: bool) -> bool {
    let mut seen = HashSet::new();
    values.len() <= maximum && values.iter().all(|value| {
        label(value, 120) && (!unique || seen.insert(value))
    })
}

impl AutoMastery {
    pub(crate) fn valid(&self, unique: bool) -> bool {
        self.gap <= 9 && names(&self.masteries, 32, unique) && names(&self.skills, 256, unique)
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Change {
    profile: String,
    expected_revision: String,
    settings: AutoMastery,
}

fn parse(value: Value) -> Result<Change> {
    let invalid = || ApiError(StatusCode::BAD_REQUEST, "Invalid auto mastery settings or revision.");
    let change: Change = serde_json::from_value(value).map_err(|_| invalid())?;
    if !profile_name(&change.profile) || !hex_revision(&change.expected_revision) || !change.settings.valid(true) {
        return Err(invalid());
    }
    Ok(change)
}

pub(super) fn parameters(value: Value) -> Result<Value> { Ok(json!(parse(value)?)) }

pub(super) fn matches_saved_edit(db: &Connection, character: i64, value: &Value) -> Result<bool> {
    let change = parse(value.clone())?;
    crate::activity::matches_mastery_edit(db, character, &change.profile, &change.expected_revision, &change.settings)
}

pub(super) fn enabled(value: &Value, report: &Value) -> bool {
    let profile = value["profile"].as_str();
    let revision = value["expected_revision"].as_str();
    profile.is_some() && profile == report["profile"].as_str()
        && revision.is_some() && revision == report["mastery_edit_revision"].as_str()
}

#[cfg(test)]
mod tests {
    use axum::{body::{Body, to_bytes}, http::Request};
    use serde_json::{Value, json};
    use tower::ServiceExt;

    use crate::{auth, router, tests::fixture};

    #[tokio::test]
    async fn mastery_writes_follow_profile_revision_and_gameplay_access() {
        let (_tmp, app, viewer) = fixture().await;
        let token = format!("sroster_{}", auth::random());
        let hash = auth::digest(&token);
        let revision = "a".repeat(64);
        let latest = json!({"profile":"","mastery_edit_revision":revision,"bot_controls":true});
        let activity = json!({"quests":null,"pets":null,"mastery":{"profile":"","edit_revision":revision,
            "disciplines":[{"id":3,"name":"Fire","level":64}],
            "skills":[{"id":99,"name":"Aura ","mastery":3,"level":18,"active":false,"can_cast":true,"book":20}],
            "catalog":[{"id":30,"mastery":3,"series":0,"name":"Future skill","required_level":80}],
            "auto":{"gap":0,"masteries":[],"skills":["Shield"]}}});
        app.db(move |db| {
            db.execute("UPDATE sroster_installation SET credential_digest=?1", [hash])?;
            db.execute("UPDATE sroster_character SET latest=?1 WHERE id=1", [latest.to_string()])?;
            db.execute("INSERT INTO activity_frames(character,at,observations)
                SELECT id,reported_at,?1 FROM sroster_character WHERE id=1", [activity.to_string()])?;
            Ok(())
        }).await.unwrap();
        let service = router(app.clone());
        let send = async |parameters: Value| {
            service.clone().oneshot(Request::post("/api/characters/1/commands")
                .header("cookie", format!("sroster_session={viewer}"))
                .header("x-csrf-token", "fixture-csrf").header("content-type", "application/json")
                .body(Body::from(json!({"action":"set_auto_mastery","request_id":uuid::Uuid::new_v4(),
                    "parameters":parameters}).to_string())).unwrap()).await.unwrap().status()
        };
        let change = json!({"profile":"","expected_revision":revision,
            "settings":{"gap":3,"masteries":["Fire"],"skills":["Aura ","Shield","Future skill"]}});
        assert_eq!(send(change.clone()).await, 404);
        app.db(|db| {
            db.execute("UPDATE sroster_friendgrant SET access='play' WHERE character_id=1", [])?;
            Ok(())
        }).await.unwrap();
        let mut invalid = change.clone();
        invalid["settings"]["gap"] = json!(10);
        assert_eq!(send(invalid).await, 400);
        let mut invalid = change.clone();
        invalid["settings"]["skills"] = json!(["Aura ","Aura "]);
        assert_eq!(send(invalid).await, 400);
        let mut unavailable = change.clone();
        unavailable["settings"]["skills"] = json!(["Aura"]);
        assert_eq!(send(unavailable).await, 409);
        assert_eq!(send(change.clone()).await, 202);
        let claim = async || {
            let reply = service.clone().oneshot(Request::post("/v1/commands/next")
                .header("authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"server":"Legion","name":"Blade"}"#)).unwrap()).await.unwrap();
            assert_eq!(reply.status(), 200);
            serde_json::from_slice::<Value>(&to_bytes(reply.into_body(), 8192).await.unwrap()).unwrap()
        };
        app.db(|db| {
            db.execute("UPDATE activity_frames SET observations=json_set(observations,'$.mastery.catalog',json('[]'))
                WHERE character=1", [])?;
            Ok(())
        }).await.unwrap();
        assert!(claim().await["command"].is_null());
        let mut clear = change;
        clear["settings"] = json!({"gap":0,"masteries":[],"skills":[]});
        assert_eq!(send(clear).await, 202);
        app.db(|db| {
            db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.profile','Changed') WHERE id=1", [])?;
            Ok(())
        }).await.unwrap();
        assert!(claim().await["command"].is_null());

        let refreshed_revision = "b".repeat(64);
        let refreshed = refreshed_revision.clone();
        app.db(move |db| {
            db.execute("UPDATE sroster_character SET latest=json_set(latest,'$.profile','','$.mastery_edit_revision',?1)
                WHERE id=1", [&refreshed])?;
            db.execute("UPDATE activity_frames SET observations=json_set(observations,'$.mastery.edit_revision',?1,
                '$.mastery.auto.masteries',json('[\"Fire\"]'),'$.mastery.auto.gap',4,
                '$.mastery.auto.skills',json('[\"Shield\",\"Aura \"]')) WHERE character=1", [&refreshed])?;
            Ok(())
        }).await.unwrap();
        let mut reordered = json!({"profile":"","expected_revision":revision,
            "settings":{"gap":4,"masteries":["Fire"],"skills":["Aura ","Shield"]}});
        assert_eq!(send(reordered.clone()).await, 409);
        reordered["expected_revision"] = json!(refreshed_revision);
        assert_eq!(send(reordered.clone()).await, 202);
        assert_eq!(claim().await["command"]["parameters"], reordered);
    }
}
