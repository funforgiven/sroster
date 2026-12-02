import type { Appearance } from "./appearance";

export type NavigationAppearance = Pick<Appearance, "character_page" | "icon_style">;
export type AppearanceDraft = {
  base: NavigationAppearance;
  changes: Partial<NavigationAppearance>;
};

export function appearanceDraftUpdate(saved: Appearance, draft: AppearanceDraft) {
  const page = draft.changes.character_page;
  const icons = draft.changes.icon_style;
  if ((page !== undefined && saved.character_page !== draft.base.character_page && saved.character_page !== page)
    || (icons !== undefined && saved.icon_style !== draft.base.icon_style && saved.icon_style !== icons)) return null;
  return { revision: saved.revision, ...draft.changes };
}
