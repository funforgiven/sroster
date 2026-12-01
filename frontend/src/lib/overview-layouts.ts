import type { FlowBlock } from "../flow-cards-editor";
import type { Grids } from "../dashboard-grid";

const standardTitles = {
  now: "Now", map: "Live map", pace: "Pace", drops: "Last drops", deaths: "Last deaths",
  controls: "Controls", supplies: "Supplies", training: "Training area", party: "Party",
  stall: "Stall", pets: "Pet and transport", details: "Details", console: "Console",
};
export const metricTitles = {
  sp_per_hour: "SP per hour", job_xp_per_hour: "Job EXP per hour",
  xp_gained: "EXP gained", sp_gained: "SP gained", job_xp_gained: "Job EXP gained",
  kill_count: "Kill count", loot_count: "Drops", in_game_time: "In-game time",
} as const;
export const titles = { ...standardTitles, ...metricTitles };
export const tileTitles = {
  hp_vitals: "HP", mp_vitals: "MP", xp_percent: "EXP", gold: "Gold", job: "Job",
  hp: "Current HP", hp_max: "Max HP", mp: "Current MP", mp_max: "Max MP", dead: "Dead",
  xp: "Raw XP", max_xp: "Next level", xp_rate: "XP/min", sp: "SP",
  xp_per_hour: "XP per hour", gold_per_hour: "Gold per hour", kills_per_hour: "Kills per hour",
  xp_percent_per_hour: "EXP % per hour", level_eta_seconds: "Time to level", botting_seconds: "Botting for",
  session_deaths: "Deaths", gold_today: "Gold today",
  ...metricTitles,
};
export type Card = keyof typeof titles;
export type Metric = keyof typeof metricTitles;
export type TileKind = keyof typeof tileTitles;
export type TileGroup = "now" | "pace";
export type Tile = { kind: TileKind; visible: boolean };
export type OverviewBlock = FlowBlock<Card> & { tiles?: Tile[] };
export type FixedCard = Exclude<keyof typeof standardTitles, TileGroup>;
export type Device = "computer" | "phone";
export type Devices = Record<Device, OverviewBlock[]>;
export type Layout = { id: string; name: string; devices: Devices; grid?: Grids<Card> };
export type Override = { character_id: number; device: Device; layout: string | null };
export type Settings = {
  revision: number;
  layouts: Layout[];
  defaults: Record<Device, string | null>;
  overrides: Override[];
  placement?: { layout: string; device: Device; kind: Card };
};
export type LayoutActivation = { device: Device; characterId?: number };

export const deviceNames: Record<Device, string> = { computer: "Computer", phone: "Phone" };
export const devices: Device[] = ["computer", "phone"];
export const tileGroups = ["now", "pace"] as const;
const visibleTiles: Record<TileGroup, TileKind[]> = {
  now: ["hp_vitals", "mp_vitals", "xp_percent", "gold", "job"],
  pace: ["xp_percent_per_hour", "level_eta_seconds", "gold_per_hour", "kills_per_hour",
    "botting_seconds", "session_deaths", "gold_today"],
};
const hiddenTiles: Record<TileGroup, TileKind[]> = {
  now: ["hp", "hp_max", "mp", "mp_max", "dead", "xp", "max_xp", "xp_rate", "sp"],
  pace: ["xp_per_hour", "sp_per_hour"],
};

export function isMetric(kind: TileKind | Card): kind is Metric {
  return Object.hasOwn(metricTitles, kind);
}

export function fallbackBoard(device: Device): OverviewBlock[] {
  return (Object.keys(titles) as Card[]).map((kind) => ({
    kind, visible: !isMetric(kind), width: device === "phone" || kind === "map" || kind === "console" ? 2 : 1,
    ...(kind === "now" || kind === "pace" ? {
      tiles: [
        ...visibleTiles[kind].map((tile) => ({ kind: tile, visible: true })),
        ...hiddenTiles[kind].map((tile) => ({ kind: tile, visible: false })),
      ],
    } : {}),
  }));
}

export function placement(board: OverviewBlock[], metric: Metric) {
  const parent = board.find((block) => block.tiles?.some((tile) => tile.kind === metric));
  if (parent) return parent.kind;
  return board.find((block) => block.kind === metric)?.visible ? "card" : "hidden";
}

export function placeMetric(board: OverviewBlock[], metric: Metric, destination: string): OverviewBlock[] {
  return board.map((block) => {
    if (block.kind === metric) return { ...block, visible: destination === "card" };
    if (!block.tiles) return block;
    const tiles = block.tiles.filter((tile) => tile.kind !== metric);
    if (block.kind === destination) tiles.push({ kind: metric, visible: true });
    return { ...block, tiles };
  });
}

export function overrideFor(settings: Settings, id: number, device: Device) {
  return settings.overrides.find((pick) => pick.character_id === id && pick.device === device);
}

export function activeLayout(settings: Settings, id: number, device: Device) {
  const override = overrideFor(settings, id, device);
  return override ? override.layout : settings.defaults[device];
}

export function setOverride(settings: Settings, id: number, device: Device, layout: string | null | undefined) {
  const overrides = settings.overrides.filter((pick) => pick.character_id !== id || pick.device !== device);
  if (layout !== undefined) overrides.push({ character_id: id, device, layout });
  return { ...settings, overrides };
}

export function newOverviewLayout(settings: Settings, id: string, preset: Pick<Layout, "devices" | "grid">, copy?: Layout): Layout {
  const base = copy ? `${copy.name.slice(0, 64)} copy` : "Layout";
  const names = new Set(settings.layouts.map((layout) => layout.name));
  let index = copy ? 2 : 1;
  let name = copy ? base : `${base} ${index++}`;
  while (names.has(name)) name = `${base} ${index++}`;
  return { id, name, devices: copy?.devices ?? preset.devices, grid: copy?.grid ?? preset.grid };
}

export function addOverviewLayout(settings: Settings, layout: Layout, activation?: LayoutActivation): Settings {
  const next = { ...settings, layouts: [...settings.layouts, layout] };
  if (!activation) return next;
  const { device, characterId } = activation;
  return characterId === undefined
    ? { ...next, defaults: { ...next.defaults, [device]: layout.id } }
    : setOverride(next, characterId, device, layout.id);
}

export function deleteLayout(settings: Settings, id: string): Settings {
  return {
    ...settings,
    layouts: settings.layouts.filter((layout) => layout.id !== id),
    defaults: {
      computer: settings.defaults.computer === id ? null : settings.defaults.computer,
      phone: settings.defaults.phone === id ? null : settings.defaults.phone,
    },
    overrides: settings.overrides.filter((pick) => pick.layout !== id),
  };
}
