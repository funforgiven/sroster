use crate::{
    auth,
    db::{App, Result},
};
use axum::{Json, extract::State, http::HeaderMap};
use rusqlite::Connection;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Serialize)]
struct Grant {
    id: i64,
    owner: String,
    access: String,
    permissions: Vec<String>,
    scope: String,
    server: Option<String>,
    expires_at: Option<i64>,
    characters: Vec<Value>,
}

#[cfg(test)]
mod tests;

pub async fn list(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    Ok(Json(app.db(move |db| snapshot(db, viewer)).await?))
}

pub(crate) fn snapshot(db: &Connection, viewer: i64) -> Result<Value> {
    // A left join keeps an account grant visible when it has no current characters.
    let mut query = db.prepare(
        "SELECT g.id,coalesce(n.nickname,p.display_name),g.access,
            CASE WHEN g.all_accounts_owner IS NOT NULL THEN 'all_accounts' WHEN g.account_id IS NOT NULL THEN 'account' ELSE 'character' END,
            coalesce(account.server,single.server),e.expires_at,c.id,c.name,c.server,g.permissions
            FROM active_friend_grants g
            LEFT JOIN sroster_gameaccount account ON account.id=g.account_id
            LEFT JOIN sroster_character single ON single.id=g.character_id
            JOIN sroster_player p ON p.id=coalesce(g.all_accounts_owner,account.owner_id,single.owner_id)
            LEFT JOIN player_nicknames n ON n.player=p.id
            LEFT JOIN friend_grant_expirations e ON e.grant_id=g.id
            LEFT JOIN active_character_grants t ON t.grant_id=g.id
            LEFT JOIN sroster_character c ON c.id=t.character_id
            WHERE g.grantee_id=?1 ORDER BY g.id,c.name,c.server,c.id",
    )?;
    let mut rows = query.query([viewer])?;
    let mut grants = BTreeMap::new();
    while let Some(row) = rows.next()? {
        let id = row.get::<_, i64>(0)?;
        let grant = match grants.entry(id) {
            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::btree_map::Entry::Vacant(entry) => entry.insert(Grant {
                id,
                owner: row.get(1)?,
                access: row.get(2)?,
                scope: row.get(3)?,
                permissions: serde_json::from_str(&row.get::<_, String>(9)?).unwrap_or_default(),
                server: row.get(4)?,
                expires_at: row.get(5)?,
                characters: Vec::new(),
            }),
        };
        if let Some(id) = row.get::<_, Option<i64>>(6)? {
            let mut character = json!({"id":id,"name":row.get::<_,String>(7)?});
            if grant.scope == "all_accounts" {
                character["server"] = json!(row.get::<_, String>(8)?);
            }
            grant.characters.push(character);
        }
    }
    Ok(json!({"grants":grants.into_values().collect::<Vec<_>>()}))
}
