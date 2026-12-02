import { useQuery } from "@tanstack/react-query";
import { api } from "./api";
import { useLiveView } from "./live-views";
import { useSession } from "./session";

export type RosterGroup = { id: string; name: string; members: number[]; collapsed: boolean };
export type Organization = { revision: number; order: number[]; groups: RosterGroup[] };

export const rosterOrganizationPath = "/api/roster/organization";

export function useRosterOrganization(enabled = true) {
  const scope = useSession(false).data?.cache_scope ?? null;
  const key = ["roster-organization", scope];
  const active = enabled && scope !== null;
  const live = useLiveView({ topic: "roster_organization" }, key, active);
  const query = useQuery({
    meta: { characterAccess: true },
    queryKey: key,
    queryFn: ({ signal }) => api<Organization>(rosterOrganizationPath, { signal }),
    enabled: (query) => active && (!live || query.state.data === undefined),
    refetchInterval: active && !live ? 10000 : false,
  });
  return { query, key, live, scope };
}
