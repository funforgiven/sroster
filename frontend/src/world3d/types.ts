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
  model?: number | null;
  race?: "chinese" | "european" | string;
  gender?: "male" | "female" | string;
  weapon?: string | null;
  shield?: string | null;
  weapon_hint?: string | null;
  last_skill?: string | null;
  active_skill?: number | null;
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
  source_uid?: number | null;
  target_uid?: number | null;
  name: string;
  kind?: string | null;
  element?: string | null;
  source_x: number;
  source_y: number;
  source_z?: number | null;
  target_x?: number | null;
  target_y?: number | null;
  target_z?: number | null;
  damage?: number | null;
  critical?: boolean | null;
  blocked?: boolean | null;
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
    sp?: number | null;
    berserk?: number | null;
    gold?: number | null;
    active_skill?: number | null;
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
  double_sided?: boolean;
  alpha_blend?: boolean;
  alpha_test?: boolean;
}

export interface StaticScenery3d {
  models: Record<string, StaticSceneryMesh3d[]>;
  textures: Record<string, string>;
}

export interface CaveRoomObject3d {
  asset: string;
  x: number;
  y: number;
  z: number;
  rotation: [number, number, number];
  scale: [number, number, number];
  collision?: boolean;
  water?: boolean;
  water_color?: number;
}

export interface CaveLight3d {
  x: number;
  y: number;
  z: number;
  diffuse: [number, number, number];
  ambient?: [number, number, number];
  attenuation?: [number, number, number];
}

export interface CaveFog3d {
  color: [number, number, number];
  near: number;
  far: number;
  intensity?: number;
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
  objects: CaveRoomObject3d[];
  lights?: CaveLight3d[];
  fog?: CaveFog3d;
}

export interface CaveWalkMesh3d {
  vertices: string;
  indices: string;
}

export interface ModelPart3d {
  name?: string;
  material?: string;
  vertices: string;
  indices: string;
  vertex_count?: number;
  face_count?: number;
  uv2?: string;
  lightmap?: string;
  bones?: string[];
  skin?: string;
  diffuse?: [number, number, number];
  emissive?: [number, number, number];
  shininess?: number;
  mat_flags?: number;
  double_sided?: boolean;
  alpha_blend?: boolean;
  alpha_test?: boolean;
  texture?: string;
}

export interface SkeletonBone3d {
  name: string;
  parent: string | null;
  type?: number;
  rotation: [number, number, number, number];
  position: [number, number, number];
  origin_rotation?: [number, number, number, number];
  origin_position?: [number, number, number];
  inv_rotation?: [number, number, number, number];
  inv_position?: [number, number, number];
  children?: string[];
}

export interface Skeleton3d {
  format?: string;
  version?: number;
  bones: SkeletonBone3d[];
}

export interface ModelKit3d {
  format: string;
  version: number;
  resource: string;
  type1?: number;
  parts: ModelPart3d[];
  bbox?: [number, number, number, number, number, number];
  attach_bone?: string;
  skeleton_key?: string;
  skeleton?: Skeleton3d;
  weapon_trail?: [[number, number, number], [number, number, number]];
  animations?: Record<string, Record<string, string>>;
}

export interface AnimationTrack3d {
  bone: string;
  count: number;
  keys: string;
}

export interface AnimationClip3d {
  format: string;
  version: number;
  name: string;
  duration_ms: number;
  fps: number;
  times: number[];
  tracks: AnimationTrack3d[];
}

export interface EffectEmitter3d {
  render: "plate" | "mesh";
  view: "billboard" | "world";
  textures: string[];
  meshes: string[];
  colors: [number, number, number, number][];
  scale: [number, number];
  emit_count: number;
  duration?: number;
  rotate_speed?: number;
  additive: boolean;
}

export interface EffectProgram3d {
  format: string;
  version: number;
  textures: string[];
  meshes: string[];
  emitters: EffectEmitter3d[];
}

export interface CatalogDefaults3d {
  format: string;
  version: number;
  bodies: Record<string, string>;
  starter_armor: Record<string, Record<string, string>>;
  starter_weapons: Record<string, string>;
  drop_meshes: Record<string, string>;
  ui: {
    hud?: Record<string, string>;
    party?: Record<string, string>;
    target?: Record<string, string>;
    underbar?: Record<string, string>;
    minimap?: Record<string, string>;
    inventory?: Record<string, string>;
    equipment?: Record<string, string>;
    pet?: Record<string, string>;
    loading?: Record<string, string>;
    hitcount?: {
      digits?: string[];
      enemy?: string[];
      player?: string[];
      critical?: string;
      blocking?: string;
      miss?: string;
    };
    portraits: Record<string, string>;
    ranks: Record<string, string>;
    gems: Record<string, string>;
    sky: {
      cloud?: string;
      glow?: string;
      moon?: string;
      water?: string;
      lens?: string[];
    };
  };
}

export interface CatalogCharacter3d {
  model: number;
  code: string;
  kind: string;
  bsr: string | null;
  variant: number;
  race?: string;
  gender?: string;
}

export interface CatalogItem3d {
  model: number;
  code: string;
  bsr: string | null;
  bsr_alt?: string | null;
  drop_bsr: string | null;
  icon: string | null;
  slot_kind: string | null;
  weapon_kind: string | null;
  rare: boolean;
  rare_efp?: string;
  rare_bone?: string;
}

export interface CatalogSkill3d {
  id: number;
  code: string;
  group: string;
  icon: string | null;
  element: string;
  efp_cast?: string;
  efp_hit?: string;
  efp_keep?: string;
  anim?: string;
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
  env_id?: number;
  objects?: PlacedObject3d[];
  scenery?: StaticScenery3d;
  bounds?: { min: [number, number, number]; max: [number, number, number] };
  rooms?: CaveRoom3d[];
  visual_rooms?: boolean;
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
