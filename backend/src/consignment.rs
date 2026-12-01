use crate::{
    auth,
    db::{ApiError, App, Result},
    roster::VISIBLE,
    telemetry::{Report, label},
};
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashSet;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Frame {
    game_session: String,
    observed_at: i64,
    items: Vec<Listing>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Listing {
    id: u32,
    model: u32,
    name: Option<String>,
    quantity: Option<u32>,
    price: Option<String>,
    state: u8,
    expires_at: Option<u32>,
}

impl Listing {
    fn view(&self) -> Value {
        let state = match self.state {
            0 => "listed",
            1 => "sold",
            2 => "expired",
            255 => "removed",
            _ => "unknown",
        };
        json!({"id":self.id,"model":self.model,"name":self.name,"quantity":self.quantity,
            "price":self.price,"state":state,"native_state":self.state,"expires_at":self.expires_at})
    }
}

impl Frame {
    fn valid(&self, report_at: i64) -> bool {
        let mut ids = HashSet::new();
        (1..=report_at).contains(&self.observed_at) && self.items.len() <= 255
            && self.items.iter().all(|item| {
                ids.insert(item.id) && item.model != 0 && item.expires_at != Some(0)
                    && item.name.as_deref().is_none_or(|name| label(name, 120))
                    && item.price.as_deref().is_none_or(|price| {
                        price.parse::<u64>().is_ok_and(|amount| amount.to_string() == price)
                    })
            })
    }
}

pub(crate) fn record(
    db: &Connection,
    character: i64,
    installation: i64,
    account: Option<i64>,
    report: &Report,
    session: Option<&str>,
) -> Result<()> {
    let scope = account.zip(session).filter(|_| {
        report.measurements.get("consignment_observation").and_then(Value::as_bool) == Some(true)
    });
    let frame = report.measurements.get("consignment").and_then(|raw| Frame::deserialize(raw).ok())
        .filter(|frame| Some(frame.game_session.as_str()) == session && frame.valid(report.at));
    if let Some(((account, session), mut frame)) = scope.zip(frame) {
        frame.items.sort_by_key(|item| item.id);
        let items: Vec<_> = frame.items.iter().map(Listing::view).collect();
        db.execute(
            "INSERT INTO consignment_frames(character,installation,account,session,observed_at,report_at,items)
             VALUES(?1,?2,?3,?4,?5,?6,?7)
             ON CONFLICT(character) DO UPDATE SET installation=excluded.installation,account=excluded.account,
              session=excluded.session,observed_at=excluded.observed_at,report_at=excluded.report_at,items=excluded.items",
            params![character, installation, account, session, frame.observed_at, report.at, json!(items).to_string()],
        )?;
    } else {
        db.execute("DELETE FROM consignment_frames WHERE character=?1", [character])?;
    }
    Ok(())
}

pub async fn get(State(app): State<App>, Path(id): Path<i64>, headers: HeaderMap) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    Ok(Json(app.db(move |db| {
        let (enabled, fresh, observed_at, raw): (bool, bool, Option<i64>, Option<String>) = db.query_row(
            &format!("SELECT coalesce(json_extract(c.latest,'$.consignment_observation'),0)=1
                  AND c.account_id IS NOT NULL AND s.session IS NOT NULL,
                coalesce(i.revoked_at IS NULL AND i.id IS NOT NULL AND unixepoch(c.received_at)>=unixepoch()-90,0),
                f.observed_at,f.items
                FROM sroster_character c LEFT JOIN sroster_installation i ON i.id=c.installation_id
                LEFT JOIN social_frames s ON s.character=c.id AND s.installation=c.installation_id AND s.account IS c.account_id
                LEFT JOIN consignment_frames f ON f.character=c.id AND f.installation=c.installation_id
                    AND f.account IS c.account_id AND f.report_at=c.reported_at AND f.session=s.session
                WHERE {VISIBLE} AND c.id=?2"),
            params![viewer, id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )?;
        if let Some(raw) = raw {
            let items = serde_json::from_str::<Value>(&raw)
                .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Consignment data unavailable."))?;
            return Ok(json!({"status":"ready","observed_at":observed_at,"fresh":fresh,"items":items}));
        }
        let status = if enabled && fresh { "waiting" } else { "unavailable" };
        Ok(json!({"status":status,"observed_at":null,"fresh":false,"items":[]}))
    }).await?))
}

#[cfg(test)]
mod tests;
