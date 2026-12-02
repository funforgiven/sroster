import { useQuery } from "@tanstack/react-query";
import { createContext, useCallback, useContext } from "react";
import { api, type Party } from "./api";
import { useSession } from "./session";
import { LiveMeasurementsContext, withLiveMeasurements } from "./live-measurements";

export const partyKey = (scope: string | null) => ["party", scope] as const;
export const LiveRosterContext = createContext(false);

export function useParty({ enabled = true, refetchInterval }: {
  enabled?: boolean;
  refetchInterval?: number;
} = {}) {
  const session = useSession().data;
  const scope = session?.cache_scope ?? null;
  const live = useContext(LiveRosterContext);
  const measurements = useContext(LiveMeasurementsContext);
  const select = useCallback((data: Party) => {
    const members = data.members.map((member) => withLiveMeasurements(member, measurements.get(member.id)));
    return members.every((member, index) => member === data.members[index]) ? data : { ...data, members };
  }, [measurements]);
  return useQuery({
    queryKey: partyKey(scope),
    queryFn: ({ signal }) => api<Party>("/api/party", { signal, cacheScope: scope }),
    enabled: enabled && !!scope && !!session?.user,
    refetchInterval: live ? false : refetchInterval,
    refetchOnWindowFocus: !live,
    select,
  });
}
