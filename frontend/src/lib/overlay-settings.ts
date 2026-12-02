export interface OverlaySettings {
  characters: number[];
  corner: string;
  hide_names: boolean;
  split: boolean;
  panels: boolean;
  level_xp: boolean;
  hp_mp: boolean;
  job: boolean;
  drops: boolean;
  drop_filter: "all" | "rare" | "rare_and_blue";
  session_totals: boolean;
  theme: "light" | "dark";
  scale: number;
  drop_seconds: number;
  keep_drops: boolean;
}

export interface OverlayDraft {
  revision: number;
  base: OverlaySettings;
  settings: OverlaySettings;
}

export function moveOverlayCharacter(characters: number[], id: number, offset: -1 | 1): number[] {
  const from = characters.indexOf(id);
  const to = from + offset;
  if (from < 0 || to < 0 || to >= characters.length) return characters;
  const ordered = [...characters];
  [ordered[from], ordered[to]] = [ordered[to], ordered[from]];
  return ordered;
}

function refreshCharacterSelection(base: number[], edited: number[], current: number[]): number[] {
  const original = new Set(base);
  const selected = new Set(edited);
  const newlySelected = edited.filter((id) => !original.has(id));
  const now = new Set(current);
  const refreshed = [
    ...current.filter((id) => !original.has(id) || selected.has(id)),
    ...newlySelected.filter((id) => !now.has(id)),
  ];
  const originalOrder = [...base.filter((id) => selected.has(id)), ...newlySelected];
  if (originalOrder.every((id, index) => id === edited[index])) return refreshed;

  // Reorder the surviving draft characters in their slots. Other tabs' new selections keep their slots.
  const retained = new Set(refreshed);
  const order = edited.filter((id) => retained.has(id));
  let index = 0;
  return refreshed.map((id) => selected.has(id) ? order[index++] : id);
}

export function overlayDurations(draft: number, saved: number): readonly number[] {
  return draft === 15 || saved === 15 ? [5, 8, 12, 15, 20] : [5, 8, 12, 20];
}

export function reviewOverlayDraft(
  draft: OverlayDraft,
  current: {
    revision: number;
    settings: OverlaySettings;
    characters: readonly { id: number }[];
  },
): OverlayDraft {
  const edits = (Object.keys(draft.settings) as (keyof OverlaySettings)[])
    .filter((key) => key !== "characters" && draft.base[key] !== draft.settings[key])
    .map((key) => [key, draft.settings[key]] as const);
  const owned = new Set(current.characters.map(({ id }) => id));
  const characters = refreshCharacterSelection(draft.base.characters, draft.settings.characters, current.settings.characters);
  return {
    revision: current.revision,
    base: current.settings,
    settings: { ...current.settings, ...Object.fromEntries(edits), characters: characters.filter((id) => owned.has(id)) },
  };
}

export function isCurrentOverlaySource(
  source: { revision: number; source_version?: string },
  current: { active: boolean; revision: number; source_version?: string | null },
): boolean {
  if (!current.active || current.revision < source.revision) return false;
  if (source.source_version !== undefined && current.source_version !== undefined) {
    return source.source_version === current.source_version;
  }
  return source.revision === current.revision;
}
