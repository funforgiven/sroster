use crate::{
    auth,
    db::{ApiError, App, Result},
    roster::VISIBLE,
    telemetry::{ReportTarget, installation_hash, label},
};
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{TransactionBehavior, params};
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
    #[serde(flatten)]
    target: ReportTarget,
    containers: BTreeMap<String, Option<Container>>,
}

pub async fn ingest(
    State(app): State<App>,
    headers: HeaderMap,
    Json(report): Json<Report>,
) -> Result<StatusCode> {
    let hash = installation_hash(&headers)?;
    if report.containers.is_empty()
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
        let (character, installation, account) = report.target.resolve(&tx, &hash)?;
        for (kind, container) in report.containers {
            let contents = container.map(|mut value| {
                value.items.sort_by_key(|item| item.slot);
                json!(value).to_string()
            });
            tx.execute(
                "INSERT INTO inventory_containers(character,kind,installation,account,at,contents,changed_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?5) ON CONFLICT(character,kind) DO UPDATE SET
                   installation=excluded.installation,account=excluded.account,at=excluded.at,contents=excluded.contents,
                   changed_at=CASE WHEN inventory_containers.installation=excluded.installation
                     AND inventory_containers.account IS excluded.account AND inventory_containers.contents IS excluded.contents
                     THEN coalesce(inventory_containers.changed_at,inventory_containers.at) ELSE excluded.at END
                 WHERE inventory_containers.at<excluded.at",
                params![character,kind,installation,account,report.target.at,contents],
            )?;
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
        let mut query=tx.prepare("SELECT kind,at,contents,coalesce(changed_at,at) FROM inventory_containers
            WHERE character=?1 AND installation=?2 AND account IS ?3 ORDER BY kind")?;
        let mut results=BTreeMap::new();
        let mut rows=query.query(params![id,installation,account])?;
        while let Some(row)=rows.next()? {
            let kind:String=row.get(0)?;
            let raw:Option<String>=row.get(2)?;
            let contents:Option<Container>=raw.map(|v|serde_json::from_str(&v)).transpose()
                .map_err(|_|ApiError(StatusCode::INTERNAL_SERVER_ERROR,"Container data unavailable."))?;
            results.insert(kind,json!({"at":row.get::<_,i64>(1)?,"changed_at":row.get::<_,i64>(3)?,"contents":contents}));
        }
        Ok(results)
    }).await?;
    Ok(Json(json!({"containers":containers})))
}
