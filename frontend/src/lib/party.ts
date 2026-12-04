import { queryOptions, useQuery } from "@tanstack/react-query";
import { createContext, useCallback, useContext } from "react";
import { api, type Party } from "./api";
import { useSession } from "./session";
import { LiveMeasurementsContext, withLiveMeasurements } from "./live-measurements";
import { navigationRoster } from "./dashboard-navigation";

export const partyKey = (scope: string | null) => ["party", scope] as const;
export const LiveRosterContext = createContext(false);

function usePartyOptions({ enabled = true, refetchInterval }: {
  enabled?: boolean;
  refetchInterval?: number;
} = {}) {
  const session = useSession().data;
  const scope = session?.cache_scope ?? null;
  const live = useContext(LiveRosterContext);
  return queryOptions({
    queryKey: partyKey(scope),
    queryFn: ({ signal }) => api<Party>("/api/party", { signal, cacheScope: scope }),
    enabled: enabled && !!scope && !!session?.user,
    refetchInterval: live ? false : refetchInterval,
    refetchOnWindowFocus: !live,
  });
}

export function useNavigationRoster() {
  return useQuery({ ...usePartyOptions({ refetchInterval: 15000 }), select: navigationRoster });
}

export function useParty(options?: Parameters<typeof usePartyOptions>[0]) {
  const query = usePartyOptions(options);
  const measurements = useContext(LiveMeasurementsContext);
  const select = useCallback((data: Party) => {
    const members = data.members.map((member) => withLiveMeasurements(member, measurements.get(member.id)));
    return members.every((member, index) => member === data.members[index]) ? data : { ...data, members };
  }, [measurements]);
  return useQuery({ ...query, select });
}
