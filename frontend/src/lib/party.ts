import { useQuery } from "@tanstack/react-query";
import { api, type Party } from "./api";
import { useSession } from "./session";

export const partyKey = (scope: string | null) => ["party", scope] as const;

export function useParty({ enabled = true, refetchInterval }: {
  enabled?: boolean;
  refetchInterval?: number;
} = {}) {
  const session = useSession().data;
  const scope = session?.cache_scope ?? null;
  return useQuery({
    queryKey: partyKey(scope),
    queryFn: ({ signal }) => api<Party>("/api/party", { signal }),
    enabled: enabled && !!scope && !!session?.user,
    refetchInterval,
  });
}
