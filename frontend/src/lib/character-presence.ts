import type { Character } from "./api";

export function characterPresence(character: Pick<Character, "online" | "publisher_fresh" | "game_disconnected_at">) {
  if (character.online) return "online";
  if (character.publisher_fresh && typeof character.game_disconnected_at === "number") return "gameDisconnected";
  return "stale";
}
