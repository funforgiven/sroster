pub mod links;
pub mod art;
mod labels;
mod render;
#[cfg(test)]
mod tests;

use crate::{
    auth, containers,
    db::{ApiError, App, Result},
    items::DROP_EVENT_KIND,
    locale::Locale,
    roster::VISIBLE,
};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeMap;

#[derive(Clone, Deserialize, Serialize)]
struct Item {
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name_known: Option<bool>,
    model: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    code: Option<String>,
    quantity: Option<u64>,
    plus: Option<u64>,
    durability: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    expires_at: Option<u64>,
    category: Option<String>,
    unit_gold: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    total_gold: Option<String>,
    rare: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    blue_options: Option<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    blue_attributes: Vec<crate::items::BlueAttribute>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    stat_rolls: crate::items::EquipmentRolls,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    stat_values: crate::items::EquipmentRanges,
    #[serde(default, deserialize_with = "crate::items::Facts::deserialize", skip_serializing_if = "Option::is_none")]
    facts: Option<crate::items::Facts>,
}

#[derive(Serialize)]
pub struct Card {
    item: Item,
    character: String,
    #[serde(skip)]
    server: String,
    #[serde(skip)]
    character_id: i64,
    #[serde(skip)]
    viewer: i64,
    can_share: bool,
    fingerprint: String,
}

#[derive(Deserialize, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Theme {
    Dark,
    Light,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Picture {
    theme: Theme,
    show_name: bool,
    expected: String,
    locale: Option<Locale>,
}

type Target = (i64, String, i64);

pub(crate) fn valid_slot(source: &str, index: i64) -> bool {
    if source == "drop" {
        index > 0
    } else if source == "consignment" {
        u32::try_from(index).is_ok()
    } else {
        index >= 0 && (matches!(source, "carried" | "stall") || containers::is_kind(source))
    }
}

pub(crate) fn snapshot(db: &Connection, viewer: i64, character: i64, source: &str, index: i64) -> Result<serde_json::Value> {
    Ok(json!(current(db, viewer, &(character, source.to_owned(), index))?))
}

fn current(db: &Connection, viewer: i64, target: &Target) -> Result<Card> {
    let (id, source, index) = target;
    let (character,owner,installation,account,server):(String,i64,i64,Option<i64>,String) = db.query_row(
        &format!("SELECT c.name,c.owner_id,c.installation_id,c.account_id,c.server FROM sroster_character c WHERE c.id=?2 AND {VISIBLE}"),
        params![viewer,id], |r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?)),
    )?;
    let mut source_session = None;
    let raw:String=match source.as_str() {
        "carried" => db.query_row(
            "SELECT item.value FROM current_carried_inventory bag,json_each(bag.items) item
             WHERE bag.character=?1 AND item.value->>'slot'=?2",
            params![id,index],|r|r.get(0),
        )?,
        "drop" => db.query_row(
            &format!("SELECT json_object('name',coalesce(e.label,'Unknown item'),'model',e.amount,'category',d.category,'facts',json(d.facts),
                    'blue_options',json_extract(d.facts,'$.blue_options'),
                    'blue_attributes',json(coalesce(json_extract(d.facts,'$.blue_attributes'),'[]')),
                    'stat_rolls',json(coalesce(json_extract(d.facts,'$.stat_rolls'),'{{}}')),
                    'stat_values',json(coalesce(json_extract(d.facts,'$.stat_values'),'{{}}')),
                    'name_known',json(CASE WHEN e.label IS NULL THEN 'false' ELSE 'null' END),
                    'rare',json(CASE {DROP_EVENT_KIND} WHEN 'rare_drop' THEN 'true' ELSE 'false' END))
             FROM character_events e LEFT JOIN drop_items d ON d.event=e.id
             WHERE e.character=?1 AND e.id=?2 AND e.kind IN ('drop','rare_drop') AND (?3 OR e.account IS ?4)"),
            params![id,index,viewer==owner,account],|r|r.get(0),
        )?,
        "stall" => db.query_row(
            &format!("SELECT {} FROM character_stalls s JOIN stall_items i ON i.character=s.character
             WHERE s.character=?1 AND i.slot=?2 AND s.installation=?3 AND s.account IS ?4 AND s.open=1",
                crate::market::private_item()),
            params![id,index,installation,account],|r|r.get(0),
        )?,
        "consignment" => {
            let (item, session) = crate::consignment::item_for_card(db, viewer, *id, *index)?;
            source_session = Some(session);
            item
        },
        kind if containers::is_kind(kind) => db.query_row(
            "SELECT item.value FROM inventory_display_containers c,json_each(c.contents,'$.items') item
             WHERE c.character=?1 AND item.value->>'slot'=?2 AND c.installation=?3 AND c.account IS ?4 AND c.kind=?5",
            params![id,index,installation,account,kind],|r|r.get(0),
        )?,
        _ => return Err(ApiError(StatusCode::BAD_REQUEST,"Unknown item source.")),
    };
    let item: Item = serde_json::from_str(&raw)
        .map_err(|_| ApiError(StatusCode::NOT_FOUND, "Item details unavailable."))?;
    let mut identity = json!([id, source, index, owner, installation, account, item]);
    if let (Some(fields), Some(session)) = (identity.as_array_mut(), source_session) {
        fields.push(json!(session));
    }
    let fingerprint = auth::digest(&identity.to_string());
    Ok(Card {
        item,
        character,
        server,
        character_id: *id,
        viewer,
        can_share: owner == viewer,
        fingerprint,
    })
}

async fn icon(app: &App, card: &Card, public: bool) -> Option<Vec<u8>> {
    let model = card.item.model?;
    let name = (card.item.name_known != Some(false)).then_some(card.item.name.as_str());
    if let Some(art) = &app.item_art {
        if let Some(icon) = art.lookup(&card.server, model, card.item.code.as_deref(), name, public).await {
            return Some(icon);
        }
    }
    if public {
        return None;
    }
    art::discovered(app, card.viewer, card.character_id, model, card.item.code.clone(), name.map(str::to_owned))
        .await.ok()?.0
}

async fn read(app: &App, headers: &HeaderMap, target: Target) -> Result<Card> {
    let user = auth::user(app, headers).await?;
    app.db(move |db| {
        let tx = db.transaction()?;
        current(&tx, user.id, &target)
    })
    .await
}

pub async fn get(
    State(app): State<App>,
    Path(target): Path<Target>,
    headers: HeaderMap,
) -> Result<Json<Card>> {
    Ok(Json(read(&app, &headers, target).await?))
}

pub async fn picture(
    State(app): State<App>,
    Path(target): Path<Target>,
    Query(options): Query<Picture>,
    headers: HeaderMap,
) -> Result<Response> {
    let Picture {
        theme,
        show_name,
        expected,
        locale,
    } = options;
    let locale = locale.unwrap_or(Locale::En);
    let app = &app;
    let png = render_current_picture(app, &headers, target, &expected, |card| async move {
        let icon = icon(app, &card, false).await;
        tokio::task::spawn_blocking(move || {
            render::png(
                &card.item,
                show_name.then_some(card.character.as_str()),
                theme,
                locale,
                icon.as_deref(),
            )
        })
        .await
        .map_err(|_| render::unavailable())?
    })
    .await?;
    Ok(png_response(png, locale))
}

async fn render_current_picture<F>(
    app: &App,
    headers: &HeaderMap,
    target: Target,
    expected: &str,
    draw: impl FnOnce(Card) -> F,
) -> Result<Vec<u8>>
where
    F: std::future::Future<Output = Result<Vec<u8>>>,
{
    let check = || async {
        let card = read(app, headers, target.clone()).await?;
        if card.fingerprint != expected {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "This item changed. Reopen its picture.",
            ));
        }
        Ok(card)
    };
    let png = draw(check().await?).await?;
    // A grant, session, or slot can change while the icon and PNG are prepared.
    check().await?;
    Ok(png)
}

fn png_response(png: Vec<u8>, locale: Locale) -> Response {
    (
        [
            (header::CONTENT_TYPE, "image/png"),
            (header::CONTENT_LANGUAGE, locale.tag()),
            (
                header::CONTENT_DISPOSITION,
                "inline; filename=\"sroster-item.png\"",
            ),
        ],
        png,
    )
        .into_response()
}
