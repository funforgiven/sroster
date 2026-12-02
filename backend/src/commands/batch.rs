use super::{actions, enqueue, notify_changed, receipt_status_sql};
use crate::{
    auth,
    db::{ApiError, App, Result},
};
use axum::{
    Json,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashSet;
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Target {
    character: i64,
    request_id: Uuid,
    #[serde(default = "super::empty_parameters")]
    parameters: Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Batch {
    action: String,
    targets: Vec<Target>,
}

pub async fn queue(
    State(app): State<App>,
    headers: HeaderMap,
    Json(batch): Json<Batch>,
) -> Result<(StatusCode, Json<Value>)> {
    let user = auth::writer(&app, &headers).await?;
    if !matches!(
        batch.action.as_str(),
        "start_bot" | "stop_bot" | "return_to_town" | "disconnect"
            | "set_profile" | "set_training_area" | "start_trace" | "stop_trace" | "reverse_return"
            | "leave_party" | "job_suit_on" | "job_suit_off"
    ) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Unknown selected-character command.",
        ));
    }
    let mut characters = HashSet::new();
    let mut requests = HashSet::new();
    if !(1..=100).contains(&batch.targets.len())
        || batch.targets.iter().any(|t| {
            t.character <= 0 || !characters.insert(t.character) || !requests.insert(t.request_id)
        })
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Choose 1–100 distinct characters with a unique request ID for each.",
        ));
    }
    let measurements = app.live_measurements.clone();
    let receipts = app
        .db(move |db| {
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let mut receipts = Vec::with_capacity(batch.targets.len());
            for target in batch.targets {
                let parameters = actions::parameters(&batch.action, target.parameters)?;
                let id = enqueue(
                    &tx,
                    &measurements,
                    &user,
                    target.character,
                    &batch.action,
                    target.request_id,
                    &parameters,
                )?;
                receipts.push(json!({"character":target.character,"id":id}));
            }
            tx.commit()?;
            Ok(receipts)
        })
        .await?;
    notify_changed(&app, characters);
    Ok((StatusCode::ACCEPTED, Json(json!({"commands":receipts}))))
}

#[derive(Deserialize)]
pub struct ReceiptQuery {
    ids: String,
}

pub async fn receipts(
    State(app): State<App>,
    headers: HeaderMap,
    Query(query): Query<ReceiptQuery>,
) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    let mut ids = Vec::new();
    for raw in query.ids.split(',') {
        let id = Uuid::parse_str(raw)
            .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "Invalid command ID."))?;
        ids.push(id.to_string());
        if ids.len() > 100 {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "Choose up to 100 receipts.",
            ));
        }
    }
    let receipts=app.db(move |db| {
        let tx=db.transaction()?;
        let status = receipt_status_sql();
        let mut query=tx.prepare(&format!("SELECT g.id,c.id,g.action,{status},g.arrival_observed
            FROM gameplay_commands g JOIN sroster_character c ON c.id=g.target
            WHERE {} AND g.id=?2 AND (c.owner_id=?1 OR EXISTS(
              SELECT 1 FROM command_accounts a WHERE a.command=g.id AND a.account IS c.account_id))
              AND (NOT {} OR (c.owner_id=?1 AND g.actor=?1))",crate::roster::VISIBLE,super::SHARED_PICK_RECEIPT))?;
        let mut results=Vec::new();
        for id in ids {
            if let Some(receipt)=query.query_row(params![viewer,id],|row|Ok(json!({"id":row.get::<_,String>(0)?,
                "character":row.get::<_,i64>(1)?,"action":row.get::<_,String>(2)?,"status":row.get::<_,String>(3)?,
                "arrival_observed":row.get::<_,bool>(4)?}))).optional()? {
                results.push(receipt);
            }
        }
        Ok(results)
    }).await?;
    Ok(Json(json!({"commands":receipts})))
}

#[cfg(test)]
mod tests;
