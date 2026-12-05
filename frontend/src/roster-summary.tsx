import type { CSSProperties, ReactNode } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { api, type Character } from "./lib/api";
import { characterPresence } from "./lib/character-presence";
import { useLiveView } from "./lib/live-views";
import { useCopy, useLocale } from "./lib/locale";
import { mapPointFormatter } from "./lib/map-copy";
import { activityLabel, levelEtaMinutes, pickupMetricLabel, rosterCampPoint, rosterSummaryCopy, returnReason, type SummaryMetric, type SummaryPreferences, type TownReturns } from "./lib/roster-summary";
import { levelDuration } from "./lib/history-events";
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

export function RosterSummary({ members, observations, preferences, select }: {
  members: Character[];
  observations: TownReturns | undefined;
  preferences: SummaryPreferences;
  select?: (member: Character) => ReactNode;
}) {
  const t = useCopy(rosterSummaryCopy);
  const metrics = preferences.visible;
  const pickupLabel = pickupMetricLabel(t, {
    drop_mode: observations?.drop_mode ?? preferences.drop_mode ?? (preferences.drop_items ? "selected" : "all"),
    drop_period: observations?.drop_period ?? preferences.drop_period,
  });
  const shell = useCopy(shellCopy);
  const locale = useLocale();
  const date = new Intl.DateTimeFormat(locale, { dateStyle: "medium", timeStyle: "short" });
  const minutes = new Intl.NumberFormat(locale, { style: "unit", unit: "minute", unitDisplay: "short" });
  const coordinates = mapPointFormatter(locale, true);
  const gridRows = { "--summary-rows": metrics.length + 1, "--metric-rows": metrics.length } as CSSProperties;
  return <div className="roster-summary-grid" style={gridRows}>
    {members.map((member) => {
      const eta = levelEtaMinutes({ online: member.online, level_eta_seconds: member.level_eta_seconds });
      const returned = observations?.returns[member.id];
      const when = returned && new Date(returned.at * 1000);
      const point = rosterCampPoint(member.camp_x, member.camp_y, member.camp_z);
      const presence = characterPresence(member);
      function value(metric: SummaryMetric): ReactNode {
        switch (metric) {
          case "next_level": return eta === undefined ? t("unavailable") : minutes.format(eta);
          case "training_area": return point ? <>
            <span>{coordinates(point)}</span>{member.camp && <small>{member.camp}</small>}
          </> : member.camp || t("unavailable");
          case "last_return": return when && returned ? <>
            <time dateTime={when.toISOString()}>{date.format(when)}</time>
            <small>{returned.detail || t(returnReason(returned.reason))}</small>
          </> : t(observations ? "noReturn" : "unavailable");
          case "bot_activity":
            if (!member.online) return shell("offline");
            if (typeof member.bot_activity === "string" && member.bot_activity) {
              const localized = activityLabel(member.bot_activity);
              return localized ? t(localized) : member.bot_activity;
            }
            return t(typeof member.botting === "boolean" ? member.botting ? "running" : "stopped" : "unavailable");
          case "uninterrupted":
            if (!member.online) return shell("offline");
            if (member.botting === false) return t("stopped");
            return typeof member.botting_seconds === "number" ? levelDuration(member.botting_seconds, locale) : t("unavailable");
          case "drops_24h": return observations?.drop_counts?.[member.id]?.toLocaleString(locale) ?? t("unavailable");
          case "free_slots": return member.free_slots?.toLocaleString(locale) ?? t("unavailable");
          case "gold": return typeof member.gold === "number" ? member.gold.toLocaleString(locale) : t("unavailable");
        }
      }
      return <article className="panel roster-summary-card" key={member.id}>
        <header className="roster-summary-header">
          {select?.(member)}
          <div>
            <h3><Link to="/characters/$id" params={{ id: String(member.id) }}>{member.name}</Link></h3>
            <small>{member.server} · {t("level", { level: member.level.toLocaleString(locale) })}</small>
          </div>
          <span className="badge" data-tone={presence === "online" ? "ok" : undefined}>{shell(presence === "stale" ? "offline" : presence)}</span>
        </header>
        {metrics.length > 0 && <dl className="roster-summary-metrics">{metrics.map((metric) => (
          <div key={metric} data-metric={metric}>
            <dt>{metric === "drops_24h" ? pickupLabel : t(metric)}</dt><dd>{value(metric)}</dd>
          </div>
        ))}</dl>}
      </article>;
    })}
  </div>;
}
