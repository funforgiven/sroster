use crate::{
    auth,
    db::{ApiError, App, Result},
    item_cards::art,
    items::DROP_EVENT_KIND,
    live::Change,
    live_measurements::Measurements,
};
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    response::Response,
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::{collections::HashSet, time::Instant};
pub mod live;
pub mod samples;

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Corner {
    #[default]
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Theme {
    #[default]
    Dark,
    Light,
}

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum DropFilter {
    #[default]
    All,
    Rare,
    RareAndBlue,
}

impl DropFilter {
    fn includes(self, rare: bool, blue: bool) -> bool {
        match self {
            Self::All => true,
            Self::Rare => rare,
            Self::RareAndBlue => rare || blue,
        }
    }
}

fn normal_scale() -> u16 {
    100
}
fn legacy_duration() -> u8 {
    15
}

#[derive(Default, Deserialize, Serialize)]
pub struct Settings {
    characters: Vec<i64>,
    corner: Corner,
    hide_names: bool,
    split: bool,
    panels: bool,
    level_xp: bool,
    hp_mp: bool,
    #[serde(default)]
    job: bool,
    drops: bool,
    #[serde(default)]
    drop_filter: DropFilter,
    session_totals: bool,
    #[serde(default)]
    theme: Theme,
    #[serde(default = "normal_scale")]
    scale: u16,
    #[serde(default = "legacy_duration")]
    drop_seconds: u8,
    #[serde(default)]
    keep_drops: bool,
}

impl Settings {
    pub(crate) fn retain_characters(&mut self, permitted: &std::collections::HashSet<i64>) {
        self.characters.retain(|id| permitted.contains(id));
    }
}

#[derive(Deserialize)]
pub struct Save {
    revision: u32,
    settings: Settings,
}
#[derive(Deserialize)]
pub struct Version {
    revision: u32,
}

fn missing() -> ApiError {
    ApiError(StatusCode::NOT_FOUND, "Overlay unavailable.")
}
fn conflict() -> ApiError {
    ApiError(
        StatusCode::CONFLICT,
        "The overlay has changed. Reload before editing.",
    )
}
fn decode(raw: &str) -> Result<Settings> {
    serde_json::from_str(raw).map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Overlay settings unavailable.",
        )
    })
}

pub(crate) fn remove_characters(db: &Connection, owner: i64, deleted: &HashSet<i64>) -> Result<()> {
    let raw: Option<String> = db.query_row(
        "SELECT settings FROM stream_overlays WHERE owner=?1",
        [owner],
        |row| row.get(0),
    ).optional()?;
    if let Some(raw) = raw {
        let mut settings = decode(&raw)?;
        let count = settings.characters.len();
        settings.characters.retain(|id| !deleted.contains(id));
        if settings.characters.len() != count {
            db.execute(
                "UPDATE stream_overlays SET settings=?2,revision=revision+1,
                 panel_digest=CASE WHEN ?3 THEN NULL ELSE panel_digest END,
                 drops_digest=CASE WHEN ?3 THEN NULL ELSE drops_digest END WHERE owner=?1",
                params![owner,json!(settings).to_string(),settings.characters.is_empty()],
            )?;
        }
    }
    Ok(())
}

fn initial_settings() -> Settings {
    Settings {
        panels: true,
        hide_names: true,
        level_xp: true,
        scale: normal_scale(),
        drop_seconds: 8,
        ..Settings::default()
    }
}

pub async fn manage(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let owner = auth::user(&app, &headers).await?.id;
    app.db(move |db| {
        let tx = db.transaction()?;
        management_snapshot(&tx, owner).map(Json)
    }).await
}

fn source_version(digest: &str) -> String {
    auth::digest(&format!("overlay-source:{digest}"))
}

pub(crate) fn management_snapshot(db: &Connection, owner: i64) -> Result<Value> {
    let mut query = db.prepare(
        "SELECT id,name,server FROM sroster_character WHERE owner_id=?1 ORDER BY server,name",
    )?;
    let characters = query
        .query_map([owner], |row| {
            Ok(json!({
                "id": row.get::<_, i64>(0)?,
                "name": row.get::<_, String>(1)?,
                "server": row.get::<_, String>(2)?,
            }))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let saved: Option<(u32, String, Option<String>, i64)> = db
        .query_row(
            "SELECT revision,settings,panel_digest,session_at FROM stream_overlays WHERE owner=?1",
            [owner],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()?;
    let (revision, settings, version, session) = match saved {
        Some((revision, raw, digest, start)) => (
            revision,
            decode(&raw)?,
            digest.as_deref().map(source_version),
            Some(start),
        ),
        None => (0, initial_settings(), None, None),
    };
    Ok(json!({
        "settings": settings,
        "revision": revision,
        "active": version.is_some(),
        "source_version": version,
        "session_at": session,
        "characters": characters,
    }))
}

pub async fn save(
    State(app): State<App>,
    headers: HeaderMap,
    Json(edit): Json<Save>,
) -> Result<Json<Value>> {
    let owner = auth::writer(&app, &headers).await?.id;
    if !matches!(edit.settings.scale, 75 | 100 | 125 | 150)
        || !matches!(edit.settings.drop_seconds, 5 | 8 | 12 | 15 | 20)
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Invalid overlay scale or duration.",
        ));
    }
    let ids = &edit.settings.characters;
    if ids.len() > 64
        || ids.iter().any(|id| *id <= 0)
        || ids.iter().collect::<HashSet<_>>().len() != ids.len()
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Invalid overlay character selection.",
        ));
    }
    let saved = app.db(move |db|{
        let tx=db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let old:Option<(u32,String)>=tx.query_row("SELECT revision,settings FROM stream_overlays WHERE owner=?1",[owner],|r|Ok((r.get(0)?,r.get(1)?))).optional()?;
        if old.as_ref().map_or(0,|(rev,_)|*rev)!=edit.revision{return Err(conflict());}
        for char_id in &edit.settings.characters {
            tx.query_row("SELECT 1 FROM sroster_character WHERE id=?1 AND owner_id=?2",params![char_id,owner],|_|Ok(()))?;
        }
        // Changing source boundaries invalidates previously issued bearer capabilities.
        let revoke=match &old{Some((_,raw))=>decode(raw)?.split!=edit.settings.split,None=>false} || edit.settings.characters.is_empty();
        let revision=edit.revision.checked_add(1).ok_or_else(conflict)?;
        tx.execute("INSERT INTO stream_overlays(owner,revision,settings,session_at,session_event) VALUES(?1,?2,?3,unixepoch(),(SELECT coalesce(max(id),0) FROM character_events))
            ON CONFLICT(owner) DO UPDATE SET settings=excluded.settings,revision=excluded.revision,
            panel_digest=CASE WHEN ?4 THEN NULL ELSE panel_digest END,drops_digest=CASE WHEN ?4 THEN NULL ELSE drops_digest END",
            params![owner,revision,json!(edit.settings).to_string(),revoke])?;
        if old.is_none() {capture_session_reports(&tx, owner)?;}
        tx.commit()?;Ok(Json(json!({"revision":revision})))
    }).await?;
    let _ = app.view_changes.send(Change::OverlaySettings(owner));
    Ok(saved)
}

pub async fn issue(
    State(app): State<App>,
    headers: HeaderMap,
    Json(version): Json<Version>,
) -> Result<Json<Value>> {
    let owner = auth::writer(&app, &headers).await?.id;
    let origin = app.origin.clone();
    let issued = app.db(move |db|{
        let tx=db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (revision,raw):(u32,String)=tx.query_row("SELECT revision,settings FROM stream_overlays WHERE owner=?1",[owner],|r|Ok((r.get(0)?,r.get(1)?)))?;
        if revision!=version.revision {return Err(conflict());}
        let settings=decode(&raw)?;
        if settings.characters.is_empty(){return Err(ApiError(StatusCode::CONFLICT,"Select an owned character first."));}
        let main=auth::random();
        let digest=auth::digest(&main);
        let drops=settings.split.then(auth::random);
        tx.execute("UPDATE stream_overlays SET revision=revision+1,panel_digest=?2,drops_digest=?3 WHERE owner=?1",
            params![owner,digest,drops.as_deref().map(auth::digest)])?;
        tx.commit()?;
        Ok(Json(json!({
            "revision": revision+1,
            "source_version": source_version(&digest),
            "panel": format!("{origin}/stream/#{main}"),
            "drops": drops.map(|t|format!("{origin}/stream/#{t}")),
        })))
    }).await?;
    let _ = app.view_changes.send(Change::OverlaySettings(owner));
    Ok(issued)
}

pub async fn revoke(
    State(app): State<App>,
    headers: HeaderMap,
    Json(version): Json<Version>,
) -> Result<StatusCode> {
    let owner = auth::writer(&app, &headers).await?.id;
    app.db(move |db|{
        if db.execute("UPDATE stream_overlays SET panel_digest=NULL,drops_digest=NULL,revision=revision+1 WHERE owner=?1 AND revision=?2",params![owner,version.revision])?==0{return Err(conflict());}
        Ok(())
    }).await?;
    let _ = app.view_changes.send(Change::OverlaySettings(owner));
    Ok(StatusCode::NO_CONTENT)
}

fn capture_session_reports(db: &Connection, owner: i64) -> Result<()> {
    db.execute("DELETE FROM overlay_session_reports WHERE owner=?1", [owner])?;
    db.execute("INSERT INTO overlay_session_reports(owner,character,report_at)
        SELECT owner_id,id,reported_at FROM sroster_character WHERE owner_id=?1", [owner])?;
    Ok(())
}

pub async fn reset(
    State(app): State<App>,
    headers: HeaderMap,
    Json(version): Json<Version>,
) -> Result<StatusCode> {
    let owner = auth::writer(&app, &headers).await?.id;
    app.db(move |db|{
        let tx=db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if tx.execute("UPDATE stream_overlays SET session_at=unixepoch(),session_event=(SELECT coalesce(max(id),0) FROM character_events),revision=revision+1 WHERE owner=?1 AND revision=?2",params![owner,version.revision])?==0{return Err(conflict());}
        capture_session_reports(&tx, owner)?;
        tx.commit()?;
        Ok(())
    }).await?;
    let _ = app.view_changes.send(Change::OverlaySettings(owner));
    Ok(StatusCode::NO_CONTENT)
}

const LEVEL_AND_XP: &[&str] = &["level", "xp", "max_xp"];
const HP_AND_MP: &[&str] = &["hp", "hp_max", "mp", "mp_max"];
const JOB_PROGRESS: &[&str] = &["job_level", "job_xp", "job_max_xp"];

pub(crate) fn panel_measurements_changed(previous: Option<&Map<String, Value>>, current: &Map<String, Value>) -> bool {
    [LEVEL_AND_XP, HP_AND_MP, JOB_PROGRESS, &["job_type", "job_name", "kill_count"]].into_iter().flatten().any(|field| {
        previous.and_then(|values| values.get(*field)) != current.get(*field)
    })
}

fn apply_live_panel_values(report: &mut Map<String, Value>, live: &Map<String, Value>) {
    let changed = |field| live.get(field).is_some_and(|value| Some(value) != report.get(field));
    let new_level = changed("level");
    let new_job_type = changed("job_type");
    let new_job = new_job_type || changed("job_level") || changed("job_name");
    if let Some(name) = live.get("job_name") {
        report.insert("job_name".into(), name.clone());
    } else if new_job_type || live.get("job_level").is_some_and(Value::is_null) {
        report.remove("job_name");
    }
    for (fields, context_changed) in [(&["xp", "max_xp"][..], new_level), (&["job_xp", "job_max_xp"][..], new_job)] {
        if context_changed || fields.iter().any(|field| live.contains_key(*field)) {
            for field in fields {
                report.insert((*field).into(), live.get(*field).cloned().unwrap_or(Value::Null));
            }
        }
    }
    for field in HP_AND_MP.iter().copied().chain(["level", "job_level"]) {
        if let Some(value) = live.get(field) {
            report.insert(field.into(), value.clone());
        }
    }
}

fn panel(settings: &Settings, display: &str, stats: &Value) -> Value {
    let mut panel = json!({"name":display});
    for (enabled, fields) in [
        (settings.level_xp, LEVEL_AND_XP),
        (settings.hp_mp, HP_AND_MP),
        (settings.job, JOB_PROGRESS),
    ] {
        if enabled {
            for field in fields {
                if stats[*field].is_number() {
                    panel[*field] = stats[*field].clone();
                }
            }
        }
    }
    if settings.job && !settings.hide_names && stats["job_name"].is_string() {
        panel["job_name"] = stats["job_name"].clone();
    }
    panel
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Preview,
    PanelSource,
    DropSource,
}

impl View {
    fn shows_live_panels(self, settings: &Settings) -> bool {
        self != View::DropSource && settings.panels
            && (settings.level_xp || settings.hp_mp || settings.job || settings.session_totals)
    }
}

fn data(
    db: &Connection,
    owner: i64,
    settings: &Settings,
    view: View,
    (started, after_event): (i64, i64),
    art: Option<&art::Art>,
    measurements: &Measurements,
) -> Result<(Value, Option<Instant>)> {
    let mut panels = Vec::new();
    let mut drops = Vec::new();
    let mut panel_expiry: Option<Instant> = None;
    let preview = view == View::Preview;
    let with_drops = settings.drops && (view != View::PanelSource || !settings.split);
    let cutoff = chrono::Utc::now().timestamp() - i64::from(settings.drop_seconds);
    let since = if settings.keep_drops || preview {
        started
    } else {
        started.max(cutoff + 1)
    };
    for (ordinal, id) in settings.characters.iter().enumerate() {
        let row: Option<(String, String, Option<i64>, String, i64, Option<i64>)> = db
            .query_row(
                "SELECT c.name,c.latest,c.account_id,c.server,c.reported_at,r.report_at
                 FROM sroster_character c LEFT JOIN overlay_session_reports r ON r.owner=c.owner_id AND r.character=c.id
                 WHERE c.owner_id=?1 AND c.id=?2",
                params![owner, id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
            )
            .optional()?;
        let Some((name, raw, account, server, report_at, session_report)) = row else {
            continue;
        };
        let display = if settings.hide_names {
            format!("Character {}", ordinal + 1)
        } else {
            name
        };
        if view != View::DropSource && settings.panels {
            let mut stats: Value = serde_json::from_str(&raw).map_err(|_| missing())?;
            let (mut live_xp, mut live_kills) = (None, None);
            let progress_start = session_report.map_or(started, |at| at.saturating_add(1));
            if view.shows_live_panels(settings)
                && let Some(live) = measurements.current_values(db, *id)?
            {
                let values = Value::Object(live.values);
                if settings.session_totals && report_at >= progress_start && live.observed_at.is_some_and(|at| at > report_at) {
                    (live_xp, live_kills) = crate::progress::live_combat_gains(report_at, &stats, &values);
                }
                if let (Some(report), Some(values)) = (stats.as_object_mut(), values.as_object()) {
                    apply_live_panel_values(report, values);
                }
                panel_expiry = panel_expiry.into_iter().chain([live.expires]).min();
            }
            let mut panel = panel(settings, &display, &stats);
            if settings.hide_names {
                panel["alias_number"] = json!(ordinal + 1);
            }
            if settings.session_totals {
                // Wallet changes and their storage adjustments use the same interval boundary.
                let (deaths, items, gold, storage): (i64, i64, Option<i64>, i64) = db.query_row(
                    &format!("SELECT count(*) FILTER (WHERE kind='death'),
                            count(*) FILTER (WHERE kind IN ('drop','rare_drop')),
                            sum(amount-previous) FILTER (WHERE kind='gold'),
                            coalesce(sum({}),0)
                     FROM character_events WHERE character=?1 AND account IS ?2 AND id>?4
                       AND (wallet_since>=?5 OR (wallet_since IS NULL AND at>=?3))", crate::gold::STORAGE_ADJUSTMENT),
                    params![id, account, started, after_event, progress_start],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )?;
                let (xp,kills):(Option<f64>,Option<i64>)=db.query_row(
                    "SELECT sum(xp_gain),sum(kills) FROM progress_intervals WHERE character=?1 AND account IS ?2 AND since>=?3",
                    params![id,account,progress_start],|r|Ok((r.get(0)?,r.get(1)?)))?;
                let xp = live_xp.map(|delta| xp.unwrap_or(0.0) + delta).or(xp);
                let kills = live_kills.and_then(|delta| kills.unwrap_or(0).checked_add(delta)).or(kills);
                panel["session"] = json!({
                    "deaths":deaths,"drops":items,"xp_change":xp,"kills":kills,
                    "carried_gold_change":gold,
                    "adjusted_gold_change":gold.and_then(|change| change.checked_add(storage)),
                });
            }
            panels.push(panel);
        }
        if with_drops {
            let include_unclassified = settings.drop_filter.includes(false, false);
            let include_blue = settings.drop_filter.includes(false, true);
            let mut q = db.prepare(&format!(
                "SELECT id,at,rare,label,blue_options,amount,blue_attributes,stat_rolls,stat_values,seal_grade FROM (
                    SELECT e.id,e.at,e.label,e.amount,
                        {DROP_EVENT_KIND}='rare_drop' AS rare,
                        json_extract(d.facts,'$.blue_options') AS blue_options,
                        json_extract(d.facts,'$.blue_attributes') AS blue_attributes,
                        json_extract(d.facts,'$.stat_rolls') AS stat_rolls,
                        json_extract(d.facts,'$.stat_values') AS stat_values,
                        CASE WHEN json_type(d.facts,'$.rare')='true' AND json_type(d.facts,'$.seal_grade')='text'
                            THEN json_extract(d.facts,'$.seal_grade') END AS seal_grade
                    FROM character_events e LEFT JOIN drop_items d ON d.event=e.id
                    WHERE e.character=?1 AND e.account IS ?2 AND e.at>=?3
                      AND e.id>?4 AND e.kind IN ('drop','rare_drop')
                ) WHERE ?5 OR rare OR (?6 AND blue_options>0) ORDER BY at DESC,id DESC LIMIT 8"
            ))?;
            for row in q.query_map(params![id, account, since, after_event, include_unclassified, include_blue], |r| {
                let at: i64 = r.get(1)?;
                let item: Option<String> = r.get(3)?;
                let mut card = json!({"name":display,"at":at,"rare":r.get::<_,bool>(2)?,"item":item});
                if settings.hide_names {
                    card["alias_number"] = json!(ordinal + 1);
                }
                if let Some(grade) = r.get::<_, Option<String>>(9)?.filter(|grade| crate::telemetry::label(grade, 48)) {
                    card["seal_grade"] = json!(grade.trim());
                }
                if let Some(count) = r.get::<_, Option<u8>>(4)? {
                    card["blue_options"] = json!(count);
                }
                if let Some(raw) = r.get::<_, Option<String>>(6)?
                    && let Ok(attributes) = serde_json::from_str::<Vec<crate::items::BlueAttribute>>(&raw) {
                    card["attributes"] = json!(attributes.iter().map(|attribute| &attribute.label).collect::<Vec<_>>());
                }
                if let Some(raw) = r.get::<_, Option<String>>(7)?
                    && let Ok(rolls) = serde_json::from_str::<crate::items::EquipmentRolls>(&raw)
                    && !rolls.is_empty() {
                    if let Some(raw) = r.get::<_, Option<String>>(8)?
                        && let Ok(values) = serde_json::from_str::<Value>(&raw) {
                        let values = crate::items::instance_stat_values(&values, &rolls);
                        if !values.is_empty() {
                            card["stat_values"] = json!(values);
                        }
                    }
                    card["stat_rolls"] = json!(rolls);
                }
                if let Some(art) = art
                    && let Some(model) = r.get::<_, Option<i64>>(5)?.and_then(|n| u32::try_from(n).ok())
                    && let Some(key) = art.key(&server, model, None, item.as_deref(), !preview) {
                    card["icon"] = json!(key);
                }
                Ok((at, r.get::<_, i64>(0)?, card))
            })? {
                drops.push(row?);
            }
        }
    }
    drops.sort_by_key(|(at, id, _)| std::cmp::Reverse((*at, *id)));
    let mut cards = Vec::new();
    let mut next_expiry = None;
    for (i, (at, _, card)) in drops.into_iter().take(8).enumerate() {
        if !(settings.keep_drops || (preview && i == 0)) {
            if at <= cutoff {
                break;
            }
            next_expiry = Some(at + i64::from(settings.drop_seconds));
        }
        cards.push(card);
    }
    Ok((
        json!({"corner":settings.corner,"theme":settings.theme,"scale":settings.scale,"panels":panels,"drops":cards,"drop_expires_at":next_expiry}),
        panel_expiry,
    ))
}

enum Viewer {
    Owner(i64),
    Source(String),
}

fn source(headers: &HeaderMap) -> Result<Viewer> {
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(missing)?;
    Ok(Viewer::Source(source_digest(token)?))
}

fn source_digest(token: &str) -> Result<String> {
    if token.len() == 43 && token.is_ascii() {
        Ok(auth::digest(token))
    } else {
        Err(missing())
    }
}

struct Snapshot {
    owner: i64,
    characters: Vec<i64>,
    show_live_panels: bool,
    panel_expiry: Option<Instant>,
    data: Value,
}

async fn snapshot(app: &App, viewer: Viewer, cards_only: bool) -> Result<Snapshot> {
    let art = app.item_art.clone();
    let measurements = app.live_measurements.clone();
    app.db(move |db| {
        let tx = db.transaction()?;
        project(&tx, viewer, cards_only, art.as_deref(), &measurements)
    })
    .await
}

fn project(
    db: &Connection, viewer: Viewer, cards_only: bool, art: Option<&art::Art>, measurements: &Measurements,
) -> Result<Snapshot> {
    let (owner, mut settings, view, session) = match viewer {
        Viewer::Source(hash) => {
            let (owner, raw, drops_only, started, after_event): (i64, String, bool, i64, i64) = db.query_row(
                "SELECT owner,settings,drops_digest IS ?1,session_at,session_event FROM stream_overlays
                 WHERE panel_digest=?1 OR drops_digest=?1",
                [hash], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )?;
            let view = if drops_only { View::DropSource } else { View::PanelSource };
            (owner, decode(&raw)?, view, (started, after_event))
        }
        Viewer::Owner(owner) => {
            let row: Option<(String, i64, i64)> = db.query_row(
                "SELECT settings,session_at,session_event FROM stream_overlays WHERE owner=?1",
                [owner], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            ).optional()?;
            let (settings, session) = match row {
                Some((raw, started, after_event)) => (decode(&raw)?, (started, after_event)),
                None => (initial_settings(), (0, 0)),
            };
            (owner, settings, View::Preview, session)
        }
    };
    if cards_only {
        settings.panels = false;
    }
    let (mut frame, panel_expiry) = data(db, owner, &settings, view, session, art, measurements)?;
    if !cards_only && view == View::Preview {
        samples::include(db, owner, &settings, &mut frame)?;
        frame["selected_characters"] = json!(&settings.characters);
        frame["live_panels"] = json!(panel_expiry.is_some());
    }
    let show_live_panels = view.shows_live_panels(&settings);
    Ok(Snapshot { owner, characters: settings.characters, show_live_panels, panel_expiry, data: frame })
}

pub(crate) fn preview_snapshot(db: &Connection, app: &App, owner: i64) -> Result<Value> {
    Ok(project(db, Viewer::Owner(owner), false, app.item_art.as_deref(), &app.live_measurements)?.data)
}

pub async fn public(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    Ok(Json(snapshot(&app, source(&headers)?, false).await?.data))
}

pub async fn preview(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let owner = auth::user(&app, &headers).await?.id;
    Ok(Json(snapshot(&app, Viewer::Owner(owner), false).await?.data))
}

async fn icon(app: &App, viewer: Viewer, key: &str) -> Result<Response> {
    let art = app.item_art.as_ref().ok_or_else(missing)?;
    let frame = snapshot(app, viewer, true).await?.data;
    if !frame["drops"].as_array().is_some_and(|drops| drops.iter().any(|card| card["icon"].as_str() == Some(key))) {
        return Err(missing());
    }
    Ok(art::response(art.read(key).await.ok_or_else(missing)?))
}

pub async fn public_icon(State(app): State<App>, Path(key): Path<String>, headers: HeaderMap) -> Result<Response> {
    icon(&app, source(&headers)?, &key).await
}

pub async fn preview_icon(State(app): State<App>, Path(key): Path<String>, headers: HeaderMap) -> Result<Response> {
    let owner = auth::user(&app, &headers).await?.id;
    icon(&app, Viewer::Owner(owner), &key).await
}

#[cfg(test)]
mod tests;
