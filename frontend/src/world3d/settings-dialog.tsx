import { useEffect, useState } from "react";
import { X } from "lucide-react";
import { Button } from "../components/ui/button";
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
  const [tab, setTab] = useState<SettingsTab>("video");
  const [backendLabel, setBackendLabel] = useState("Drawn with WebGL2");

  useEffect(() => {
    let active = true;
    void detectGraphicsBackend().then((label) => {
      if (active) setBackendLabel(label);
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
      aria-label="Settings"
      aria-modal="false"
    >
      <div className="world3d-settings-head">
        <h2>Settings</h2>
        <button
          type="button"
          className="world3d-icon-btn"
          aria-label="Close"
          title="Close"
          onClick={onCancel}
        >
          <X size={16} />
        </button>
      </div>

      <div className="world3d-settings-tabs" role="tablist" aria-label="3D settings sections">
        {(
          [
            ["video", "Video"],
            ["names", "Names"],
            ["viewer", "Viewer"],
          ] as const
        ).map(([id, label]) => (
          <button
            key={id}
            type="button"
            role="tab"
            aria-selected={tab === id}
            data-selected={tab === id || undefined}
            onClick={() => setTab(id)}
          >
            {label}
          </button>
        ))}
      </div>

      <div className="world3d-settings-body">
        {tab === "video" && (
          <>
            <div className="world3d-settings-group">
              <div className="world3d-settings-heading">Graphics</div>
              <label className="world3d-setting-row">
                <span>Graphic Quality</span>
                <select
                  aria-label="Graphic Quality"
                  value={draft.graphic_quality}
                  onChange={(e) => onChange(applyGraphicQualityPreset(draft, e.target.value as GraphicQuality))}
                >
                  <option value="low">Low</option>
                  <option value="middle">Middle</option>
                  <option value="high">High</option>
                  <option value="large_scale_battle">Large scale battle</option>
                  <option value="user_control">User control</option>
                </select>
              </label>
            </div>

            <div className="world3d-settings-group">
              <div className="world3d-settings-heading">Details</div>
              <label className="world3d-setting-row">
                <span>Shadow Detail</span>
                <select
                  aria-label="Shadow Detail"
                  value={draft.shadow_detail}
                  onChange={(e) => onChange(updateVideoDetail(draft, "shadow_detail", e.target.value as ShadowDetail))}
                >
                  <option value="nothing">Nothing</option>
                  <option value="circle">Circle</option>
                  <option value="detail">Detail</option>
                </select>
              </label>

              <label className="world3d-setting-row">
                <span>Background Sight Range</span>
                <select
                  aria-label="Background Sight Range"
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
                <span>Character Sight Range</span>
                <select
                  aria-label="Character Sight Range"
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
                <span>Water Reflection</span>
                <select
                  aria-label="Water Reflection"
                  value={draft.water_reflection ? "on" : "off"}
                  onChange={(e) => onChange(updateVideoDetail(draft, "water_reflection", e.target.value === "on"))}
                >
                  <option value="off">Off</option>
                  <option value="on">On</option>
                </select>
              </label>

              <label className="world3d-setting-row">
                <span>Water Detail</span>
                <select
                  aria-label="Water Detail"
                  value={draft.water_detail}
                  onChange={(e) => onChange(updateVideoDetail(draft, "water_detail", e.target.value as DetailTier))}
                >
                  <option value="low">Low</option>
                  <option value="middle">Middle</option>
                  <option value="high">High</option>
                </select>
              </label>

              <label className="world3d-setting-row">
                <span>Metallic Sheen</span>
                <select
                  aria-label="Metallic Sheen"
                  value={draft.metallic_sheen ? "on" : "off"}
                  onChange={(e) => onChange(updateVideoDetail(draft, "metallic_sheen", e.target.value === "on"))}
                >
                  <option value="off">Off</option>
                  <option value="on">On</option>
                </select>
              </label>

              <label className="world3d-setting-row">
                <span>Light Effect</span>
                <select
                  aria-label="Light Effect"
                  value={draft.light_effect ? "on" : "off"}
                  onChange={(e) => onChange(updateVideoDetail(draft, "light_effect", e.target.value === "on"))}
                >
                  <option value="off">Off</option>
                  <option value="on">On</option>
                </select>
              </label>

              <label className="world3d-setting-row">
                <span>Texture Filtering</span>
                <select
                  aria-label="Texture Filtering"
                  value={draft.texture_filtering ? "on" : "off"}
                  onChange={(e) => onChange(updateVideoDetail(draft, "texture_filtering", e.target.value === "on"))}
                >
                  <option value="off">Off</option>
                  <option value="on">On</option>
                </select>
              </label>

              <label className="world3d-setting-row">
                <span>Texture Detail</span>
                <select
                  aria-label="Texture Detail"
                  value={draft.texture_detail}
                  onChange={(e) => onChange(updateVideoDetail(draft, "texture_detail", e.target.value as DetailTier))}
                >
                  <option value="low">Low</option>
                  <option value="middle">Middle</option>
                  <option value="high">High</option>
                </select>
              </label>

              <label className="world3d-setting-row">
                <span>Lens Flare</span>
                <select
                  aria-label="Lens Flare"
                  value={draft.lens_flare ? "on" : "off"}
                  onChange={(e) => onChange(updateVideoDetail(draft, "lens_flare", e.target.value === "on"))}
                >
                  <option value="off">Off</option>
                  <option value="on">On</option>
                </select>
              </label>

              <label className="world3d-setting-row">
                <span>Bloom Effect</span>
                <select
                  aria-label="Bloom Effect"
                  value={draft.bloom_effect ? "on" : "off"}
                  onChange={(e) => onChange(updateVideoDetail(draft, "bloom_effect", e.target.value === "on"))}
                >
                  <option value="off">Off</option>
                  <option value="on">On</option>
                </select>
              </label>

              <label className="world3d-setting-row">
                <span>Dynamic Animation</span>
                <select
                  aria-label="Dynamic Animation"
                  value={draft.dynamic_animation ? "on" : "off"}
                  onChange={(e) => onChange(updateVideoDetail(draft, "dynamic_animation", e.target.value === "on"))}
                >
                  <option value="off">Off</option>
                  <option value="on">On</option>
                </select>
              </label>

              <label className="world3d-setting-row">
                <span>Effect Quality</span>
                <select
                  aria-label="Effect Quality"
                  value={draft.effect_quality}
                  onChange={(e) => onChange(updateVideoDetail(draft, "effect_quality", e.target.value as EffectQuality))}
                >
                  <option value="off">Turn Off All Effects</option>
                  <option value="hit">See Hit Effects</option>
                  <option value="all">See All Effects</option>
                </select>
              </label>

              <label className="world3d-setting-row">
                <span>Display Friendly/Enemy</span>
                <select
                  aria-label="Display Friendly/Enemy"
                  value={draft.display_friendly_enemy}
                  onChange={(e) => setToggle("display_friendly_enemy", e.target.value as FriendlyEnemyDisplay)}
                >
                  <option value="dress">Friend/Enemy Dress</option>
                  <option value="general">General</option>
                </select>
              </label>
            </div>
          </>
        )}

        {tab === "names" && (
          <div className="world3d-settings-group">
            <div className="world3d-settings-heading">Names shown</div>
            {(
              [
                ["show_own_name", "Own Name"],
                ["show_other_name", "Other Name"],
                ["show_monster_name", "Monster Name"],
                ["show_npc_name", "NPC Name"],
                ["show_guild_name", "Guild Name"],
              ] as const
            ).map(([key, label]) => (
              <label key={key} className="world3d-setting-row">
                <span>{label}</span>
                <input
                  type="checkbox"
                  aria-label={label}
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
              <div className="world3d-settings-heading">Interface</div>
              {(
                [
                  ["show_character_hud", "Character (HP / MP)"],
                  ["show_experience_bar", "Experience (EXP)"],
                  ["show_buffs", "Buffs"],
                  ["show_selected_target", "Selected target"],
                  ["show_fps", "Show FPS"],
                ] as const
              ).map(([key, label]) => (
                <label key={key} className="world3d-setting-row">
                  <span>{label}</span>
                  <input
                    type="checkbox"
                    aria-label={label}
                    checked={draft[key]}
                    onChange={(e) => setToggle(key, e.target.checked)}
                  />
                </label>
              ))}
              <label className="world3d-setting-row world3d-setting-row-desc">
                <div>
                  <span>Pause when unused for</span>
                  <small>The live map and the 3D view stop after this long with no mouse or keyboard.</small>
                </div>
                <select
                  aria-label="Pause when unused for"
                  value={pauseMinutes}
                  onChange={(e) => onChangePause(Number(e.target.value))}
                >
                  {pauseChoices.map((minutes) => (
                    <option key={minutes} value={minutes}>
                      {minutes} minutes
                    </option>
                  ))}
                </select>
              </label>
            </div>

            <div className="world3d-settings-group">
              <div className="world3d-settings-heading">Effects</div>
              <label className="world3d-setting-row world3d-setting-row-desc">
                <div>
                  <span>Hide buff effects</span>
                  <small>Doesn&apos;t draw the auras and loops of buffs on characters (the buff icons stay). Saves frame rate.</small>
                </div>
                <input
                  type="checkbox"
                  aria-label="Hide buff effects"
                  checked={draft.hide_buff_effects}
                  onChange={(e) => setToggle("hide_buff_effects", e.target.checked)}
                />
              </label>
              <label className="world3d-setting-row world3d-setting-row-desc">
                <div>
                  <span>Hide skill effects</span>
                  <small>Characters still play their skill animations, without projectiles or hit effects. Saves frame rate.</small>
                </div>
                <input
                  type="checkbox"
                  aria-label="Hide skill effects"
                  checked={draft.hide_skill_effects}
                  onChange={(e) => setToggle("hide_skill_effects", e.target.checked)}
                />
              </label>
              <label className="world3d-setting-row world3d-setting-row-desc">
                <div>
                  <span>Hide weapon effects</span>
                  <small>Doesn&apos;t draw rare items&apos; particles or the +N enhancement glow. Saves frame rate.</small>
                </div>
                <input
                  type="checkbox"
                  aria-label="Hide weapon effects"
                  checked={draft.hide_weapon_effects}
                  onChange={(e) => setToggle("hide_weapon_effects", e.target.checked)}
                />
              </label>
            </div>

            <div className="world3d-settings-group">
              <div className="world3d-settings-heading">Picture</div>
              <label className="world3d-setting-row">
                <span>Quality</span>
                <select
                  aria-label="Quality"
                  value={draft.picture_quality}
                  onChange={(e) => setToggle("picture_quality", e.target.value as PictureQuality)}
                >
                  <option value="automatic">Automatic</option>
                  <option value="low">Low</option>
                  <option value="medium">Medium</option>
                  <option value="high">High</option>
                </select>
              </label>
            </div>

            <div className="world3d-settings-group">
              <div className="world3d-settings-heading">Image quality</div>
              <label className="world3d-setting-row world3d-setting-row-desc">
                <div>
                  <span>Smooth edges and sharpen</span>
                  <small>Softens jagged edges and makes the picture crisper and more colourful. Costs a bit of frame rate.</small>
                </div>
                <input
                  type="checkbox"
                  aria-label="Smooth edges and sharpen"
                  checked={draft.smooth_edges_and_sharpen}
                  onChange={(e) => setToggle("smooth_edges_and_sharpen", e.target.checked)}
                />
              </label>
              <label className="world3d-setting-row world3d-setting-row-desc">
                <div>
                  <span>Sharper ground textures</span>
                  <small>Keeps roads and floors crisp when viewed from a shallow angle.</small>
                </div>
                <input
                  type="checkbox"
                  aria-label="Sharper ground textures"
                  checked={draft.sharper_ground_textures}
                  onChange={(e) => setToggle("sharper_ground_textures", e.target.checked)}
                />
              </label>
              <label className="world3d-setting-row world3d-setting-row-desc">
                <div>
                  <span>Softer glow</span>
                  <small>A smoother glow around bright spots. Turn on Bloom Effect in the Video tab first.</small>
                </div>
                <input
                  type="checkbox"
                  aria-label="Softer glow"
                  checked={draft.softer_glow}
                  onChange={(e) => setToggle("softer_glow", e.target.checked)}
                />
              </label>
            </div>

            <div className="world3d-settings-group">
              <div className="world3d-settings-heading">World and camera</div>
              <label className="world3d-setting-row world3d-setting-row-desc">
                <div>
                  <span>Mist in the valleys</span>
                  <small>Far places fade into a mist that lifts on the hills.</small>
                </div>
                <input
                  type="checkbox"
                  aria-label="Mist in the valleys"
                  checked={draft.mist_in_valleys}
                  onChange={(e) => setToggle("mist_in_valleys", e.target.checked)}
                />
              </label>
              <label className="world3d-setting-row world3d-setting-row-desc">
                <div>
                  <span>Light that follows the clock</span>
                  <small>The sunlight changes angle and colour through the game&apos;s day.</small>
                </div>
                <input
                  type="checkbox"
                  aria-label="Light that follows the clock"
                  checked={draft.light_follows_clock}
                  onChange={(e) => setToggle("light_follows_clock", e.target.checked)}
                />
              </label>
              <label className="world3d-setting-row world3d-setting-row-desc">
                <div>
                  <span>Steadier camera</span>
                  <small>Softens the camera&apos;s small jumps on steps and when returning from behind terrain.</small>
                </div>
                <input
                  type="checkbox"
                  aria-label="Steadier camera"
                  checked={draft.steadier_camera}
                  onChange={(e) => setToggle("steadier_camera", e.target.checked)}
                />
              </label>
            </div>

            <div className="world3d-settings-group">
              <div className="world3d-settings-heading">Light and shadows</div>
              <label className="world3d-setting-row world3d-setting-row-desc">
                <div>
                  <span>Finer character lighting</span>
                  <small>Characters and objects are lit more evenly, without harsh shadows.</small>
                </div>
                <input
                  type="checkbox"
                  aria-label="Finer character lighting"
                  checked={draft.finer_character_lighting}
                  onChange={(e) => setToggle("finer_character_lighting", e.target.checked)}
                />
              </label>
            </div>
          </>
        )}

        <p className="world3d-backend-note">{backendLabel}</p>
        {error && <p role="alert">{error}</p>}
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
          Default
        </Button>
        <div className="actions">
          <Button type="button" variant="outline" size="sm" onClick={onCancel}>
            Cancel
          </Button>
          <Button type="button" size="sm" disabled={saving || !canSave} onClick={onDone}>
            {saving ? "Saving…" : "Done"}
          </Button>
        </div>
      </div>
    </div>
  );
}
