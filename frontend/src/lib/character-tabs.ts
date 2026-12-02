import { parseCharacterPanel, type CharacterPanel } from "./character-panels.ts";

export const characterTabs = {
  statistics: { live: "Live", dps: "DPS", history: "History", events: "Events", drops: "Drops" },
  inventory: {
    carried: "carried", equipment: "equipment", avatar: "avatar", job: "job_equipment", "job-pouch": "job_pouch",
    pet: "pickup_pet", transport: "transport", storage: "storage", guild: "guild", exchange: "exchange",
  },
  training: {
    areas: "Training", conditions: "Conditions", collision: "Collision", options: "Options", script: "Script", flowers: "Flowers",
  },
  conditions: { rules: "rules", builder: "builder", options: "options" },
  attack: { attack: "Attack", buffs: "Buffs", party: "Party", "party-options": "Party options", resurrect: "Resurrect", healing: "Healing", lure: "Lure" },
  protection: {
    potions: "Potions", sockets: "Sockets", "return-supplies": "Return · Potions and inventory", "return-time": "Return · Time",
    "return-training": "Return · Training", "pet-return": "Pet return", berserk: "Berserk", "monster-preferences": "Monster Preferences",
    "devil-spirit": "Devil's Spirit", scrolls: "Scrolls", "stat-points": "Stat points", misc: "Misc.",
  },
  town: { buy: "buy", options: "options" },
  "pick-filter": {
    items: "Items", ez: "Groups", options: "Options", "store-attributes": "Store attributes", "sell-attributes": "Sell attributes",
    "store-gold": "Gold storage", dismantle: "Dismantle", degrees: "Degrees",
  },
  notifications: { events: "Events", logs: "Log visibility", options: "Options" },
  party: { party: "Party", options: "Options", matching: "Matching", taxi: "Taxi", "taxi-options": "Taxi Options", "forgotten-world": "Forgotten World" },
  academy: { academy: "Academy", options: "Options", matching: "Matching" },
  stall: { stall: "stall", inventory: "inventory", filter: "filter", consignment: "consignment", sales: "sales", options: "options" },
  trade: { loop: "loop", items: "items", options: "options" },
  alchemy: {
    gear: "Plus", attribute: "Attribute", alchemic: "Alchemic", dismantle: "Dismantle", disjoint: "Disjoint", upgrade: "Upgrade",
    "job-blues": "Job Blues", history: "history",
  },
  masteries: { tree: "tree", learned: "learned", catalog: "catalog" },
  quest: { active: "active", all: "all", options: "options" },
  pet: { attack: "attack", transport: "transport", pickup: "pickup", fellow: "fellow", unknown: "unknown" },
} as const satisfies Partial<Record<CharacterPanel, Record<string, string>>>;

export type TabbedCharacterPanel = keyof typeof characterTabs;
export type CharacterTab<Panel extends TabbedCharacterPanel> = (typeof characterTabs)[Panel][keyof (typeof characterTabs)[Panel]];

export function parseCharacterTab(panel: CharacterPanel | undefined, value: unknown): string | undefined {
  if (!panel || !Object.hasOwn(characterTabs, panel) || typeof value !== "string") return;
  if (Object.hasOwn(characterTabs[panel as TabbedCharacterPanel], value)) return value;
}

export function characterSearch(input: Record<string, unknown>): { panel?: CharacterPanel; tab?: string } {
  const panel = parseCharacterPanel(input.panel);
  return { panel, tab: parseCharacterTab(panel, input.tab) };
}

export function selectedCharacterTab<Panel extends TabbedCharacterPanel>(panel: Panel, tab: unknown): CharacterTab<Panel> {
  const choices: Readonly<Record<string, string>> = characterTabs[panel];
  const slug = parseCharacterTab(panel, tab);
  return (slug === undefined ? Object.values(choices)[0] : choices[slug]) as CharacterTab<Panel>;
}

export function characterTabParam(panel: TabbedCharacterPanel, value: string): string | undefined {
  const choices = Object.entries(characterTabs[panel]);
  const index = choices.findIndex(([, tab]) => tab === value);
  return index > 0 ? choices[index][0] : undefined;
}
