use crate::{
    auth,
    db::{ApiError, App, Result},
    roster::VISIBLE,
    telemetry::{installation_hash, label},
};
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
};
use chrono::Utc;
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) const KINDS: &[&str] = &[
    "equipment",
    "job_pouch",
    "pickup_pet",
    "transport",
    "storage",
    "guild",
];

#[derive(Serialize, Deserialize)]
struct Slot {
    slot: u16,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    quantity: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    plus: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    durability: Option<u64>,
}

#[derive(Serialize, Deserialize)]
struct Container {
    size: u16,
    items: Vec<Slot>,
}

impl Container {
    fn valid(&self) -> bool {
        let mut slots = BTreeSet::new();
        self.size <= 2048
            && self.items.len() <= usize::from(self.size)
            && self.items.iter().all(|item| {
                item.slot < self.size && slots.insert(item.slot) && label(&item.name, 120)
            })
    }
}

#[derive(Deserialize)]
pub struct Report {
    server: String,
    name: String,
    at: i64,
    containers: BTreeMap<String, Option<Container>>,
}

pub async fn ingest(
    State(app): State<App>,
    headers: HeaderMap,
    Json(report): Json<Report>,
) -> Result<StatusCode> {
    let hash = installation_hash(&headers)?;
    if report.at.abs_diff(Utc::now().timestamp()) > 75
        || !label(&report.server, 120)
        || !label(&report.name, 120)
        || report.containers.is_empty()
        || !report.containers.iter().all(|(kind, value)| {
            KINDS.contains(&kind.as_str()) && value.as_ref().is_none_or(Container::valid)
        })
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Invalid container snapshot.",
        ));
    }
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let installation:i64 = tx.query_row("SELECT id FROM sroster_installation WHERE credential_digest=?1 AND revoked_at IS NULL",
            [&hash],|r|r.get(0)).optional()?.ok_or_else(auth::unauthenticated)?;
        // Bind the update to an accepted character report from this installation.
        let (character,account):(i64,Option<i64>)=tx.query_row(
            "SELECT id,account_id FROM sroster_character WHERE installation_id=?1 AND server=?2 AND name=?3 AND reported_at=?4",
            params![installation,report.server,report.name,report.at],|r|Ok((r.get(0)?,r.get(1)?))
        ).optional()?.ok_or(ApiError(StatusCode::CONFLICT,"Publish the matching character report first."))?;
        for (kind,container) in report.containers {
            let contents=container.map(|v|json!(v).to_string());
            tx.execute("INSERT INTO inventory_containers(character,kind,installation,account,at,contents)
                VALUES (?1,?2,?3,?4,?5,?6) ON CONFLICT(character,kind) DO UPDATE SET
                installation=excluded.installation,account=excluded.account,at=excluded.at,contents=excluded.contents
                WHERE inventory_containers.at<excluded.at",params![character,kind,installation,account,report.at,contents])?;
        }
        tx.commit()?;
        Ok(())
    }).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn list(
    State(app): State<App>,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> Result<Json<Value>> {
    let user = auth::user(&app, &headers).await?;
    let containers=app.db(move |db| {
        let tx=db.transaction()?;
        let sql=format!("SELECT c.installation_id,c.account_id FROM sroster_character c WHERE c.id=?2 AND {VISIBLE}");
        let (installation,account):(i64,Option<i64>)=tx.query_row(&sql,params![user.id,id],|r|Ok((r.get(0)?,r.get(1)?)))?;
        let mut query=tx.prepare("SELECT kind,at,contents FROM inventory_containers
            WHERE character=?1 AND installation=?2 AND account IS ?3 ORDER BY kind")?;
        let mut results=BTreeMap::new();
        let mut rows=query.query(params![id,installation,account])?;
        while let Some(row)=rows.next()? {
            let kind:String=row.get(0)?;
            let raw:Option<String>=row.get(2)?;
            let contents:Option<Container>=raw.map(|v|serde_json::from_str(&v)).transpose()
                .map_err(|_|ApiError(StatusCode::INTERNAL_SERVER_ERROR,"Container data unavailable."))?;
            results.insert(kind,json!({"at":row.get::<_,i64>(1)?,"contents":contents}));
        }
        Ok(results)
    }).await?;
    Ok(Json(json!({"containers":containers})))
}
