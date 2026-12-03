import type { ReactNode } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { api, type Character } from "./lib/api";
import { characterPresence } from "./lib/character-presence";
import { useLiveView } from "./lib/live-views";
import { useCopy, useLocale } from "./lib/locale";
import { mapPointFormatter } from "./lib/map-copy";
import { levelEtaMinutes, rosterCampPoint, rosterSummaryCopy, type TownReturn, type TownReturns } from "./lib/roster-summary";
import { shellCopy } from "./lib/shell-copy";

export function useRosterTownReturns(scope: string | null, enabled: boolean) {
  const active = !!scope && enabled;
  const queryKey = ["roster-town-returns", scope];
  const live = useLiveView({ topic: "town_returns" }, queryKey, active);
  return useQuery({
    queryKey, meta: { characterAccess: true },
    queryFn: ({ signal }) => api<TownReturns>("/api/party/town-returns", { signal, cacheScope: scope }),
    enabled: (query) => active && (!live || query.state.data === undefined),
    refetchInterval: active && !live ? 15000 : false,
  });
}

export function RosterSummary({ members, returns, select }: {
  members: Character[];
  returns: Record<string, TownReturn | null> | undefined;
  select?: (member: Character) => ReactNode;
}) {
  const t = useCopy(rosterSummaryCopy);
  const shell = useCopy(shellCopy);
  const locale = useLocale();
  const date = new Intl.DateTimeFormat(locale, { dateStyle: "medium", timeStyle: "short" });
  const minutes = new Intl.NumberFormat(locale, { style: "unit", unit: "minute", unitDisplay: "short" });
  const coordinates = mapPointFormatter(locale, true);
  return <div className="roster-summary-grid">
    {members.map((member) => {
      const eta = levelEtaMinutes({ online: member.online, level_eta_seconds: member.level_eta_seconds });
      const returned = returns?.[member.id];
      const when = returned && new Date(returned.at * 1000);
      const point = rosterCampPoint(member.camp_x, member.camp_y, member.camp_z);
      const presence = characterPresence(member);
      return <article className="panel roster-summary-card" key={member.id}>
        <header className="roster-summary-header">
          {select?.(member)}
          <div>
            <h3><Link to="/characters/$id" params={{ id: String(member.id) }}>{member.name}</Link></h3>
            <small>{member.server} · {t("level", { level: member.level.toLocaleString(locale) })}</small>
          </div>
          <span className="badge" data-tone={presence === "online" ? "ok" : undefined}>{shell(presence === "stale" ? "offline" : presence)}</span>
        </header>
        <dl className="roster-summary-metrics">
          <div>
            <dt>{t("nextLevel")}</dt>
            <dd>{eta === undefined ? t("unavailable") : minutes.format(eta)}</dd>
          </div>
          <div>
            <dt>{t("training")}</dt>
            <dd>{point ? <>
              <span>{coordinates(point)}</span>
              {member.camp && <small>{member.camp}</small>}
            </> : member.camp || t("unavailable")}</dd>
          </div>
          <div>
            <dt>{t("lastReturn")}</dt>
            <dd>{when && returned ? <>
              <time dateTime={when.toISOString()}>{date.format(when)}</time>
              <small>{t(Object.hasOwn(rosterSummaryCopy, returned.reason) ? returned.reason : "unknownReason")}</small>
            </> : t(returns ? "noReturn" : "unavailable")}</dd>
          </div>
        </dl>
      </article>;
    })}
  </div>;
}
