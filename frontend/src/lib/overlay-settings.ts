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

export function reviewOverlayDraft(
  draft: OverlayDraft,
  current: {
    revision: number;
    settings: OverlaySettings;
    characters: readonly { id: number }[];
  },
): OverlayDraft {
  const edits = (Object.keys(draft.settings) as (keyof OverlaySettings)[])
    .filter((key) => {
      if (key !== "characters") return draft.base[key] !== draft.settings[key];
      const original = draft.base.characters;
      const edited = draft.settings.characters;
      return original.length !== edited.length || edited.some((id, i) => id !== original[i]);
    })
    .map((key) => [key, draft.settings[key]] as const);
  const settings = { ...current.settings, ...Object.fromEntries(edits) };
  const owned = new Set(current.characters.map(({ id }) => id));
  return {
    revision: current.revision,
    base: current.settings,
    settings: { ...settings, characters: settings.characters.filter((id) => owned.has(id)) },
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
