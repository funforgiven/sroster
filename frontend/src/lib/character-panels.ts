export const characterPanels = {
  overview: "Overview",
  statistics: "Statistics",
  map: "Map",
  inventory: "Inventory",
  chat: "Chat",
  training: "Training area",
  attack: "Attack",
  protection: "Protection",
  town: "Town",
  "pick-filter": "Pick filter",
  conditions: "Conditions",
  "auto-configure": "Auto configure",
  notifications: "Notifications",
  party: "Party",
  "union-party": "Union party",
  players: "Players",
  guild: "Guild",
  academy: "Academy",
  "guild-storage": "Guild storage",
  sharing: "Sharing",
  stall: "Stall",
  trade: "Trade",
  alchemy: "Alchemy",
  masteries: "Masteries",
  quest: "Quest",
  pet: "Pet",
} as const;

export type CharacterPanel = keyof typeof characterPanels;
export type CharacterSection = "Monitor" | "Bot" | "Social" | "Economy";
export const characterGroups: ReadonlyArray<{
  label: CharacterSection;
  panels: readonly CharacterPanel[];
}> = [
  { label: "Monitor", panels: ["overview", "statistics", "map", "inventory", "chat"] },
  { label: "Bot", panels: ["training", "attack", "protection", "town", "pick-filter", "conditions", "auto-configure", "notifications"] },
  { label: "Social", panels: ["party", "union-party", "players", "guild", "academy", "guild-storage", "sharing"] },
  { label: "Economy", panels: ["stall", "trade", "alchemy", "masteries", "quest", "pet"] },
];

export const simplePanels: readonly CharacterPanel[] = [
  "overview", "statistics", "map", "inventory", "training",
];

export function parseCharacterPanel(value: unknown): CharacterPanel | undefined {
  return typeof value === "string" && Object.hasOwn(characterPanels, value)
    ? value as CharacterPanel
    : undefined;
}

export function canOpenPanel(panel: CharacterPanel, owner: boolean) {
  return owner || (panel !== "chat" && panel !== "sharing");
}

export function selectedCharacterPanel(panel: CharacterPanel | undefined, owner: boolean): CharacterPanel {
  return panel && canOpenPanel(panel, owner) ? panel : "overview";
}

export function simpleCharacterPanels(panel: CharacterPanel, owner: boolean): readonly CharacterPanel[] {
  const active = selectedCharacterPanel(panel, owner);
  return simplePanels.includes(active) ? simplePanels : [...simplePanels, active];
}
