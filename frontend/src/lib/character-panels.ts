export const characterPanels = {
  overview: "Overview",
  statistics: "Statistics",
  map: "Map",
  inventory: "Inventory",
  chat: "Chat",
  training: "Training area",
  protection: "Protection",
  players: "Players",
  "guild-storage": "Guild storage",
  sharing: "Sharing",
  stall: "Stall",
  masteries: "Masteries",
} as const;

export type CharacterPanel = keyof typeof characterPanels;
export const characterGroups: ReadonlyArray<{
  label: string;
  panels: readonly CharacterPanel[];
}> = [
  { label: "Monitor", panels: ["overview", "statistics", "map", "inventory", "chat"] },
  { label: "Bot", panels: ["training", "protection"] },
  { label: "Social", panels: ["players", "guild-storage", "sharing"] },
  { label: "Economy", panels: ["stall", "masteries"] },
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
