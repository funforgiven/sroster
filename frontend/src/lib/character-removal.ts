import { deletionWord } from "./account-copy.ts";
import type { Character } from "./api";

export type OwnedCharacter = Pick<Character, "id" | "name" | "server" | "received_at">;
export type DeleteMode = "delete" | "delete_and_ignore";

export const ownedCharactersPath = "/api/account/characters";
export const ownedCharactersKey = (scope: string | null | undefined) => ["account-characters", scope];

export function characterRemovalRequest(
  rows: readonly OwnedCharacter[],
  mode: DeleteMode | null,
  confirmation: string,
) {
  if (!rows.length || !mode || confirmation !== deletionWord) return null;
  return { characters: rows.map(({ id }) => id), mode, confirmation: deletionWord };
}
