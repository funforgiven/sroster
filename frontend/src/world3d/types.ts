export type GraphicQuality = "low" | "middle" | "high" | "large_scale_battle" | "user_control";
export type ShadowDetail = "nothing" | "circle" | "detail";
export type DetailTier = "low" | "middle" | "high";
export type EffectQuality = "off" | "hit" | "all";
export type FriendlyEnemyDisplay = "dress" | "general";
export type PictureQuality = "automatic" | "low" | "medium" | "high";

export interface DismissedTips {
  controls: boolean;
  appearance: boolean;
}

export interface Viewer3dSettings {
  // Video -> Graphics & Details
  graphic_quality: GraphicQuality;
  shadow_detail: ShadowDetail;
  background_sight_range: 1 | 2 | 3 | 4 | 5;
  character_sight_range: 1 | 2 | 3 | 4 | 5;
  water_reflection: boolean;
  water_detail: DetailTier;
  metallic_sheen: boolean;
  light_effect: boolean;
  texture_filtering: boolean;
  texture_detail: DetailTier;
  lens_flare: boolean;
  bloom_effect: boolean;
  dynamic_animation: boolean;
  effect_quality: EffectQuality;
  display_friendly_enemy: FriendlyEnemyDisplay;
  // Names
  show_own_name: boolean;
  show_other_name: boolean;
  show_monster_name: boolean;
  show_npc_name: boolean;
  show_guild_name: boolean;
  // Viewer -> Interface
  show_character_hud: boolean;
  show_experience_bar: boolean;
  show_buffs: boolean;
  show_selected_target: boolean;
  show_fps: boolean;
  // Viewer -> Effects
  hide_buff_effects: boolean;
  hide_skill_effects: boolean;
  hide_weapon_effects: boolean;
  // Viewer -> Picture & Image quality
  picture_quality: PictureQuality;
  smooth_edges_and_sharpen: boolean;
  sharper_ground_textures: boolean;
  softer_glow: boolean;
  // Viewer -> World & camera
  mist_in_valleys: boolean;
  light_follows_clock: boolean;
  steadier_camera: boolean;
  // Viewer -> Light & shadows
  finer_character_lighting: boolean;
  // Consent & helper banners
  remember_open_consent: boolean;
  dismissed_tips: DismissedTips;
}

export interface Viewer3dPreferencesResponse {
  revision: number;
  settings: Viewer3dSettings;
  defaults: Viewer3dSettings;
  idle: {
    minutes: number;
    choices: number[];
  };
}

export interface EquipmentPiece3d {
  container: string;
  slot: number | null;
  name: string | null;
  model: number | null;
  code: string | null;
  plus: number | null;
  rare: boolean | null;
}

export interface Buff3d {
  id?: number | null;
  name: string;
  remaining_seconds?: number | null;
  element?: string | null;
  icon?: string | null;
}

export interface Actor3d {
  uid?: number | null;
  character_id?: number | null;
  name: string;
  guild?: string | null;
  level?: number | null;
  region: number;
  x: number;
  y: number;
  z?: number | null;
  heading?: number;
  hp?: number | null;
  hp_max?: number | null;
  mp?: number | null;
  mp_max?: number | null;
  race?: "chinese" | "european" | string;
  gender?: "male" | "female" | string;
  weapon?: string | null;
  shield?: string | null;
  weapon_hint?: string | null;
  last_skill?: string | null;
  hostility?: "friendly" | "neutral" | "enemy" | "party" | string;
  moving?: boolean;
  estimated?: boolean;
  stall?: boolean;
  appearance?: "real" | "approximate";
  equipment?: EquipmentPiece3d[] | null;
  buffs?: Buff3d[];
}

export interface Monster3d {
  uid?: number | null;
  name: string;
  level?: number | null;
  model?: number | null;
  kind?: string | null;
  region: number;
  x: number;
  y: number;
  z?: number | null;
  heading?: number | null;
  hp?: number | null;
  hp_max?: number | null;
}

export interface Npc3d {
  uid?: number | null;
  name: string;
  model?: number | null;
  region: number;
  x: number;
  y: number;
  z?: number | null;
  stall?: boolean | null;
  interactive: false;
}

export interface Pet3d {
  uid?: number | null;
  name: string;
  kind?: string | null;
  model?: number | null;
  region: number;
  x: number;
  y: number;
  z?: number | null;
  hp?: number | null;
  hp_max?: number | null;
}

export interface Drop3d {
  name: string;
  region: number;
  x: number;
  y: number;
  model?: number | null;
  plus?: number | null;
  blue?: boolean | null;
  can_pick?: boolean | null;
}

export interface TeleportLink3d {
  id: number;
  name: string;
  gold?: number | null;
}

export interface Teleport3d {
  source_id: number;
  name: string;
  region: number;
  x: number;
  y: number;
  z?: number | null;
  destinations: TeleportLink3d[];
}

export interface EffectEvent3d {
  id: string;
  at: number;
  skill_id?: number | null;
  name: string;
  kind?: string | null;
  element?: string | null;
  source_x: number;
  source_y: number;
  source_z?: number | null;
  target_x?: number | null;
  target_y?: number | null;
  target_z?: number | null;
}

export interface Scene3dSnapshot {
  now: number;
  live_at: number | null;
  access: "owner" | "play" | "read";
  world_time_seconds: number;
  consent: {
    required: boolean;
    consented: boolean;
  };
  assets: {
    source: "configured" | "publisher" | "procedural";
    configured: boolean;
    publisher_supply: boolean;
    build: string | null;
  };
  capabilities: {
    can_walk: boolean;
    can_teleport: boolean;
    walk_blocked_reason: "permission" | "unavailable" | "dead" | "bot_running" | null;
    has_pet_bag: boolean;
  };
  character: Actor3d & {
    id: number;
    server: string;
    role?: string | null;
    zone?: string | null;
    xp?: number | null;
    max_xp?: number | null;
    xp_percent?: number | null;
    botting: boolean;
    dead: boolean;
    online: boolean;
    received_at: number;
    speed?: number | null;
    destination_x?: number | null;
    destination_y?: number | null;
    job_type?: string | null;
  };
  camp: {
    name?: string | null;
    region: number;
    x: number;
    y: number;
    radius: number;
    pick_radius?: number | null;
  } | null;
  target: {
    uid?: number | null;
    name: string;
    kind: string;
    level?: number | null;
    hp?: number | null;
    hp_max?: number | null;
  } | null;
  party: Actor3d[];
  players: Actor3d[];
  monsters: Monster3d[];
  npcs: Npc3d[];
  pets: Pet3d[];
  drops: Drop3d[];
  teleports: Teleport3d[];
  effects: EffectEvent3d[];
}

export interface AssetCategoryProgress {
  name: string;
  ready: number;
  total: number;
}

export interface AssetStatus3d {
  server: string;
  region: number | null;
  source: "configured" | "publisher" | "procedural";
  build: string | null;
  consented: boolean;
  region_ready: boolean;
  state: "consent_required" | "loading" | "ready" | "stalled" | "missing" | "procedural";
  stalled: boolean;
  ready: number;
  total: number;
  percent: number;
  pending: number;
  categories: AssetCategoryProgress[];
}

export interface WaterBlock3d {
  bx: number;
  by: number;
  water_type: number;
  wave_type: number;
  height: number;
}

export interface TerrainSurface3d {
  jpeg: string;
  edge: number;
  tile_count: number;
  missing_tile_count: number;
  baked_light: boolean;
}

export interface PlacedObject3d {
  asset_id: number;
  uid: number;
  region?: number;
  x: number;
  y: number;
  z: number;
  yaw: number;
  large: boolean;
  structure: boolean;
  resource?: string;
}

export interface StaticSceneryMesh3d {
  vertices: string;
  indices: string;
  diffuse?: [number, number, number];
  texture?: string;
}

export interface StaticScenery3d {
  models: Record<string, StaticSceneryMesh3d[]>;
  textures: Record<string, string>;
}

export interface CaveRoom3d {
  index: number;
  asset: string;
  x: number;
  y: number;
  z: number;
  yaw: number;
  room: number;
  floor: number;
  connected: number[];
  visible?: number[];
  objects: {
    asset: string;
    x: number;
    y: number;
    z: number;
    rotation: [number, number, number];
    scale: [number, number, number];
  }[];
}

export interface CaveWalkMesh3d {
  vertices: string;
  indices: string;
}

export interface Region3dBundle {
  format: string;
  version: number;
  area: "outdoor" | "cave";
  region: number;
  sector_x?: number;
  sector_y?: number;
  sector_size?: number;
  grid_size?: number;
  heights?: number[];
  textures?: number[];
  brightness?: number[];
  tile_refs?: Record<string, string>;
  terrain?: { texture_scales?: number[]; surface?: TerrainSurface3d };
  lightmap?: string | null;
  water?: WaterBlock3d[];
  objects?: PlacedObject3d[];
  scenery?: StaticScenery3d;
  bounds?: { min: [number, number, number]; max: [number, number, number] };
  rooms?: CaveRoom3d[];
  walk_meshes?: Record<string, CaveWalkMesh3d>;
}

export interface SelectedEntity3d {
  id: string;
  kind: "character" | "party" | "player" | "monster" | "npc" | "pet" | "drop" | "teleport";
  name: string;
  guild?: string | null;
  monster_rank?: string | null;
  pet_kind?: string | null;
  pickup_available?: boolean | null;
  level?: number | null;
  hp?: number | null;
  hp_max?: number | null;
  appearance?: "real" | "approximate";
  stall?: boolean;
  teleport?: Teleport3d;
}
