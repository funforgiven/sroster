import type { FlowBlock } from "../flow-cards-editor";
import type { Grids } from "../dashboard-grid";
import { layoutEditorCopy } from "./layout-copy.ts";
import { copyFor, type Locale } from "./locale.ts";
import { layoutEditorCopy } from "./layout-copy.ts";
import { copyFor, type Locale } from "./locale.ts";

const standardCards = [
  "now", "map", "pace", "drops", "deaths", "controls", "supplies", "training", "party",
  "stall", "pets", "details", "console",
] as const;
export const metricKinds = [
  "sp_per_hour", "job_xp_per_hour", "xp_gained", "sp_gained", "job_xp_gained",
  "kill_count", "loot_count", "in_game_time",
] as const;
const tileKinds = [
  "hp_vitals", "mp_vitals", "xp_percent", "gold", "job", "hp", "hp_max", "mp", "mp_max", "dead",
  "xp", "max_xp", "xp_rate", "sp", "xp_per_hour", "gold_per_hour", "kills_per_hour",
  "xp_percent_per_hour", "level_eta_seconds", "botting_seconds", "session_deaths", "gold_today",
  ...metricKinds,
] as const;
export type Card = (typeof standardCards)[number] | Metric;
export type Metric = (typeof metricKinds)[number];
export type TileKind = (typeof tileKinds)[number];
export type TileGroup = "now" | "pace";
export type Tile = { kind: TileKind; visible: boolean };
export type OverviewBlock = FlowBlock<Card> & { tiles?: Tile[] };
export type FixedCard = Exclude<(typeof standardCards)[number], TileGroup>;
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
  return metricKinds.some((metric) => metric === kind);
}

export function fallbackBoard(device: Device): OverviewBlock[] {
  return [...standardCards, ...metricKinds].map((kind) => ({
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

export function newOverviewLayout(settings: Settings, id: string, preset: Pick<Layout, "devices" | "grid">, copy?: Layout, locale: Locale = "en"): Layout {
  const t = copyFor(layoutEditorCopy, locale);
  const base = copy ? t("copiedOverview", { name: copy.name.slice(0, 64) }) : "";
  const names = new Set(settings.layouts.map((layout) => layout.name));
  let index = copy ? 2 : 1;
  const nextName = () => {
    const number = String(index++);
    return copy ? `${base} ${number}` : t("numbered", { number });
  };
  let name = copy ? base : nextName();
  while (names.has(name)) name = nextName();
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
