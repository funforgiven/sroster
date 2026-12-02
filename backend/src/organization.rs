pub mod columns;
pub mod gallery;
pub mod layouts;
pub mod overviews;
use std::collections::HashSet;

use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    auth,
    db::{ApiError, App, Result},
    roster::VISIBLE,
};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Group {
    id: Uuid,
    name: String,
    members: Vec<i64>,
    collapsed: bool,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Organization {
    revision: i64,
    order: Vec<i64>,
    groups: Vec<Group>,
}

pub(crate) fn accessible(db: &Connection, user: i64) -> Result<HashSet<i64>> {
    let mut query = db.prepare(&format!(
        "SELECT c.id FROM sroster_character c WHERE {VISIBLE}"
    ))?;
    Ok(query
        .query_map([user], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?)
}

fn repeated<T: Eq + std::hash::Hash>(values: impl IntoIterator<Item = T>) -> bool {
    let mut seen = HashSet::new();
    values.into_iter().any(|value| !seen.insert(value))
}

impl Organization {
    pub(crate) fn retain_characters(&mut self, permitted: &HashSet<i64>) {
        self.order.retain(|id| permitted.contains(id));
        for group in &mut self.groups {
            group.members.retain(|id| permitted.contains(id));
        }
    }

    fn validate(&mut self, visible: &HashSet<i64>) -> Result<()> {
        for group in &mut self.groups {
            group.name = group.name.trim().to_owned();
            if group.name.is_empty()
                || group.name.chars().count() > 80
                || group.name.chars().any(char::is_control)
            {
                return Err(ApiError(
                    StatusCode::BAD_REQUEST,
                    "Use a group name between 1 and 80 characters.",
                ));
            }
        }
        let members = self.groups.iter().flat_map(|group| &group.members);
        if repeated(&self.order)
            || repeated(self.groups.iter().map(|group| group.id))
            || repeated(members.clone())
        {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "Repeated character or group.",
            ));
        }
        if !members.chain(&self.order).all(|id| visible.contains(id)) {
            return Err(ApiError(StatusCode::NOT_FOUND, "Character unavailable."));
        }
        Ok(())
    }
}

pub async fn get(State(app): State<App>, headers: HeaderMap) -> Result<Json<Organization>> {
    let user = auth::user(&app, &headers).await?;
    Ok(Json(
        app.db(move |db| {
            let tx = db.transaction()?;
            let saved: Option<String> = tx
                .query_row(
                    "SELECT organization FROM roster_organization WHERE player=?1",
                    [user.id],
                    |r| r.get(0),
                )
                .optional()?;
            let Some(saved) = saved else {
                return Ok(Organization::default());
            };
            let mut org: Organization = serde_json::from_str(&saved).map_err(|_| {
                ApiError(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Roster organization unavailable.",
                )
            })?;
            let visible = accessible(&tx, user.id)?;
            org.retain_characters(&visible);
            Ok(org)
        })
        .await?,
    ))
}

pub async fn save(
    State(app): State<App>,
    headers: HeaderMap,
    Json(mut org): Json<Organization>,
) -> Result<Json<Organization>> {
    let viewer = auth::writer(&app, &headers).await?.id;
    let saved = app.db(move|db|{
        let tx=db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let revision: i64=tx.query_row("SELECT revision FROM roster_organization WHERE player=?1",[viewer],|r|r.get(0)).optional()?.unwrap_or(0);
        if org.revision!=revision {
            return Err(ApiError(StatusCode::CONFLICT,"Roster changed in another session. Reload your roster settings."));
        }
        org.validate(&accessible(&tx,viewer)?)?;
        org.revision=revision+1;
        tx.execute("INSERT INTO roster_organization(player,revision,organization) VALUES(?1,?2,?3)
                    ON CONFLICT(player) DO UPDATE SET revision=excluded.revision,organization=excluded.organization",
                   params![viewer,org.revision,serde_json::to_string(&org).expect("serializable roster organization")])?;
        crate::alerts::groups::roster_changed(&tx, viewer)?;
        tx.commit()?;
        Ok(org)
    }).await?;
    let _ = app.view_changes.send(crate::live::Change::GoldHistorySettings(viewer));
    let _ = app.view_changes.send(crate::live::Change::AlertGroups(viewer));
    Ok(Json(saved))
}

#[cfg(test)]
mod tests;
