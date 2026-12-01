import { useEffect, useState } from "react";
import { X } from "lucide-react";
import { Button } from "../components/ui/button";
import { useCopy, useLocale } from "../lib/locale";
import { RequestErrorText } from "../request-error-text";
import { viewerSettingsCopy } from "./settings-copy";
import {
  DEFAULT_VIEWER3D_SETTINGS,
  applyGraphicQualityPreset,
  detectGraphicsBackend,
  updateVideoDetail,
} from "./settings";
import type {
  DetailTier,
  EffectQuality,
  FriendlyEnemyDisplay,
  GraphicQuality,
  PictureQuality,
  ShadowDetail,
  Viewer3dSettings,
} from "./types";

type SettingsTab = "video" | "names" | "viewer";

export function Viewer3dSettingsDialog({
  draft,
  pauseMinutes,
  pauseChoices,
  canSave,
  saving,
  error,
  onChange,
  onChangePause,
  onDefault,
  onCancel,
  onDone,
}: {
  draft: Viewer3dSettings;
  pauseMinutes: number;
  pauseChoices: number[];
  canSave: boolean;
  saving: boolean;
  error?: string;
  onChange: (next: Viewer3dSettings) => void;
  onChangePause: (minutes: number) => void;
  onDefault: () => void;
  onCancel: () => void;
  onDone: () => void;
}) {
  const locale = useLocale();
  const t = useCopy(viewerSettingsCopy);
  const [tab, setTab] = useState<SettingsTab>("video");
  const [graphics, setGraphics] = useState<Awaited<ReturnType<typeof detectGraphicsBackend>>>();
  const gpuLabel = t(graphics?.webgpu === "detected" ? "gpuDetected" : graphics?.webgpu === "missing" ? "gpuMissing" : "gpuUnavailable");

  useEffect(() => {
    let active = true;
    void detectGraphicsBackend().then((support) => {
      if (active) setGraphics(support);
    });
    return () => {
      active = false;
    };
  }, []);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        onCancel();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onCancel]);

  const setToggle = <K extends keyof Viewer3dSettings>(key: K, value: Viewer3dSettings[K]) => {
    onChange({ ...draft, [key]: value });
  };

  return (
    <div
      className="world3d-settings"
      role="dialog"
      aria-label={t("settings")}
      aria-modal="false"
    >
      <div className="world3d-settings-head">
        <h2>{t("settings")}</h2>
        <button
          type="button"
          className="world3d-icon-btn"
          aria-label={t("close")}
          title={t("close")}
          onClick={onCancel}
        >
          <X size={16} />
        </button>
      </div>

      <div className="world3d-settings-tabs" role="tablist" aria-label={t("sections")}>
        {(["video", "names", "viewer"] as const).map((id) => (
          <button
            key={id}
            type="button"
            role="tab"
            aria-selected={tab === id}
            data-selected={tab === id || undefined}
            onClick={() => setTab(id)}
          >
            {t(id)}
          </button>
        ))}
      </div>

      <div className="world3d-settings-body">
        {tab === "video" && (
          <>
            <div className="world3d-settings-group">
              <div className="world3d-settings-heading">{t("graphics")}</div>
              <label className="world3d-setting-row">
                <span>{t("graphicsQuality")}</span>
                <select
                  aria-label={t("graphicsQuality")}
                  value={draft.graphic_quality}
                  onChange={(e) => onChange(applyGraphicQualityPreset(draft, e.target.value as GraphicQuality))}
                >
                  <option value="low">{t("low")}</option>
                  <option value="middle">{t("middle")}</option>
                  <option value="high">{t("high")}</option>
                  <option value="large_scale_battle">{t("largeBattle")}</option>
                  <option value="user_control">{t("userControl")}</option>
                </select>
              </label>
            </div>

            <div className="world3d-settings-group">
              <div className="world3d-settings-heading">{t("details")}</div>
              <label className="world3d-setting-row">
                <span>{t("shadow")}</span>
                <select
                  aria-label={t("shadow")}
                  value={draft.shadow_detail}
                  onChange={(e) => onChange(updateVideoDetail(draft, "shadow_detail", e.target.value as ShadowDetail))}
                >
                  <option value="nothing">{t("nothing")}</option>
                  <option value="circle">{t("circle")}</option>
                  <option value="detail">{t("detail")}</option>
                </select>
              </label>

              <label className="world3d-setting-row">
                <span>{t("backgroundRange")}</span>
                <select
                  aria-label={t("backgroundRange")}
                  value={draft.background_sight_range}
                  onChange={(e) =>
                    onChange(updateVideoDetail(draft, "background_sight_range", Number(e.target.value) as 1 | 2 | 3 | 4 | 5))
                  }
                >
                  {[1, 2, 3, 4, 5].map((n) => (
                    <option key={n} value={n}>{n}</option>
                  ))}
                </select>
              </label>

              <label className="world3d-setting-row">
                <span>{t("characterRange")}</span>
                <select
                  aria-label={t("characterRange")}
                  value={draft.character_sight_range}
                  onChange={(e) =>
                    onChange(updateVideoDetail(draft, "character_sight_range", Number(e.target.value) as 1 | 2 | 3 | 4 | 5))
                  }
                >
                  {[1, 2, 3, 4, 5].map((n) => (
                    <option key={n} value={n}>{n}</option>
                  ))}
                </select>
              </label>

              <label className="world3d-setting-row">
                <span>{t("waterReflection")}</span>
                <select
                  aria-label={t("waterReflection")}
                  value={draft.water_reflection ? "on" : "off"}
                  onChange={(e) => onChange(updateVideoDetail(draft, "water_reflection", e.target.value === "on"))}
                >
                  <option value="off">{t("off")}</option>
                  <option value="on">{t("on")}</option>
                </select>
              </label>

              <label className="world3d-setting-row">
                <span>{t("waterDetail")}</span>
                <select
                  aria-label={t("waterDetail")}
                  value={draft.water_detail}
                  onChange={(e) => onChange(updateVideoDetail(draft, "water_detail", e.target.value as DetailTier))}
                >
                  <option value="low">{t("low")}</option>
                  <option value="middle">{t("middle")}</option>
                  <option value="high">{t("high")}</option>
                </select>
              </label>

              <label className="world3d-setting-row">
                <span>{t("metallic")}</span>
                <select
                  aria-label={t("metallic")}
                  value={draft.metallic_sheen ? "on" : "off"}
                  onChange={(e) => onChange(updateVideoDetail(draft, "metallic_sheen", e.target.value === "on"))}
                >
                  <option value="off">{t("off")}</option>
                  <option value="on">{t("on")}</option>
                </select>
              </label>

              <label className="world3d-setting-row">
                <span>{t("lightEffect")}</span>
                <select
                  aria-label={t("lightEffect")}
                  value={draft.light_effect ? "on" : "off"}
                  onChange={(e) => onChange(updateVideoDetail(draft, "light_effect", e.target.value === "on"))}
                >
                  <option value="off">{t("off")}</option>
                  <option value="on">{t("on")}</option>
                </select>
              </label>

              <label className="world3d-setting-row">
                <span>{t("textureFiltering")}</span>
                <select
                  aria-label={t("textureFiltering")}
                  value={draft.texture_filtering ? "on" : "off"}
                  onChange={(e) => onChange(updateVideoDetail(draft, "texture_filtering", e.target.value === "on"))}
                >
                  <option value="off">{t("off")}</option>
                  <option value="on">{t("on")}</option>
                </select>
              </label>

              <label className="world3d-setting-row">
                <span>{t("textureDetail")}</span>
                <select
                  aria-label={t("textureDetail")}
                  value={draft.texture_detail}
                  onChange={(e) => onChange(updateVideoDetail(draft, "texture_detail", e.target.value as DetailTier))}
                >
                  <option value="low">{t("low")}</option>
                  <option value="middle">{t("middle")}</option>
                  <option value="high">{t("high")}</option>
                </select>
              </label>

              <label className="world3d-setting-row">
                <span>{t("lensFlare")}</span>
                <select
                  aria-label={t("lensFlare")}
                  value={draft.lens_flare ? "on" : "off"}
                  onChange={(e) => onChange(updateVideoDetail(draft, "lens_flare", e.target.value === "on"))}
                >
                  <option value="off">{t("off")}</option>
                  <option value="on">{t("on")}</option>
                </select>
              </label>

              <label className="world3d-setting-row">
                <span>{t("bloom")}</span>
                <select
                  aria-label={t("bloom")}
                  value={draft.bloom_effect ? "on" : "off"}
                  onChange={(e) => onChange(updateVideoDetail(draft, "bloom_effect", e.target.value === "on"))}
                >
                  <option value="off">{t("off")}</option>
                  <option value="on">{t("on")}</option>
                </select>
              </label>

              <label className="world3d-setting-row">
                <span>{t("dynamicAnimation")}</span>
                <select
                  aria-label={t("dynamicAnimation")}
                  value={draft.dynamic_animation ? "on" : "off"}
                  onChange={(e) => onChange(updateVideoDetail(draft, "dynamic_animation", e.target.value === "on"))}
                >
                  <option value="off">{t("off")}</option>
                  <option value="on">{t("on")}</option>
                </select>
              </label>

              <label className="world3d-setting-row">
                <span>{t("effectQuality")}</span>
                <select
                  aria-label={t("effectQuality")}
                  value={draft.effect_quality}
                  onChange={(e) => onChange(updateVideoDetail(draft, "effect_quality", e.target.value as EffectQuality))}
                >
                  <option value="off">{t("noEffects")}</option>
                  <option value="hit">{t("hitEffects")}</option>
                  <option value="all">{t("allEffects")}</option>
                </select>
              </label>

              <label className="world3d-setting-row">
                <span>{t("friendlyEnemy")}</span>
                <select
                  aria-label={t("friendlyEnemy")}
                  value={draft.display_friendly_enemy}
                  onChange={(e) => setToggle("display_friendly_enemy", e.target.value as FriendlyEnemyDisplay)}
                >
                  <option value="dress">{t("friendlyDress")}</option>
                  <option value="general">{t("general")}</option>
                </select>
              </label>
            </div>
          </>
        )}

        {tab === "names" && (
          <div className="world3d-settings-group">
            <div className="world3d-settings-heading">{t("shownNames")}</div>
            {(
              [
                ["show_own_name", "ownName"],
                ["show_other_name", "otherName"],
                ["show_monster_name", "monsterName"],
                ["show_npc_name", "npcName"],
                ["show_guild_name", "guildName"],
              ] as const
            ).map(([key, label]) => (
              <label key={key} className="world3d-setting-row">
                <span>{t(label)}</span>
                <input
                  type="checkbox"
                  aria-label={t(label)}
                  checked={draft[key]}
                  onChange={(e) => setToggle(key, e.target.checked)}
                />
              </label>
            ))}
          </div>
        )}

        {tab === "viewer" && (
          <>
            <div className="world3d-settings-group">
              <div className="world3d-settings-heading">{t("interface")}</div>
              {(
                [
                  ["show_character_hud", "characterHud"],
                  ["show_experience_bar", "experienceBar"],
                  ["show_buffs", "buffs"],
                  ["show_selected_target", "selectedTarget"],
                  ["show_fps", "showFps"],
                ] as const
              ).map(([key, label]) => (
                <label key={key} className="world3d-setting-row">
                  <span>{t(label)}</span>
                  <input
                    type="checkbox"
                    aria-label={t(label)}
                    checked={draft[key]}
                    onChange={(e) => setToggle(key, e.target.checked)}
                  />
                </label>
              ))}
              <label className="world3d-setting-row world3d-setting-row-desc">
                <div>
                  <span>{t("pause")}</span>
                  <small>{t("pauseHelp")}</small>
                </div>
                <select
                  aria-label={t("pause")}
                  value={pauseMinutes}
                  onChange={(e) => onChangePause(Number(e.target.value))}
                >
                  {pauseChoices.map((minutes) => (
                    <option key={minutes} value={minutes}>
                      {t("minutes", { count: minutes.toLocaleString(locale) })}
                    </option>
                  ))}
                </select>
              </label>
            </div>

            <div className="world3d-settings-group">
              <div className="world3d-settings-heading">{t("effects")}</div>
              <label className="world3d-setting-row world3d-setting-row-desc">
                <div>
                  <span>{t("hideBuffs")}</span>
                  <small>{t("hideBuffsHelp")}</small>
                </div>
                <input
                  type="checkbox"
                  aria-label={t("hideBuffs")}
                  checked={draft.hide_buff_effects}
                  onChange={(e) => setToggle("hide_buff_effects", e.target.checked)}
                />
              </label>
              <label className="world3d-setting-row world3d-setting-row-desc">
                <div>
                  <span>{t("hideSkills")}</span>
                  <small>{t("hideSkillsHelp")}</small>
                </div>
                <input
                  type="checkbox"
                  aria-label={t("hideSkills")}
                  checked={draft.hide_skill_effects}
                  onChange={(e) => setToggle("hide_skill_effects", e.target.checked)}
                />
              </label>
              <label className="world3d-setting-row world3d-setting-row-desc">
                <div>
                  <span>{t("hideWeapons")}</span>
                  <small>{t("hideWeaponsHelp")}</small>
                </div>
                <input
                  type="checkbox"
                  aria-label={t("hideWeapons")}
                  checked={draft.hide_weapon_effects}
                  onChange={(e) => setToggle("hide_weapon_effects", e.target.checked)}
                />
              </label>
            </div>

            <div className="world3d-settings-group">
              <div className="world3d-settings-heading">{t("picture")}</div>
              <label className="world3d-setting-row">
                <span>{t("quality")}</span>
                <select
                  aria-label={t("quality")}
                  value={draft.picture_quality}
                  onChange={(e) => setToggle("picture_quality", e.target.value as PictureQuality)}
                >
                  <option value="automatic">{t("automatic")}</option>
                  <option value="low">{t("low")}</option>
                  <option value="medium">{t("medium")}</option>
                  <option value="high">{t("high")}</option>
                </select>
              </label>
            </div>

            <div className="world3d-settings-group">
              <div className="world3d-settings-heading">{t("imageQuality")}</div>
              <label className="world3d-setting-row world3d-setting-row-desc">
                <div>
                  <span>{t("smooth")}</span>
                  <small>{t("smoothHelp")}</small>
                </div>
                <input
                  type="checkbox"
                  aria-label={t("smooth")}
                  checked={draft.smooth_edges_and_sharpen}
                  onChange={(e) => setToggle("smooth_edges_and_sharpen", e.target.checked)}
                />
              </label>
              <label className="world3d-setting-row world3d-setting-row-desc">
                <div>
                  <span>{t("groundTextures")}</span>
                  <small>{t("groundTexturesHelp")}</small>
                </div>
                <input
                  type="checkbox"
                  aria-label={t("groundTextures")}
                  checked={draft.sharper_ground_textures}
                  onChange={(e) => setToggle("sharper_ground_textures", e.target.checked)}
                />
              </label>
              <label className="world3d-setting-row world3d-setting-row-desc">
                <div>
                  <span>{t("glow")}</span>
                  <small>{t("glowHelp")}</small>
                </div>
                <input
                  type="checkbox"
                  aria-label={t("glow")}
                  checked={draft.softer_glow}
                  onChange={(e) => setToggle("softer_glow", e.target.checked)}
                />
              </label>
            </div>

            <div className="world3d-settings-group">
              <div className="world3d-settings-heading">{t("worldCamera")}</div>
              <label className="world3d-setting-row world3d-setting-row-desc">
                <div>
                  <span>{t("mist")}</span>
                  <small>{t("mistHelp")}</small>
                </div>
                <input
                  type="checkbox"
                  aria-label={t("mist")}
                  checked={draft.mist_in_valleys}
                  onChange={(e) => setToggle("mist_in_valleys", e.target.checked)}
                />
              </label>
              <label className="world3d-setting-row world3d-setting-row-desc">
                <div>
                  <span>{t("clockLight")}</span>
                  <small>{t("clockLightHelp")}</small>
                </div>
                <input
                  type="checkbox"
                  aria-label={t("clockLight")}
                  checked={draft.light_follows_clock}
                  onChange={(e) => setToggle("light_follows_clock", e.target.checked)}
                />
              </label>
              <label className="world3d-setting-row world3d-setting-row-desc">
                <div>
                  <span>{t("camera")}</span>
                  <small>{t("cameraHelp")}</small>
                </div>
                <input
                  type="checkbox"
                  aria-label={t("camera")}
                  checked={draft.steadier_camera}
                  onChange={(e) => setToggle("steadier_camera", e.target.checked)}
                />
              </label>
            </div>

            <div className="world3d-settings-group">
              <div className="world3d-settings-heading">{t("lighting")}</div>
              <label className="world3d-setting-row world3d-setting-row-desc">
                <div>
                  <span>{t("characterLight")}</span>
                  <small>{t("characterLightHelp")}</small>
                </div>
                <input
                  type="checkbox"
                  aria-label={t("characterLight")}
                  checked={draft.finer_character_lighting}
                  onChange={(e) => setToggle("finer_character_lighting", e.target.checked)}
                />
              </label>
            </div>
          </>
        )}

        <p className="world3d-backend-note">{graphics ? <>
          {t(graphics.webgl2 ? "webgl" : "software")} · {!graphics.webgl2 && <>{t("noWebgl")} · </>}{gpuLabel}
        </> : t("detecting")}</p>
        {error && <p role="alert"><RequestErrorText error={error} /></p>}
      </div>

      <div className="world3d-settings-foot">
        <Button
          type="button"
          variant="ghost"
          size="sm"
          onClick={() => {
            onChange({
              ...DEFAULT_VIEWER3D_SETTINGS,
              remember_open_consent: draft.remember_open_consent,
              dismissed_tips: draft.dismissed_tips,
            });
            onChangePause(15);
            onDefault();
          }}
        >
          {t("reset")}
        </Button>
        <div className="actions">
          <Button type="button" variant="outline" size="sm" onClick={onCancel}>
            {t("cancel")}
          </Button>
          <Button type="button" size="sm" disabled={saving || !canSave} onClick={onDone}>
            {t(saving ? "saving" : "done")}
          </Button>
        </div>
      </div>
    </div>
  );
}
