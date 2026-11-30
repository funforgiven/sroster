use crate::{
    auth,
    db::{App, Result},
};
use axum::{Json, extract::State, http::HeaderMap};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Serialize)]
struct Grant {
    id: i64,
    owner: String,
    access: String,
    scope: &'static str,
    server: String,
    expires_at: Option<i64>,
    characters: Vec<Value>,
}

#[cfg(test)]
mod tests;

pub async fn list(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    app.db(move|db|{
        // A left join keeps an account grant visible when it has no current characters.
        let mut query=db.prepare("SELECT g.id,coalesce(n.nickname,p.display_name),g.access,
            g.account_id IS NOT NULL,coalesce(account.server,single.server),e.expires_at,c.id,c.name
            FROM active_friend_grants g
            LEFT JOIN sroster_gameaccount account ON account.id=g.account_id
            LEFT JOIN sroster_character single ON single.id=g.character_id
            JOIN sroster_player p ON p.id=coalesce(account.owner_id,single.owner_id)
            LEFT JOIN player_nicknames n ON n.player=p.id
            LEFT JOIN friend_grant_expirations e ON e.grant_id=g.id
            LEFT JOIN sroster_character c ON c.owner_id=p.id AND (c.id=g.character_id OR c.account_id=g.account_id)
            WHERE g.grantee_id=?1 ORDER BY g.id,c.name,c.id")?;
        let mut rows=query.query([viewer])?;
        let mut grants=BTreeMap::new();
        while let Some(row)=rows.next()? {
            let id=row.get::<_,i64>(0)?;
            let grant=match grants.entry(id) {
                std::collections::btree_map::Entry::Occupied(entry)=>entry.into_mut(),
                std::collections::btree_map::Entry::Vacant(entry)=>entry.insert(Grant {
                    id,owner:row.get(1)?,access:row.get(2)?,
                    scope:if row.get::<_,bool>(3)? {"account"} else {"character"},
                    server:row.get(4)?,expires_at:row.get(5)?,characters:Vec::new()
                }),
            };
            if let Some(id)=row.get::<_,Option<i64>>(6)? {
                grant.characters.push(json!({"id":id,"name":row.get::<_,String>(7)?}));
            }
        }
        Ok(Json(json!({"grants":grants.into_values().collect::<Vec<_>>()})))
    }).await
}
