use super::{Item, Target, Theme, current, icon, png_response, render};
use crate::{
    auth,
    db::{ApiError, App, Result},
    live::Change,
    locale::Locale,
};
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::Response,
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

const WEEK: i64 = 7 * 24 * 60 * 60;
const ACTIVE: &str = "l.png IS NOT NULL AND l.expires_at>unixepoch() AND c.owner_id=l.owner";

fn missing() -> ApiError {
    ApiError(StatusCode::NOT_FOUND, "Picture link unavailable.")
}
fn conflict() -> ApiError {
    ApiError(
        StatusCode::CONFLICT,
        "This picture changed. Reload it before continuing.",
    )
}

impl Theme {
    fn name(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Issue {
    request_id: Uuid,
    expected: String,
    theme: Theme,
    show_name: bool,
    locale: Option<Locale>,
}

pub async fn issue(
    State(app): State<App>,
    Path(target): Path<Target>,
    headers: HeaderMap,
    Json(input): Json<Issue>,
) -> Result<(StatusCode, Json<Value>)> {
    let player = auth::writer(&app, &headers).await?;
    let owner = player.id;
    let source = target.clone();
    let mut card = app
        .db(move |db| {
            let tx = db.transaction()?;
            let card = current(&tx, owner, &source)?;
            if !card.can_share {
                return Err(missing());
            }
            Ok(card)
        })
        .await?;
    if card.fingerprint != input.expected {
        return Err(conflict());
    }
    let locale = input.locale.unwrap_or(Locale::En);
    card.item.expires_at = None;
    let item = json!(card.item).to_string();
    let icon_png = icon(&app, &card, true).await;
    let (png, icon_png) = tokio::task::spawn_blocking(move || {
        let png = render::png(
            &card.item,
            input.show_name.then_some(card.character.as_str()),
            input.theme,
            locale,
            icon_png.as_deref(),
        )?;
        Ok::<_, ApiError>((png, icon_png))
    })
    .await
    .map_err(|_| render::unavailable())??;
    let token = auth::random();
    auth::writer(&app, &headers).await?;
    let digest = auth::digest(&token);
    let character = target.0;
    let (id, expires) = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let card = current(&tx, owner, &target)?;
        if !card.can_share {
            return Err(missing());
        }
        if card.fingerprint != input.expected {
            return Err(conflict());
        }
        if tx.prepare("SELECT 1 FROM item_picture_links WHERE owner=?1 AND request_id=?2")?
            .exists(params![owner,input.request_id.to_string()])? {
            return Err(ApiError(StatusCode::CONFLICT,"This request already issued a link. Check Shared item pictures."));
        }
        let count: i64 = tx.query_row(
            "SELECT count(*) FROM item_picture_links WHERE owner=?1 AND expires_at>unixepoch() AND png IS NOT NULL",
            [owner], |r| r.get(0),
        )?;
        if count >= 100 {
            return Err(ApiError(StatusCode::CONFLICT, "You already have 100 active picture links."));
        }
        let result: (i64,i64) = tx.query_row(
            "INSERT INTO item_picture_links(digest,owner,request_id,character,item,theme,show_name,png,revision,expires_at,locale,icon_png)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,1,unixepoch()+?9,?10,?11) RETURNING id,expires_at",
            params![digest, owner, input.request_id.to_string(), target.0, item, input.theme.name(), input.show_name, png, WEEK, locale.tag(), icon_png],
            |r| Ok((r.get(0)?,r.get(1)?)),
        )?;
        tx.commit()?;
        Ok(result)
    }).await?;
    let _ = app.view_changes.send(Change::PictureLinks(character));
    Ok((
        StatusCode::CREATED,
        Json(json!({"id":id,"revision":1,"expires_at":expires,
        "url":format!("{}/api/public/item-pictures/{token}.png",app.origin)})),
    ))
}

pub(crate) fn snapshot(db: &Connection, owner: i64, character: i64) -> Result<Value> {
    db.query_row("SELECT 1 FROM sroster_character WHERE id=?1 AND owner_id=?2",
        params![character, owner], |_| Ok(()))?;
    let links = db.prepare(&format!("SELECT l.id,l.item->>'name',l.theme,l.show_name,l.revision,l.expires_at,l.locale,l.item->>'name_known'
        FROM item_picture_links l JOIN sroster_character c ON c.id=l.character WHERE {ACTIVE}
        AND c.id=?1 AND l.owner=?2 ORDER BY l.expires_at DESC,l.id DESC"))?
        .query_map(params![character, owner], |r| Ok(json!({
            "id": r.get::<_, i64>(0)?,
            "name": r.get::<_, String>(1)?,
            "theme": r.get::<_, String>(2)?,
            "show_name": r.get::<_, bool>(3)?,
            "revision": r.get::<_, i64>(4)?,
            "expires_at": r.get::<_, i64>(5)?,
            "locale": r.get::<_, String>(6)?,
            "name_known": r.get::<_, Option<bool>>(7)?,
        })))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(json!({"links": links}))
}

pub async fn list(
    State(app): State<App>,
    Path(character): Path<i64>,
    headers: HeaderMap,
) -> Result<Json<Value>> {
    let owner = auth::user(&app, &headers).await?.id;
    app.db(move |db| {
        let tx = db.transaction()?;
        Ok(Json(snapshot(&tx, owner, character)?))
    }).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    revision: i64,
    theme: Theme,
    show_name: bool,
    locale: Option<Locale>,
}

pub async fn update(
    State(app): State<App>,
    Path(id): Path<i64>,
    headers: HeaderMap,
    Json(input): Json<Edit>,
) -> Result<StatusCode> {
    let owner = auth::writer(&app, &headers).await?.id;
    let (item, name, stored_locale, icon_png): (String, String, String, Option<Vec<u8>>) = app
        .db(move |db| {
            let (raw, name, revision, locale, icon_png): (String, String, i64, String, Option<Vec<u8>>) = db.query_row(
                &format!(
                    "SELECT l.item,c.name,l.revision,l.locale,l.icon_png FROM item_picture_links l
            JOIN sroster_character c ON c.id=l.character WHERE l.id=?1 AND l.owner=?2 AND {ACTIVE}"
                ),
                params![id, owner],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )?;
            if revision != input.revision {
                return Err(conflict());
            }
            Ok((raw, name, locale, icon_png))
        })
        .await?;
    let item: Item = serde_json::from_str(&item).map_err(|_| missing())?;
    let locale = input.locale.or_else(|| Locale::parse(&stored_locale)).unwrap_or(Locale::En);
    let png = tokio::task::spawn_blocking(move || {
        render::png(&item, input.show_name.then_some(name.as_str()), input.theme, locale, icon_png.as_deref())
    })
    .await
    .map_err(|_| render::unavailable())??;
    auth::writer(&app, &headers).await?;
    let character = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let character = tx.query_row(
            "UPDATE item_picture_links SET png=?1,theme=?2,show_name=?3,locale=?4,revision=revision+1
            WHERE id=?5 AND owner=?6 AND revision=?7 AND png IS NOT NULL AND expires_at>unixepoch()
            AND character IN (SELECT id FROM sroster_character WHERE owner_id=?6) RETURNING character",
            params![
                png,
                input.theme.name(),
                input.show_name,
                locale.tag(),
                id,
                owner,
                input.revision
            ],
            |row| row.get(0),
        ).optional()?.ok_or_else(conflict)?;
        tx.commit()?;
        Ok(character)
    })
    .await?;
    let _ = app.view_changes.send(Change::PictureLinks(character));
    Ok(StatusCode::NO_CONTENT)
}

pub async fn revoke(
    State(app): State<App>,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> Result<StatusCode> {
    let owner = auth::writer(&app, &headers).await?.id;
    let character = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let character = tx.query_row(
            "UPDATE item_picture_links SET png=NULL,icon_png=NULL WHERE id=?1 AND owner=?2
            AND character IN (SELECT id FROM sroster_character WHERE owner_id=?2) RETURNING character",
            params![id, owner],
            |row| row.get(0),
        ).optional()?.ok_or_else(missing)?;
        tx.commit()?;
        Ok(character)
    })
    .await?;
    let _ = app.view_changes.send(Change::PictureLinks(character));
    Ok(StatusCode::NO_CONTENT)
}

pub async fn public(State(app): State<App>, Path(file): Path<String>) -> Result<Response> {
    let token = file
        .strip_suffix(".png")
        .filter(|s| {
            s.len() == 43
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
        })
        .ok_or_else(missing)?;
    let digest = auth::digest(token);
    let (png, locale): (Vec<u8>, String) = app.db(move |db| {
        let query = format!("SELECT l.png,l.locale FROM item_picture_links l JOIN sroster_character c ON c.id=l.character
                             WHERE l.digest=?1 AND {ACTIVE}");
        Ok(db.query_row(&query, [digest], |r| Ok((r.get(0)?, r.get(1)?)))?)
    }).await?;
    Ok(png_response(png, Locale::parse(&locale).unwrap_or(Locale::En)))
}
