//! First-open disclosure and per-scene consent for 3D asset transfers (`3D-FIRST-OPEN`).

use super::preferences;
use crate::{
    auth,
    db::{ApiError, App, Result},
    roster::VISIBLE,
};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
};
use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
pub struct RegionQuery {
    region: Option<u16>,
}

fn character_region(db: &Connection, viewer: i64, character: i64) -> Result<(String, Option<u16>)> {
    let row: Option<(String, Option<u16>)> = db
        .query_row(
            &format!(
                "SELECT c.server,c.latest->>'region' FROM sroster_character c
                 WHERE c.id=?2 AND {VISIBLE}"
            ),
            params![viewer, character],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    row.ok_or(ApiError(StatusCode::NOT_FOUND, "Resource unavailable."))
}

pub(crate) fn has_consent(db: &Connection, viewer: i64, server: &str, region: u16) -> Result<bool> {
    let (_, settings, _) = preferences::load(db, viewer)?;
    if settings.remember_open_consent {
        return Ok(true);
    }
    if region < 0x8000 {
        let sx = i64::from(region & 0xff);
        let sy = i64::from((region >> 8) & 0xff);
        return Ok(db
            .prepare(
                "SELECT 1 FROM viewer3d_scene_consents
                 WHERE player=?1 AND server=?2 AND region<32768
                   AND abs((region & 255) - ?3) <= 1
                   AND abs(((region >> 8) & 255) - ?4) <= 1",
            )?
            .exists(params![viewer, server, sx, sy])?);
    }
    Ok(db
        .prepare(
            "SELECT 1 FROM viewer3d_scene_consents
             WHERE player=?1 AND server=?2 AND region=?3",
        )?
        .exists(params![viewer, server, i64::from(region)])?)
}

pub async fn status(
    State(app): State<App>,
    Path(id): Path<i64>,
    Query(query): Query<RegionQuery>,
    headers: HeaderMap,
) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    app.db(move |db| {
        let (server, current_region) = character_region(db, viewer, id)?;
        let region = query.region.or(current_region);
        let (_, settings, _) = preferences::load(db, viewer)?;
        let scene_consented = match region {
            Some(r) => has_consent(db, viewer, &server, r)?,
            None => settings.remember_open_consent,
        };
        Ok(Json(json!({
            "server": server,
            "region": region,
            "remember": settings.remember_open_consent,
            "consented": scene_consented,
        })))
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConsentInput {
    region: Option<u16>,
    #[serde(default)]
    remember: bool,
}

pub async fn grant(
    State(app): State<App>,
    Path(id): Path<i64>,
    headers: HeaderMap,
    Json(input): Json<ConsentInput>,
) -> Result<Json<Value>> {
    let user = auth::csrf_user(&app, &headers).await?;
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (server, current_region) = character_region(&tx, user.id, id)?;
        let region = input.region.or(current_region).ok_or(ApiError(
            StatusCode::CONFLICT,
            "Character position is unavailable for 3D consent.",
        ))?;
        let now = Utc::now().timestamp();
        tx.execute(
            "INSERT INTO viewer3d_scene_consents(player,server,region,granted_at) VALUES(?1,?2,?3,?4)
             ON CONFLICT(player,server,region) DO UPDATE SET granted_at=excluded.granted_at",
            params![user.id, server, i64::from(region), now],
        )?;
        let remember = if input.remember && !user.locked {
            let (rev, mut settings, _) = preferences::load(&tx, user.id)?;
            if !settings.remember_open_consent {
                settings.remember_open_consent = true;
                let encoded = serde_json::to_string(&settings).map_err(|_| {
                    ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Could not save consent.")
                })?;
                tx.execute(
                    "INSERT INTO viewer3d_preferences(player,revision,settings) VALUES(?1,?2,?3)
                     ON CONFLICT(player) DO UPDATE SET revision=excluded.revision,settings=excluded.settings",
                    params![user.id, rev + 1, encoded],
                )?;
            }
            true
        } else {
            let (_, settings, _) = preferences::load(&tx, user.id)?;
            settings.remember_open_consent
        };
        tx.commit()?;
        Ok(Json(json!({
            "server": server,
            "region": region,
            "remember": remember,
            "consented": true,
        })))
    })
    .await
}
