import type { GraphicQuality, Viewer3dSettings } from "./types";

export const DEFAULT_VIEWER3D_SETTINGS: Viewer3dSettings = {
  graphic_quality: "middle",
  shadow_detail: "nothing",
  background_sight_range: 3,
  character_sight_range: 3,
  water_reflection: false,
  water_detail: "middle",
  metallic_sheen: true,
  light_effect: true,
  texture_filtering: true,
  texture_detail: "high",
  lens_flare: true,
  bloom_effect: false,
  dynamic_animation: true,
  effect_quality: "all",
  display_friendly_enemy: "dress",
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
  picture_quality: "automatic",
  smooth_edges_and_sharpen: false,
  sharper_ground_textures: false,
  softer_glow: false,
  mist_in_valleys: false,
  light_follows_clock: false,
  steadier_camera: false,
  finer_character_lighting: false,
  remember_open_consent: false,
  dismissed_tips: {
    controls: false,
    appearance: false,
  },
};

type VideoDetails = Pick<
  Viewer3dSettings,
  | "shadow_detail"
  | "background_sight_range"
  | "character_sight_range"
  | "water_reflection"
  | "water_detail"
  | "metallic_sheen"
  | "light_effect"
  | "texture_filtering"
  | "texture_detail"
  | "lens_flare"
  | "bloom_effect"
  | "dynamic_animation"
  | "effect_quality"
>;

export const GRAPHIC_QUALITY_PRESETS: Record<Exclude<GraphicQuality, "user_control">, VideoDetails> = {
  low: {
    shadow_detail: "nothing",
    background_sight_range: 1,
    character_sight_range: 2,
    water_reflection: false,
    water_detail: "low",
    metallic_sheen: false,
    light_effect: false,
    texture_filtering: false,
    texture_detail: "low",
    lens_flare: false,
    bloom_effect: false,
    dynamic_animation: false,
    effect_quality: "off",
  },
  middle: {
    shadow_detail: "nothing",
    background_sight_range: 3,
    character_sight_range: 3,
    water_reflection: false,
    water_detail: "middle",
    metallic_sheen: true,
    light_effect: true,
    texture_filtering: true,
    texture_detail: "high",
    lens_flare: true,
    bloom_effect: false,
    dynamic_animation: true,
    effect_quality: "all",
  },
  high: {
    shadow_detail: "detail",
    background_sight_range: 5,
    character_sight_range: 5,
    water_reflection: true,
    water_detail: "high",
    metallic_sheen: true,
    light_effect: true,
    texture_filtering: true,
    texture_detail: "high",
    lens_flare: true,
    bloom_effect: true,
    dynamic_animation: true,
    effect_quality: "all",
  },
  large_scale_battle: {
    shadow_detail: "circle",
    background_sight_range: 2,
    character_sight_range: 4,
    water_reflection: false,
    water_detail: "low",
    metallic_sheen: false,
    light_effect: true,
    texture_filtering: true,
    texture_detail: "middle",
    lens_flare: false,
    bloom_effect: false,
    dynamic_animation: true,
    effect_quality: "hit",
  },
};

export function applyGraphicQualityPreset(
  current: Viewer3dSettings,
  quality: GraphicQuality,
): Viewer3dSettings {
  if (quality === "user_control") {
    return { ...current, graphic_quality: "user_control" };
  }
  return {
    ...current,
    ...GRAPHIC_QUALITY_PRESETS[quality],
    graphic_quality: quality,
  };
}

export function updateVideoDetail<K extends keyof VideoDetails>(
  current: Viewer3dSettings,
  key: K,
  value: VideoDetails[K],
): Viewer3dSettings {
  return {
    ...current,
    [key]: value,
    graphic_quality: "user_control",
  };
}

export const VIEWER3D_SYNC_CHANNEL = "sroster-world3d-sync";

export function broadcastViewer3dSync(message: { type: "settings_updated" | "consent_updated" }) {
  try {
    if (typeof BroadcastChannel !== "undefined") {
      const ch = new BroadcastChannel(VIEWER3D_SYNC_CHANNEL);
      ch.postMessage(message);
      ch.close();
    }
  } catch {
    // Ignore restricted contexts.
  }
}

export function subscribeViewer3dSync(onMessage: (type: "settings_updated" | "consent_updated") => void) {
  if (typeof BroadcastChannel === "undefined") return () => {};
  try {
    const ch = new BroadcastChannel(VIEWER3D_SYNC_CHANNEL);
    ch.onmessage = (event) => {
      const type = event.data?.type;
      if (type === "settings_updated" || type === "consent_updated") {
        onMessage(type);
      }
    };
    return () => ch.close();
  } catch {
    return () => {};
  }
}

export async function detectGraphicsBackend(): Promise<string> {
  let hasWebgl2 = false;
  try {
    if (typeof document !== "undefined") {
      const probe = document.createElement("canvas");
      hasWebgl2 = Boolean(probe.getContext("webgl2"));
    }
  } catch {
    hasWebgl2 = false;
  }
  let webgpuNote = "WebGPU unavailable";
  try {
    const gpu = (navigator as Navigator & { gpu?: { requestAdapter: () => Promise<unknown> } }).gpu;
    if (gpu) {
      const adapter = await gpu.requestAdapter();
      webgpuNote = adapter ? "WebGPU adapter detected" : "WebGPU found no graphics card";
    }
  } catch {
    webgpuNote = "WebGPU unavailable";
  }
  return hasWebgl2
    ? `Drawn with WebGL2 · ${webgpuNote}`
    : `Drawn with Software 3D fallback · WebGL2 unavailable (${webgpuNote})`;
}
