export const chatCategories = {
  general: "General", private: "Private", gm: "GM", party: "Party", party_union: "Party Union",
  guild: "Guild", global: "Global", notice: "Notice", stall: "Stall", union: "Union",
  academy: "Academy", note: "Note", unique: "Unique", other: "Other",
} as const;

export type ChatCategory = keyof typeof chatCategories;
export type ChatFilter = { categories: readonly ChatCategory[]; search: string };
export const allChatCategories = Object.keys(chatCategories) as ChatCategory[];

const nativeCategories: Partial<Record<number, ChatCategory>> = {
  1: "general", 2: "private", 3: "gm", 4: "party", 5: "guild", 6: "global",
  7: "notice", 9: "stall", 11: "union", 16: "academy",
};

export function chatCategory(type: number): ChatCategory {
  return nativeCategories[type] ?? "other";
}

function fold(text: string) { return text.normalize("NFC").toLowerCase(); }

export function matchesChatSearch(search: string, ...fields: (string | null)[]) {
  const text = fold(fields.filter((field) => field !== null).join(" "));
  return fold(search.trim()).split(/\s+/u).every((term) => text.includes(term));
}
