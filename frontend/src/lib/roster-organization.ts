import { useQuery } from "@tanstack/react-query";
import { api, readableQueryData } from "./api";
import { useLiveView } from "./live-views";
import { useSession } from "./session";
import { characterSections, type Organization } from "./roster-grouping";

export type { Organization, RosterGroup } from "./roster-grouping";

export const rosterOrganizationPath = "/api/roster/organization";

export function useRosterOrganization(enabled = true) {
  const scope = useSession(false).data?.cache_scope ?? null;
  const key = ["roster-organization", scope];
  const active = enabled && scope !== null;
  const live = useLiveView({ topic: "roster_organization" }, key, active);
  const query = useQuery({
    meta: { characterAccess: true },
    queryKey: key,
    queryFn: ({ signal }) => api<Organization>(rosterOrganizationPath, { signal, cacheScope: scope }),
    enabled: (query) => active && (!live || query.state.data === undefined),
    refetchInterval: active && !live ? 10000 : false,
  });
  return { query, key, live, scope };
}

export function useCharacterSections<T extends { id: number }>(characters: readonly T[]) {
  const { query } = useRosterOrganization(characters.length > 0);
  return characterSections(characters, readableQueryData(query));
}
