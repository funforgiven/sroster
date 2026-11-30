use std::{collections::BTreeSet, sync::LazyLock};

use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::{
    auth,
    db::{ApiError, App, Result},
    roster::VISIBLE,
    telemetry::{ReportTarget, hex_revision, installation_hash, profile_name},
};

#[derive(Serialize, Deserialize)]
struct Field {
    section: String,
    key: String,
    label: String,
    unit: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    max: Option<u64>,
}

static FIELDS: LazyLock<Vec<Field>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("protection-fields.json"))
        .expect("valid protection field catalog")
});

#[derive(Deserialize)]
pub struct Frame {
    #[serde(flatten)]
    target: ReportTarget,
    profile: String,
    values: Option<Map<String, Value>>,
    revision: Option<String>,
}

pub(crate) fn known(key: &str) -> bool {
    FIELDS.iter().any(|field| field.key == key)
}

pub(crate) fn valid(key: &str, value: &Value) -> bool {
    let Some(field) = FIELDS.iter().find(|f| f.key == key) else {
        return false;
    };
    match field.unit.as_str() {
        "toggle" => value.is_boolean(),
        "percent" => value.as_f64().is_some_and(|p| (0.0..=100.0).contains(&p)),
        "ms" => value
            .as_u64()
            .is_some_and(|n| n <= field.max.unwrap_or(600000)),
        "count" | "minutes" | "integer_percent" => value
            .as_u64()
            .zip(field.max)
            .is_some_and(|(v, max)| v <= max),
        _ => false,
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    profile: String,
    expected_revision: String,
    changes: Map<String, Value>,
}

pub(crate) fn edit_parameters(value: Value) -> Result<Value> {
    let invalid = || ApiError(StatusCode::BAD_REQUEST, "Invalid protection settings or revision.");
    let edit: Edit = serde_json::from_value(value).map_err(|_| invalid())?;
    if !profile_name(&edit.profile)
        || !hex_revision(&edit.expected_revision)
        || edit.changes.is_empty()
        || edit.changes.iter().any(|(key, value)| !valid(key, value))
    {
        return Err(invalid());
    }
    Ok(json!(edit))
}

pub(crate) fn edit_enabled(parameters: &Value, report: &Value) -> bool {
    let profile = parameters["profile"].as_str();
    let revision = parameters["expected_revision"].as_str();
    profile.is_some()
        && profile == report["profile"].as_str()
        && revision.is_some()
        && revision == report["protection_edit_revision"].as_str()
        && parameters["changes"]
            .as_object()
            .zip(report["protection_edit_keys"].as_array())
            .is_some_and(|(changes, keys)| {
                changes.keys().all(|key| keys.iter().any(|item| item.as_str() == Some(key.as_str())))
            })
}

pub async fn ingest(
    State(app): State<App>,
    headers: HeaderMap,
    Json(frame): Json<Frame>,
) -> Result<StatusCode> {
    let hash = installation_hash(&headers)?;
    if frame
        .values
        .as_ref()
        .is_some_and(|entries| entries.iter().any(|(k, v)| !valid(k, v)))
        || frame.revision.as_deref().is_some_and(|revision| {
            !hex_revision(revision) || frame.values.as_ref().is_none_or(Map::is_empty)
        })
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Unknown or invalid protection field.",
        ));
    }
    app.db(move|db|{
        let tx=db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (character,installation,account)=frame.target.resolve(&tx,&hash)?;
        let (profile,revision,keys):(Option<String>,Option<String>,Option<String>)=tx.query_row(
            "SELECT json_extract(latest,'$.profile'),json_extract(latest,'$.protection_edit_revision'),
            json_extract(latest,'$.protection_edit_keys') FROM sroster_character WHERE id=?1",[character],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
        if profile.as_deref()!=Some(frame.profile.as_str()){return Err(ApiError(StatusCode::CONFLICT,"The active profile has changed."));}
        if frame.revision.is_some() {
            let keys = keys.and_then(|value| serde_json::from_str::<BTreeSet<String>>(&value).ok());
            if frame.revision != revision || !keys.zip(frame.values.as_ref()).is_some_and(|(keys, values)| {
                keys.len() == values.len() && values.keys().all(|key| keys.contains(key))
            }) {
                return Err(ApiError(StatusCode::CONFLICT,"Protection fields do not match the latest publisher revision."));
            }
        }
        tx.execute("INSERT INTO protection_frames(character,installation,account,profile,at,settings,revision) VALUES(?1,?2,?3,?4,?5,?6,?7)
            ON CONFLICT(character) DO UPDATE SET installation=excluded.installation,account=excluded.account,
                profile=excluded.profile,at=excluded.at,settings=excluded.settings,revision=excluded.revision",
            params![character,installation,account,frame.profile,frame.target.at,frame.values.map(|o|Value::Object(o).to_string()),frame.revision])?;
        tx.commit()?;Ok(())
    }).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn get(
    State(app): State<App>,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> Result<Json<Value>> {
    let user = auth::user(&app, &headers).await?;
    let result=app.db(move|db|{
        let sql=format!("SELECT json_extract(c.latest,'$.profile'),p.at,p.settings,
            CASE WHEN p.revision=json_extract(c.latest,'$.protection_edit_revision') THEN p.revision END FROM sroster_character c LEFT JOIN protection_frames p
            ON p.character=c.id AND p.installation=c.installation_id AND p.account IS c.account_id AND p.profile=json_extract(c.latest,'$.profile')
            WHERE {VISIBLE} AND c.id=?2");
        let (profile,at,settings,revision):(Option<String>,Option<i64>,Option<String>,Option<String>)=db.query_row(&sql,params![user.id,id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?)))?;
        let values:Option<Value>=settings.map(|raw|serde_json::from_str(&raw)).transpose().map_err(|_|ApiError(StatusCode::INTERNAL_SERVER_ERROR,"Profile settings unavailable."))?;
        Ok(json!({"profile":profile,"at":at,"values":values,"revision":revision,"fields":*FIELDS}))
    }).await?;
    Ok(Json(result))
}

#[cfg(test)]
mod tests;
