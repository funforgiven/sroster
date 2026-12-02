import { useQuery } from "@tanstack/react-query";
import { api, ApiError } from "./api";
import { useLiveView } from "./live-views";
import { useSession } from "./session";

export type CharacterChoice = { id: number; name: string; server: string };
type CharacterChoices = { characters: CharacterChoice[] };

export function useCharacterChoices(enabled = true) {
  const scope = useSession(false).data?.cache_scope ?? null;
  const active = enabled && scope !== null;
  const queryKey = ["character-choices", scope];
  const live = useLiveView({ topic: "character_choices" }, queryKey, active);
  return useQuery({
    queryKey,
    meta: { characterAccess: true },
    enabled: active,
    queryFn: async ({ signal }) => {
      try {
        return await api<CharacterChoices>("/api/character-choices", { signal, cacheScope: scope });
      } catch (error) {
        if (!(error instanceof ApiError) || error.status !== 404) throw error;
        return api<CharacterChoices>("/api/notes/characters", { signal, cacheScope: scope });
      }
    },
    refetchInterval: live ? false : 15000,
    refetchOnWindowFocus: !live,
  });
}
