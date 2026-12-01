//! Durable per-player 3D viewer settings (Video, Names, Viewer tabs and first-open consent).

use crate::{
    auth,
    db::{ApiError, App, Result},
};
use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const IDLE_CHOICES: &[u8] = &[5, 15, 30, 60];
const DEFAULT_IDLE_MINUTES: u8 = 15;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GraphicQuality {
    Low,
    Middle,
    High,
    LargeScaleBattle,
    UserControl,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShadowDetail {
    Nothing,
    Circle,
    Detail,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DetailTier {
    Low,
    Middle,
    High,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectQuality {
    Off,
    Hit,
    All,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FriendlyEnemyDisplay {
    Dress,
    General,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PictureQuality {
    Automatic,
    Low,
    Medium,
    High,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DismissedTips {
    pub controls: bool,
    pub appearance: bool,
}

impl Default for DismissedTips {
    fn default() -> Self {
        Self {
            controls: false,
            appearance: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Viewer3dSettings {
    // Video -> Graphics & Details (15 controls)
    pub graphic_quality: GraphicQuality,
    pub shadow_detail: ShadowDetail,
    pub background_sight_range: u8,
    pub character_sight_range: u8,
    pub water_reflection: bool,
    pub water_detail: DetailTier,
    pub metallic_sheen: bool,
    pub light_effect: bool,
    pub texture_filtering: bool,
    pub texture_detail: DetailTier,
    pub lens_flare: bool,
    pub bloom_effect: bool,
    pub dynamic_animation: bool,
    pub effect_quality: EffectQuality,
    pub display_friendly_enemy: FriendlyEnemyDisplay,
    // Names (5 controls)
    pub show_own_name: bool,
    pub show_other_name: bool,
    pub show_monster_name: bool,
    pub show_npc_name: bool,
    pub show_guild_name: bool,
    // Viewer -> Interface (5 toggles; pause_minutes lives in map_idle_preferences)
    pub show_character_hud: bool,
    pub show_experience_bar: bool,
    pub show_buffs: bool,
    pub show_selected_target: bool,
    pub show_fps: bool,
    // Viewer -> Effects (3 toggles)
    pub hide_buff_effects: bool,
    pub hide_skill_effects: bool,
    pub hide_weapon_effects: bool,
    // Viewer -> Picture & Image quality (4 controls)
    pub picture_quality: PictureQuality,
    pub smooth_edges_and_sharpen: bool,
    pub sharper_ground_textures: bool,
    pub softer_glow: bool,
    // Viewer -> World and camera (3 toggles)
    pub mist_in_valleys: bool,
    pub light_follows_clock: bool,
    pub steadier_camera: bool,
    // Viewer -> Light and shadows (1 toggle)
    pub finer_character_lighting: bool,
    // First-open consent & helper banners
    pub remember_open_consent: bool,
    pub dismissed_tips: DismissedTips,
}

impl Default for Viewer3dSettings {
    fn default() -> Self {
        Self {
            graphic_quality: GraphicQuality::Middle,
            shadow_detail: ShadowDetail::Nothing,
            background_sight_range: 3,
            character_sight_range: 3,
            water_reflection: false,
            water_detail: DetailTier::Middle,
            metallic_sheen: true,
            light_effect: true,
            texture_filtering: true,
            texture_detail: DetailTier::High,
            lens_flare: true,
            bloom_effect: false,
            dynamic_animation: true,
            effect_quality: EffectQuality::All,
            display_friendly_enemy: FriendlyEnemyDisplay::Dress,
            show_own_name: true,
            show_other_name: true,
            show_monster_name: true,
            show_npc_name: true,
            show_guild_name: true,
            show_character_hud: true,
            show_experience_bar: true,
            show_buffs: true,
            show_selected_target: true,
            show_fps: false,
            hide_buff_effects: false,
            hide_skill_effects: false,
            hide_weapon_effects: false,
            picture_quality: PictureQuality::Automatic,
            smooth_edges_and_sharpen: false,
            sharper_ground_textures: false,
            softer_glow: false,
            mist_in_valleys: false,
            light_follows_clock: false,
            steadier_camera: false,
            finer_character_lighting: false,
            remember_open_consent: false,
            dismissed_tips: DismissedTips::default(),
        }
    }
}

impl Viewer3dSettings {
    fn valid(&self) -> bool {
        (1..=5).contains(&self.background_sight_range)
            && (1..=5).contains(&self.character_sight_range)
    }
}

pub(crate) fn load(db: &Connection, player: i64) -> Result<(i64, Viewer3dSettings, u8)> {
    let stored: Option<(i64, String)> = db
        .query_row(
            "SELECT revision,settings FROM viewer3d_preferences WHERE player=?1",
            [player],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let (revision, settings) = match stored {
        Some((revision, raw)) => {
            let parsed = serde_json::from_str::<Viewer3dSettings>(&raw).unwrap_or_default();
            (revision, parsed)
        }
        None => (0, Viewer3dSettings::default()),
    };
    let minutes = db
        .query_row(
            "SELECT minutes FROM map_idle_preferences WHERE player=?1",
            [player],
            |row| row.get::<_, u8>(0),
        )
        .optional()?
        .unwrap_or(DEFAULT_IDLE_MINUTES);
    Ok((revision, settings, minutes))
}

fn response(revision: i64, settings: &Viewer3dSettings, minutes: u8) -> Value {
    json!({
        "revision": revision,
        "settings": settings,
        "defaults": Viewer3dSettings::default(),
        "idle": {
            "minutes": minutes,
            "choices": IDLE_CHOICES,
        }
    })
}

pub async fn get(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>> {
    let user = auth::user(&app, &headers).await?;
    app.db(move |db| {
        let (revision, settings, minutes) = load(db, user.id)?;
        Ok(Json(response(revision, &settings, minutes)))
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateRequest {
    revision: i64,
    settings: Viewer3dSettings,
    #[serde(default)]
    pause_minutes: Option<u8>,
}

pub async fn save(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<UpdateRequest>,
) -> Result<Json<Value>> {
    let user = auth::writer(&app, &headers).await?;
    if input.revision < 0 || !input.settings.valid() {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Invalid 3D viewer settings.",
        ));
    }
    if let Some(minutes) = input.pause_minutes
        && !IDLE_CHOICES.contains(&minutes)
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Choose 5, 15, 30 or 60 minutes.",
        ));
    }
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (current_revision, _, mut minutes) = load(&tx, user.id)?;
        if input.revision != current_revision {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "3D viewer settings changed in another session.",
            ));
        }
        let next_revision = current_revision + 1;
        let encoded = serde_json::to_string(&input.settings).map_err(|_| {
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Could not save 3D settings.",
            )
        })?;
        tx.execute(
            "INSERT INTO viewer3d_preferences(player,revision,settings) VALUES(?1,?2,?3)
             ON CONFLICT(player) DO UPDATE SET revision=excluded.revision,settings=excluded.settings",
            params![user.id, next_revision, encoded],
        )?;
        if let Some(next_minutes) = input.pause_minutes {
            tx.execute(
                "INSERT INTO map_idle_preferences(player,minutes) VALUES(?1,?2)
                 ON CONFLICT(player) DO UPDATE SET minutes=excluded.minutes",
                params![user.id, next_minutes],
            )?;
            minutes = next_minutes;
        }
        tx.commit()?;
        Ok(Json(response(next_revision, &input.settings, minutes)))
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResetRequest {
    revision: i64,
    #[serde(default)]
    reset_consent: bool,
}

pub async fn reset(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<ResetRequest>,
) -> Result<Json<Value>> {
    let user = auth::writer(&app, &headers).await?;
    if input.revision < 0 {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Invalid 3D settings revision.",
        ));
    }
    app.db(move |db| {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (current_revision, current_settings, _) = load(&tx, user.id)?;
        if input.revision != current_revision {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "3D viewer settings changed in another session.",
            ));
        }
        let mut defaults = Viewer3dSettings::default();
        if input.reset_consent {
            tx.execute("DELETE FROM viewer3d_scene_consents WHERE player=?1", [user.id])?;
        } else {
            defaults.remember_open_consent = current_settings.remember_open_consent;
            defaults.dismissed_tips = current_settings.dismissed_tips;
        }
        let next_revision = current_revision + 1;
        let encoded = serde_json::to_string(&defaults).map_err(|_| {
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Could not reset 3D settings.",
            )
        })?;
        tx.execute(
            "INSERT INTO viewer3d_preferences(player,revision,settings) VALUES(?1,?2,?3)
             ON CONFLICT(player) DO UPDATE SET revision=excluded.revision,settings=excluded.settings",
            params![user.id, next_revision, encoded],
        )?;
        tx.execute(
            "INSERT INTO map_idle_preferences(player,minutes) VALUES(?1,?2)
             ON CONFLICT(player) DO UPDATE SET minutes=excluded.minutes",
            params![user.id, DEFAULT_IDLE_MINUTES],
        )?;
        tx.commit()?;
        Ok(Json(response(next_revision, &defaults, DEFAULT_IDLE_MINUTES)))
    })
    .await
}
