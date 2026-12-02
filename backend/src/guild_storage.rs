use crate::{
    auth,
    db::{ApiError, App, Result},
    roster::{GAME_DISCONNECTED_AT, VISIBLE},
};
use axum::{
    Json,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Deserialize)]
pub struct Filter {
    character: Option<i64>,
    #[serde(default)]
    same_guild: bool,
}

/// Keep the evidence for each reporter separate, even when they belong to one guild.
/// The reader's current grants determine which observers they may compare.
pub async fn list(
    State(app): State<App>,
    Query(filter): Query<Filter>,
    headers: HeaderMap,
) -> Result<Json<Value>> {
    let user = auth::user(&app, &headers).await?.id;
    app.db(move |db| {
        let tx = db.transaction()?;
        snapshot(&tx, user, filter.character, filter.same_guild).map(Json)
    }).await
}

pub(crate) fn snapshot(db: &Connection, viewer: i64, character: Option<i64>, same_guild: bool) -> Result<Value> {
    if same_guild && character.is_none() {
        return Err(ApiError(StatusCode::BAD_REQUEST, "Select a character to browse its guild storage."));
    }
    if let Some(id) = character {
        db.query_row(&format!("SELECT c.id FROM sroster_character c WHERE {VISIBLE} AND c.id=?2"),
            params![viewer,id], |_| Ok(()))?;
    }
    let mut query = db.prepare(&format!(
        "SELECT c.owner_id,c.server,o.guild,c.id,c.name,o.changed_at,o.at,o.contents,
                    i.revoked_at IS NULL AND {GAME_DISCONNECTED_AT} IS NULL
                    AND unixepoch(c.received_at)>=unixepoch()-90 AND s.at>=unixepoch()-390 AND
                    (json_extract(s.contents,'$.observed') IS 1 OR json_array_length(s.contents,'$.items')>0
                     OR coalesce(json_extract(s.contents,'$.gold'),0)>0)
             FROM guild_store_observations o JOIN sroster_character c ON c.id=o.character
               AND c.installation_id=o.installation AND c.account_id IS o.account AND json_extract(c.latest,'$.guild')=o.guild
             JOIN sroster_installation i ON i.id=c.installation_id
             LEFT JOIN inventory_containers s ON s.character=c.id AND s.kind='guild' AND s.installation=c.installation_id AND s.account IS c.account_id
             WHERE {VISIBLE} AND (?2 IS NULL OR c.id=?2 OR (?3 AND EXISTS (
                 SELECT 1 FROM sroster_character target WHERE target.id=?2 AND target.owner_id=c.owner_id
                    AND target.server=c.server AND json_extract(target.latest,'$.guild')=o.guild
             ))) ORDER BY o.at DESC,c.id"
    ))?;
    let mut rows = query.query(params![viewer,character,same_guild])?;
    let mut groups: BTreeMap<(String,String,i64),Vec<Value>> = BTreeMap::new();
    while let Some(row) = rows.next()? {
        let contents: String = row.get(7)?;
        let contents: Value = serde_json::from_str(&contents)
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR,"Guild storage unavailable."))?;
        let key = (row.get(1)?,row.get(2)?,row.get(0)?);
        groups.entry(key).or_default().push(json!({
            "character_id":row.get::<_,i64>(3)?,"character":row.get::<_,String>(4)?,
            "changed_at":row.get::<_,i64>(5)?,"at":row.get::<_,i64>(6)?,
            "available":row.get::<_,Option<bool>>(8)?.unwrap_or(false),"contents":contents,
        }));
    }
    let guilds: Vec<_> = groups.into_iter().map(|((server,guild,_),observers)|json!({
        "server":server,"guild":guild,"observers":observers,
    })).collect();
    Ok(json!({"guilds":guilds}))
}

#[cfg(test)]
mod tests;
