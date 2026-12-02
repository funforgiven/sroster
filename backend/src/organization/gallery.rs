use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, OptionalExtension, Row, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

use super::{layouts, overviews};
use crate::{auth, db::{ApiError, App, Result}, live::Change, telemetry::label};

pub(crate) mod live;

const PAGE_SIZE: i64 = 24;

#[derive(Clone, Copy, Default, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Surface { #[default] Overview, Roster }

impl Surface {
    fn key(self) -> &'static str {
        match self { Self::Overview => "overview", Self::Roster => "roster" }
    }

    fn board(self, db: &Connection, owner: i64, source: Uuid, device: Device) -> Result<Option<Value>> {
        match self {
            Self::Overview => overviews::publication_board(db, owner, source, device),
            Self::Roster => layouts::publication_board(db, owner, source, device),
        }
    }

    pub(crate) fn snapshot(self, db: &Connection, viewer: i64) -> Result<Value> {
        match self {
            Self::Overview => overviews::snapshot(db, viewer),
            Self::Roster => layouts::snapshot(db, viewer),
        }
    }

    fn clear_default(self, db: &Connection, viewer: i64, device: Device) -> Result<()> {
        match self {
            Self::Overview => overviews::clear_default(db, viewer, device),
            Self::Roster => layouts::clear_default(db, viewer, device),
        }
    }

    fn stored(value: &str) -> Self {
        if value == "roster" { Self::Roster } else { Self::Overview }
    }
}

#[derive(Clone, Copy, Eq, Hash, Ord, PartialEq, PartialOrd, Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Device { Computer, Phone }

impl Device {
    pub(super) fn key(self) -> &'static str {
        match self { Self::Computer => "computer", Self::Phone => "phone" }
    }

    fn stored(value: &str) -> Self {
        if value == "phone" { Self::Phone } else { Self::Computer }
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Visibility { Public, Link }

impl Visibility {
    fn key(self) -> &'static str {
        match self { Self::Public => "public", Self::Link => "link" }
    }
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Sort { #[default] Liked, Newest, Used }

#[derive(Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Browse {
    surface: Surface,
    device: Option<Device>,
    sort: Sort,
    offset: u32,
    cache_scope: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preview { source: Uuid, surface: Surface, device: Device }

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Publish {
    source: Uuid,
    surface: Surface,
    device: Device,
    title: String,
    author: String,
    visibility: Visibility,
    source_version: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edit { revision: i64, title: String, author: String, visibility: Visibility }

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Withdrawal { revision: Option<i64> }

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Like { liked: bool }

fn hidden() -> ApiError { ApiError(StatusCode::NOT_FOUND, "Layout publication unavailable.") }

fn invalid() -> ApiError { ApiError(StatusCode::BAD_REQUEST, "Use a title and a public author name of 1 to 80 characters.") }

fn conflict() -> ApiError { ApiError(StatusCode::CONFLICT, "The publication changed. Reload its latest version.") }

fn public_labels<'a>(title: &'a str, author: &'a str) -> Result<(&'a str, &'a str)> {
    let (title, author) = (title.trim(), author.trim());
    if !label(title, 80) || !label(author, 80) { return Err(invalid()); }
    Ok((title, author))
}

fn decode_board(raw: &str, surface: Surface, device: Device) -> Option<Value> {
    match surface {
        Surface::Overview => overviews::normalize_publication_board(raw, device).ok(),
        Surface::Roster => serde_json::from_str(raw).ok(),
    }
}

fn board_column(row: &Row<'_>, surface: Surface, device: Device) -> rusqlite::Result<Value> {
    let index = row.as_ref().column_index("board")?;
    let raw: String = row.get(index)?;
    decode_board(&raw, surface, device).ok_or_else(|| rusqlite::Error::FromSqlConversionFailure(
        index, rusqlite::types::Type::Text,
        Box::new(std::io::Error::new(std::io::ErrorKind::InvalidData, "Invalid published layout board")),
    ))
}

// The public projection never selects source layout IDs, identity attributes or personal settings.
const CARDS: &str = "SELECT g.id,g.surface,g.device,g.title,g.author,g.visibility,g.board,g.revision,g.created,
    (SELECT count(*) FROM layout_gallery_likes l WHERE l.publication=g.id) AS likes,
    (SELECT count(*) FROM layout_gallery_uses u WHERE u.publication=g.id) AS uses,
    coalesce(g.owner=?1,0) AS mine,
    EXISTS(SELECT 1 FROM layout_gallery_likes l WHERE l.publication=g.id AND l.player=?1) AS liked,
    EXISTS(SELECT 1 FROM layout_gallery_uses u WHERE u.publication=g.id AND u.player=?1) AS in_use
    FROM layout_gallery g";

fn card(row: &Row<'_>) -> rusqlite::Result<Value> {
    let surface: String = row.get("surface")?;
    let device: String = row.get("device")?;
    let board = board_column(row, Surface::stored(&surface), Device::stored(&device))?;
    Ok(json!({
        "id":row.get::<_,String>("id")?, "surface":surface,
        "device":device, "title":row.get::<_,String>("title")?,
        "author":row.get::<_,String>("author")?, "visibility":row.get::<_,String>("visibility")?,
        "board":board, "revision":row.get::<_,i64>("revision")?, "created":row.get::<_,i64>("created")?,
        "likes":row.get::<_,i64>("likes")?, "uses":row.get::<_,i64>("uses")?, "mine":row.get::<_,bool>("mine")?,
        "liked":row.get::<_,bool>("liked")?, "in_use":row.get::<_,bool>("in_use")?,
    }))
}

fn read_card(db: &Connection, actor: Option<i64>, id: &str) -> Result<Json<Value>> {
    let value = db.query_row(&format!("{CARDS} WHERE g.id=?2"), params![actor,id], card)
        .optional()?.ok_or_else(hidden)?;
    Ok(Json(value))
}

async fn optional_viewer(app: &App, headers: &HeaderMap, scope: Option<&str>) -> Result<Option<i64>> {
    // A browser WebSocket can carry a cookie even when its open view is a guest.
    if scope == Some("guest") {
        return Ok(None);
    }
    let bound = scope.is_some() || headers.contains_key("x-sroster-cache-scope");
    match auth::user_with_scope(app, headers, scope.map(str::to_owned)).await {
        Ok(member) => Ok(Some(member.id)),
        Err(ApiError(StatusCode::UNAUTHORIZED, _)) if !bound => Ok(None),
        Err(error) => Err(error),
    }
}

fn browse_snapshot(db: &Connection, viewer: Option<i64>, filter: &Browse) -> Result<Value> {
    let order = match filter.sort { Sort::Liked => "likes DESC,", Sort::Used => "uses DESC,", Sort::Newest => "" };
    let mut query = db.prepare(&format!("{CARDS} WHERE g.visibility='public' AND g.surface=?2
        AND (?3 IS NULL OR g.device=?3) ORDER BY {order} g.created DESC,g.id LIMIT ?4 OFFSET ?5"))?;
    let mut entries = query.query_map(params![viewer, filter.surface.key(), filter.device.map(Device::key),
        PAGE_SIZE+1, i64::from(filter.offset)], card)?.collect::<rusqlite::Result<Vec<_>>>()?;
    let next = (entries.len() as i64 > PAGE_SIZE).then(|| u64::from(filter.offset) + PAGE_SIZE as u64);
    entries.truncate(PAGE_SIZE as usize);
    Ok(json!({"entries":entries,"next_offset":next}))
}

pub async fn browse(State(app): State<App>, headers: HeaderMap, Query(mut filter): Query<Browse>) -> Result<Json<Value>> {
    let scope = filter.cache_scope.take();
    let viewer = optional_viewer(&app, &headers, scope.as_deref()).await?;
    app.db(move |db| browse_snapshot(db, viewer, &filter).map(Json)).await
}

pub async fn detail(State(app): State<App>, Path(id): Path<Uuid>, headers: HeaderMap) -> Result<Json<Value>> {
    let viewer = optional_viewer(&app, &headers, None).await?;
    app.db(move |db| read_card(db, viewer, &id.to_string())).await
}

pub async fn mine(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    app.db(move |db| {
        let mut query = db.prepare("SELECT id,source,surface,device,title,author,visibility,revision
            FROM layout_gallery WHERE owner=?1 ORDER BY created DESC,id")?;
        let entries = query.query_map([viewer], |row| Ok(json!({
            "id":row.get::<_,String>(0)?, "source":row.get::<_,String>(1)?, "surface":row.get::<_,String>(2)?,
            "device":row.get::<_,String>(3)?, "title":row.get::<_,String>(4)?, "author":row.get::<_,String>(5)?,
            "visibility":row.get::<_,String>(6)?, "revision":row.get::<_,i64>(7)?,
        })))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(Json(json!({"entries":entries})))
    }).await
}

pub async fn preview(State(app): State<App>, headers: HeaderMap, Query(input): Query<Preview>) -> Result<Json<Value>> {
    let viewer = auth::user(&app, &headers).await?.id;
    app.db(move |db| {
        let tx = db.transaction()?;
        preview_snapshot(&tx, viewer, input.surface, input.source, input.device).map(Json)
    }).await
}

pub(crate) fn preview_snapshot(db: &Connection, owner: i64, surface: Surface, source: Uuid, device: Device) -> Result<Value> {
    let board = surface.board(db, owner, source, device)?.ok_or_else(hidden)?;
    let source_version = auth::digest(&board.to_string());
    let publication = db.query_row("SELECT id,revision,title,author,visibility FROM layout_gallery
        WHERE owner=?1 AND surface=?2 AND device=?3 AND source=?4",
        params![owner,surface.key(),device.key(),source.to_string()], |row| Ok(json!({
            "id":row.get::<_,String>(0)?, "revision":row.get::<_,i64>(1)?,
            "title":row.get::<_,String>(2)?, "author":row.get::<_,String>(3)?, "visibility":row.get::<_,String>(4)?,
        }))).optional()?;
    Ok(json!({
        "surface":surface.key(), "device":device.key(), "board":board,
        "source_version":source_version, "publication":publication,
    }))
}

pub async fn publish(State(app): State<App>, headers: HeaderMap, Json(input): Json<Publish>) -> Result<(StatusCode, Json<Value>)> {
    let viewer = auth::writer(&app, &headers).await?.id;
    let surface = input.surface;
    let value = app.db(move |db| {
        let (title, author) = public_labels(&input.title, &input.author)?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let board = input.surface.board(&tx, viewer, input.source, input.device)?.ok_or_else(hidden)?.to_string();
        if input.source_version.is_some_and(|expected| expected != auth::digest(&board)) {
            return Err(ApiError(StatusCode::CONFLICT, "The source layout changed. Reload its preview before publishing."));
        }
        let id = Uuid::new_v4().to_string();
        let inserted = tx.execute("INSERT INTO layout_gallery(id,owner,surface,device,source,title,author,visibility,board,created)
            VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,unixepoch()) ON CONFLICT(owner,surface,device,source) DO NOTHING",
            params![id,viewer,input.surface.key(),input.device.key(),input.source.to_string(),title,author,input.visibility.key(),board])?;
        if inserted == 0 { return Err(conflict()); }
        let value = read_card(&tx, Some(viewer), &id)?;
        tx.commit()?;
        Ok(value)
    }).await?;
    let _ = app.view_changes.send(Change::LayoutSettings(viewer, surface));
    let _ = app.view_changes.send(Change::LayoutGallery);
    Ok((StatusCode::CREATED, value))
}

pub async fn edit(State(app): State<App>, Path(id): Path<Uuid>, headers: HeaderMap, Json(edit): Json<Edit>) -> Result<Json<Value>> {
    let viewer = auth::writer(&app, &headers).await?.id;
    let (value, changed, surface) = app.db(move |db| {
        let (title, author) = public_labels(&edit.title, &edit.author)?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let id = id.to_string();
        let (revision, surface) = tx.query_row("SELECT revision,surface FROM layout_gallery WHERE owner=?1 AND id=?2",
            params![viewer,id], |row| Ok((row.get::<_,i64>(0)?,row.get::<_,String>(1)?))).optional()?.ok_or_else(hidden)?;
        if revision != edit.revision { return Err(conflict()); }
        let changed = tx.execute("UPDATE layout_gallery SET title=?2,author=?3,visibility=?4,revision=revision+1
            WHERE id=?1 AND (title!=?2 OR author!=?3 OR visibility!=?4)", params![id,title,author,edit.visibility.key()])?;
        let value = read_card(&tx, Some(viewer), &id)?;
        tx.commit()?;
        Ok((value, changed != 0, Surface::stored(&surface)))
    }).await?;
    if changed {
        let _ = app.view_changes.send(Change::LayoutSettings(viewer, surface));
        let _ = app.view_changes.send(Change::LayoutPublication(id));
    }
    Ok(value)
}

pub async fn withdraw(State(app): State<App>, Path(id): Path<Uuid>, Query(confirmation): Query<Withdrawal>,
    headers: HeaderMap) -> Result<StatusCode> {
    let viewer = auth::writer(&app, &headers).await?.id;
    let surface = app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let id = id.to_string();
        let (revision, surface) = tx.query_row("SELECT revision,surface FROM layout_gallery WHERE owner=?1 AND id=?2",
            params![viewer,id], |row| Ok((row.get::<_,i64>(0)?,row.get::<_,String>(1)?))).optional()?.ok_or_else(hidden)?;
        if confirmation.revision.is_some_and(|expected| expected != revision) { return Err(conflict()); }
        tx.execute("DELETE FROM layout_gallery WHERE owner=?1 AND id=?2", params![viewer,id])?;
        tx.commit()?;
        Ok(Surface::stored(&surface))
    }).await?;
    let _ = app.view_changes.send(Change::LayoutSettings(viewer, surface));
    let _ = app.view_changes.send(Change::LayoutPublication(id));
    Ok(StatusCode::NO_CONTENT)
}

pub async fn like(State(app): State<App>, Path(id): Path<Uuid>, headers: HeaderMap, Json(change): Json<Like>) -> Result<Json<Value>> {
    let viewer = auth::writer(&app, &headers).await?.id;
    let (value, changed) = app.db(move |db| {
        let id = id.to_string();
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let changed = if change.liked {
            tx.execute("INSERT OR IGNORE INTO layout_gallery_likes(publication,player)
                SELECT id,?2 FROM layout_gallery WHERE id=?1", params![id,viewer])?
        } else {
            tx.execute("DELETE FROM layout_gallery_likes WHERE publication=?1 AND player=?2", params![id,viewer])?
        };
        let value = read_card(&tx, Some(viewer), &id)?;
        tx.commit()?;
        Ok((value, changed != 0))
    }).await?;
    if changed { let _ = app.view_changes.send(Change::LayoutGallery); }
    Ok(value)
}

pub async fn adopt(State(app): State<App>, Path(id): Path<Uuid>, headers: HeaderMap) -> Result<Json<Value>> {
    let viewer = auth::writer(&app, &headers).await?.id;
    let (value, affected) = app.db(move |db| {
        let id = id.to_string();
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (owner, surface, device) = tx.query_row("SELECT owner,surface,device FROM layout_gallery WHERE id=?1", [&id],
            |row| Ok((row.get::<_,i64>(0)?,row.get::<_,String>(1)?,row.get::<_,String>(2)?)))
            .optional()?.ok_or_else(hidden)?;
        if owner == viewer { return Err(ApiError(StatusCode::BAD_REQUEST, "Select your own layouts from the personal editor.")); }
        let changed = tx.execute("INSERT INTO layout_gallery_uses(player,surface,device,publication) VALUES(?1,?2,?3,?4)
            ON CONFLICT(player,surface,device) DO UPDATE SET publication=excluded.publication
            WHERE publication!=excluded.publication", params![viewer,surface,device,id])?;
        let surface = Surface::stored(&surface);
        if changed != 0 { surface.clear_default(&tx, viewer, Device::stored(&device))?; }
        let value = read_card(&tx, Some(viewer), &id)?;
        tx.commit()?;
        Ok((value, (changed != 0).then_some(surface)))
    }).await?;
    if let Some(surface) = affected {
        let _ = app.view_changes.send(Change::LayoutSettings(viewer, surface));
        let _ = app.view_changes.send(Change::LayoutGallery);
    }
    Ok(value)
}

pub async fn stop_using(State(app): State<App>, Path(id): Path<Uuid>, headers: HeaderMap) -> Result<StatusCode> {
    let viewer = auth::writer(&app, &headers).await?.id;
    let surface = app.db(move |db| Ok(db.query_row(
        "DELETE FROM layout_gallery_uses WHERE player=?1 AND publication=?2 RETURNING surface",
        params![viewer,id.to_string()], |row| row.get::<_,String>(0),
    ).optional()?)).await?;
    if let Some(surface) = surface {
        let _ = app.view_changes.send(Change::LayoutSettings(viewer, Surface::stored(&surface)));
        let _ = app.view_changes.send(Change::LayoutGallery);
    }
    Ok(StatusCode::NO_CONTENT)
}

pub(super) fn clear_use(db: &Connection, viewer: i64, surface: Surface, device: Device) -> Result<bool> {
    let changed = db.execute("DELETE FROM layout_gallery_uses WHERE player=?1 AND surface=?2 AND device=?3",
        params![viewer,surface.key(),device.key()])?;
    Ok(changed != 0)
}

pub(super) fn adoptions(db: &Connection, viewer: i64, surface: Surface) -> Result<Value> {
    let mut result = json!({"computer":null,"phone":null});
    let mut query = db.prepare("SELECT g.id,g.device,g.title,g.board,g.revision FROM layout_gallery_uses u
        JOIN layout_gallery g ON g.id=u.publication WHERE u.player=?1 AND u.surface=?2")?;
    let mut rows = query.query(params![viewer,surface.key()])?;
    while let Some(row) = rows.next()? {
        let device: String = row.get("device")?;
        result[device.as_str()] = json!({"id":row.get::<_,String>("id")?,"title":row.get::<_,String>("title")?,
            "board":board_column(row,surface,Device::stored(&device))?,"revision":row.get::<_,i64>("revision")?});
    }
    Ok(result)
}

/// Follow changes to a personal layout in the same transaction that saves the original.
pub(super) fn refresh_sources(db: &Connection, owner: i64, surface: Surface,
    board: impl Fn(Uuid, Device) -> Option<Value>,
) -> Result<Vec<Uuid>> {
    let mut query = db.prepare("SELECT id,source,device,board FROM layout_gallery WHERE owner=?1 AND surface=?2")?;
    let publications = query.query_map(params![owner,surface.key()], |row| Ok((
        row.get::<_,String>(0)?,row.get::<_,String>(1)?,row.get::<_,String>(2)?,row.get::<_,String>(3)?,
    )))?.collect::<rusqlite::Result<Vec<_>>>()?;
    let mut changed = Vec::new();
    for (id, source, device, stored) in publications {
        let device = Device::stored(&device);
        if let Some(value) = Uuid::parse_str(&source).ok().and_then(|uuid| board(uuid, device)) {
            let serialized = value.to_string();
            if stored != serialized {
                let revision_change = if decode_board(&stored, surface, device).as_ref() == Some(&value) { 0 } else { 1 };
                db.execute("UPDATE layout_gallery SET board=?2,revision=revision+?3 WHERE id=?1",
                    params![id,serialized,revision_change])?;
                if revision_change != 0 { changed.extend(Uuid::parse_str(&id).ok()); }
            }
        } else {
            db.execute("DELETE FROM layout_gallery WHERE id=?1", [&id])?;
            changed.extend(Uuid::parse_str(&id).ok());
        }
    }
    Ok(changed)
}

pub(super) fn notify_save(app: &App, viewer: i64, surface: Surface, publications: Vec<Uuid>, removed_use: bool) {
    let _ = app.view_changes.send(Change::LayoutSettings(viewer, surface));
    if removed_use { let _ = app.view_changes.send(Change::LayoutGallery); }
    for id in publications {
        let _ = app.view_changes.send(Change::LayoutPublication(id));
    }
}

#[cfg(test)]
mod tests;
