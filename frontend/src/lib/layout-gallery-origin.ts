export type GallerySource =
  | { page: "roster" }
  | { page: "overview"; characterId: number }
  | { page: "preferences"; surface: "roster" | "overview" };

export type GalleryOrigin = GallerySource & { scope: string };

declare module "@tanstack/history" {
  interface HistoryState {
    layoutGalleryOrigin?: GalleryOrigin;
  }
}

export function galleryOrigin(state: unknown, scope: string | null | undefined): GalleryOrigin | undefined {
  if (!scope || !state || typeof state !== "object") return;
  const origin = state as Record<string, unknown>;
  if (origin.scope !== scope) return;
  if (origin.page === "roster") return { page: "roster", scope };
  if (origin.page === "overview" && typeof origin.characterId === "number"
      && Number.isSafeInteger(origin.characterId) && origin.characterId > 0) {
    return { page: "overview", characterId: origin.characterId, scope };
  }
  if (origin.page === "preferences" && (origin.surface === "roster" || origin.surface === "overview")) {
    return { page: "preferences", surface: origin.surface, scope };
  }
}
