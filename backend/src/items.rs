use crate::{
    auth,
    containers::KINDS,
    db::{ApiError, App, Result},
    roster::VISIBLE,
};
use axum::{
    Json,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::params;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
pub struct Search {
    #[serde(default)]
    q: String,
    source: Option<String>,
    #[serde(default)]
    offset: usize,
}

const PAGE_SIZE: usize = 50;

pub async fn search(
    State(app): State<App>,
    headers: HeaderMap,
    Query(input): Query<Search>,
) -> Result<Json<Value>> {
    let user = auth::user(&app, &headers).await?;
    let source = input.source.as_deref().unwrap_or("all");
    if input.q.chars().count() > 120
        || input.q.chars().any(char::is_control)
        || !(source == "all" || source == "carried" || KINDS.contains(&source))
        || input.offset > 1_000_000
    {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Invalid item search."));
    }
    let needle = input.q.trim().to_lowercase();
    let sql=format!("WITH visible AS (
        SELECT c.id,c.server,c.name,c.installation_id,c.account_id,c.latest,c.reported_at FROM sroster_character c WHERE {VISIBLE}
    ), containers AS (
        SELECT id,server,name,'carried' AS source,reported_at AS at,json_extract(latest,'$.inventory') AS items
        FROM visible WHERE ?2 IN ('all','carried')
        UNION ALL
        SELECT c.id,c.server,c.name,s.kind,s.at,json_extract(s.contents,'$.items')
        FROM visible c JOIN inventory_containers s ON s.character=c.id AND s.installation=c.installation_id AND s.account IS c.account_id
        WHERE ?2='all' OR ?2=s.kind
    ) SELECT c.id,c.server,c.name,c.source,c.at,j.value FROM containers c,json_each(c.items) j
      ORDER BY c.server,c.name,c.id,c.source,CAST(j.value->>'slot' AS INTEGER)");
    let results=app.db(move|db|{
        let mut stmt=db.prepare(&sql)?;
        let mut rows=stmt.query(params![user.id,input.source.as_deref().unwrap_or("all")])?;
        let mut items=Vec::new();
        let mut skip=input.offset;
        let mut next=None;
        while let Some(row)=rows.next()? {
            let raw:String=row.get(5)?;
            let item:Value=serde_json::from_str(&raw).map_err(|_|ApiError(StatusCode::INTERNAL_SERVER_ERROR,"Invalid item data."))?;
            if !item["name"].as_str().is_some_and(|name|name.to_lowercase().contains(&needle)){continue;}
            if skip>0 {skip-=1;continue;}
            if items.len()==PAGE_SIZE {next=Some(input.offset+PAGE_SIZE);break;}
            items.push(json!({"character_id":row.get::<_,i64>(0)?, "server":row.get::<_,String>(1)?,"character":row.get::<_,String>(2)?,
                "source":row.get::<_,String>(3)?,"at":row.get::<_,i64>(4)?,"item":item}));
        }
        Ok(json!({"items":items,"next_offset":next}))
    }).await?;
    Ok(Json(results))
}
