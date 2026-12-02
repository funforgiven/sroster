export const allChatCategories = [
  "general", "private", "gm", "party", "party_union", "guild", "global", "notice",
  "stall", "union", "academy", "note", "unique", "other",
] as const;

export type ChatCategory = (typeof allChatCategories)[number];
export type ChatFilter = { categories: readonly ChatCategory[]; search: string };
export type ChatDisplaySettings = { revision: number; categories: ChatCategory[] };
export type ChatDisplayOptions = { settings: ChatDisplaySettings; available: ChatCategory[] };

export function latestChatDisplay(previous: ChatDisplayOptions | undefined, next: ChatDisplayOptions) {
  return previous && previous.settings.revision > next.settings.revision ? previous : next;
}

const nativeCategories: Partial<Record<number, ChatCategory>> = {
  1: "general", 2: "private", 3: "gm", 4: "party", 5: "guild", 6: "global",
  7: "notice", 9: "stall", 11: "union", 16: "academy",
};

export function chatCategory(type: number): ChatCategory {
  return nativeCategories[type] ?? "other";
}

function fold(text: string) { return text.normalize("NFC").toLowerCase(); }

export function matchesChatSearch(search: string, ...fields: (string | null | undefined)[]) {
  const text = fold(fields.filter((field) => field != null).join(" "));
  return fold(search.trim()).split(/\s+/u).every((term) => text.includes(term));
}
