import { useEffect, useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { Button } from "./components/ui/button";
import { api, readableQueryData } from "./lib/api";
import { useFilteredLiveRead } from "./lib/filtered-live-read";
import { goldAmount, useTodayGold } from "./lib/gold";
import { historyDayParam, historySampleTime, localDay, observesDailySummary, offsetHistoryDay } from "./lib/history-day";
import { levelDuration } from "./lib/history-events";
import { dailyCopy } from "./lib/history-measurement-copy";
import { useCopy, useLocale, type Locale } from "./lib/locale";
import { useCharacterSections } from "./lib/roster-organization";
import { rosterTableCopy } from "./lib/roster-table-copy";
import { useSession } from "./lib/session";
import { RequestErrorText } from "./request-error-text";

type Metrics = Record<
  | "xp_change"
  | "levels_change"
  | "sp_change"
  | "kills"
  | "deaths"
  | "rare_drops"
  | "bot_seconds"
  | "carried_gold_change",
  number | null
>;
interface CharacterDay extends Metrics {
  id: number;
  name: string;
  server: string;
  samples: number;
  from_level: number | null;
  to_level: number | null;
  first_at: number | null;
  last_at: number | null;
}
interface Summary {
  characters: CharacterDay[];
  totals: Metrics;
  gold: {
    change: number | null;
    aggregation: "summed" | "by_group";
    groups: { id: string | number; name: string; server: string | null; change: number | null }[];
    characters: { id: number; change: number | null }[];
  };
}
function number(n: number | null, locale: Locale, digits = 0) {
  return n == null
    ? "—"
    : n.toLocaleString(locale, { maximumFractionDigits: digits });
}
const measures = [
  ["levels_change", "levelsGained"],
  ["kills", "kills"],
  ["deaths", "deaths"],
  ["rare_drops", "rareDrops"],
  ["bot_seconds", "botTime"],
] as const satisfies readonly (readonly [keyof Metrics, keyof typeof dailyCopy])[];

function useLocalDay() {
  const [day, setDay] = useState(() => localDay(new Date()));
  useEffect(() => {
    let timer: ReturnType<typeof setTimeout>;
    function refresh() {
      clearTimeout(timer);
      const now = new Date();
      setDay(localDay(now));
      const midnight = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1);
      timer = setTimeout(refresh, Math.max(1, midnight.getTime() - now.getTime()));
    }
    refresh();
    document.addEventListener("visibilitychange", refresh);
    return () => {
      clearTimeout(timer);
      document.removeEventListener("visibilitychange", refresh);
    };
  }, []);
  return day;
}

function validSummary(value: Summary) {
  return Boolean(value && value.totals && value.gold && Array.isArray(value.characters));
}

function useDay(day: string, today: string) {
  const namespace = "daily-summary";
  const scope = useSession().data?.cache_scope ?? null;
  const current = day === today;
  const observing = observesDailySummary(day, today);
  const timezone = Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
  const params = new URLSearchParams({ date: day, timezone, live: String(current) }).toString();
  const live = useFilteredLiveRead({ path: "/api/history/summary/live", namespace, scope, query: params,
    enabled: observing, valid: validSummary, heartbeat: true, characterAccess: true, sessionBound: true });
  const result = useQuery<Summary>({
    meta: { characterAccess: true },
    enabled: (query) => scope !== null && (!live || query.state.data === undefined),
    queryKey: [namespace, scope, params],
    queryFn: ({ signal }) => api<Summary>("/api/history/summary?" + params, { signal, cacheScope: scope }),
    refetchInterval: observing && !live ? 15000 : false,
  });
  return { result, timezone };
}

export function CharacterGold({ id }: { id: number }) {
  const locale = useLocale();
  const t = useCopy(dailyCopy);
  const today = useTodayGold(id);
  const gold = readableQueryData(today);
  return (
    <div lang={locale}>
      <dt>{t("goldToday")}</dt>
      <dd>{!gold && today.isError ? t("unavailable") : goldAmount(gold?.change, locale)}</dd>
    </div>
  );
}

export function TodayPanel() {
  const locale = useLocale();
  const t = useCopy(dailyCopy);
  const today = useLocalDay();
  const { result } = useDay(today, today);
  const data = readableQueryData(result);
  return (
    <section className="today-summary" lang={locale} aria-label={t("today")}>
      <div className="row">
        <h2 className="card-label">{t("today")}</h2>
        <div className="actions">
          <Link to="/preferences" search={{ section: "features" }}>{t("goldChoices")}</Link>
          <Link to="/history" search={{ view: "summary", date: today }}>{t("daySummary")}</Link>
        </div>
      </div>
      {!data && result.error ? (
        <p role="alert"><RequestErrorText error={result.error} /></p>
      ) : !data ? (
        <p role="status">{t("loadingToday")}</p>
      ) : (
        <>
          <dl className="kpi-grid">
            {([
              ["goldChange", number(data.gold.change, locale), "warn"],
              ["xpGained", number(data.totals.xp_change, locale), "ok"],
              ["botTime", levelDuration(data.totals.bot_seconds, locale) ?? "—", undefined],
              ["deaths", number(data.totals.deaths, locale), data.totals.deaths ? "danger" : undefined],
              ["rareDrops", number(data.totals.rare_drops, locale), data.totals.rare_drops ? "warn" : undefined],
            ] as const).map(([title, value, tone]) => (
              <div className="kpi" key={title} data-tone={tone}>
                <dt className="kpi-label">{t(title)}</dt>
                <dd className="kpi-value">{value}</dd>
              </div>
            ))}
          </dl>
          {data.gold.aggregation === "by_group" && data.gold.groups.length > 0 && (
            <dl aria-label={t("goldByGroup")} className="kpi-grid">
              {data.gold.groups.map((group) => (
                <div className="kpi" key={group.id} data-tone="warn">
                  <dt className="kpi-label">{group.name}{group.server && ` · ${group.server}`}</dt>
                  <dd className="kpi-value">{number(group.change, locale)}</dd>
                </div>
              ))}
            </dl>
          )}
        </>
      )}
    </section>
  );
}

export function DailySummary({ date, onDateChange }: { date?: string; onDateChange: (date: string) => void }) {
  const locale = useLocale();
  const t = useCopy(dailyCopy);
  const rosterText = useCopy(rosterTableCopy);
  const today = useLocalDay();
  const day = date && date <= today ? date : today;
  const { result, timezone } = useDay(day, today);
  const data = readableQueryData(result);
  const sections = useCharacterSections(data?.characters ?? []);
  const sampleTime = useMemo(() => historySampleTime(timezone, locale), [timezone, locale]);
  const gold = new Map<number, number | null>(
    data?.gold.characters.map((row) => [row.id, row.change]),
  );
  return (
    <>
      <div className="filter-bar">
        <Button variant="outline" size="sm" disabled={day === "0001-01-01"} onClick={() => onDateChange(offsetHistoryDay(day, -1))}>
          {t("dayBefore")}
        </Button>
        <label>
          {t("summaryDate")}{" "}
          <input
            type="date"
            min="0001-01-01"
            max={today}
            value={day}
            onChange={(e) => {
              const d = historyDayParam(e.target.value);
              if (d && d !== day && d <= today) onDateChange(d);
            }}
          />
        </label>
        <Button
          variant="outline"
          size="sm"
          disabled={day >= today}
          onClick={() => onDateChange(offsetHistoryDay(day, 1))}
        >
          {t("dayAfter")}
        </Button>
        <span className="badge">{timezone}</span>
      </div>
      {!data && result.isError ? (
        <p role="alert"><RequestErrorText error={result.error} /></p>
      ) : !data ? (
        <p role="status">{t("loadingSummary")}</p>
      ) : data.characters.length === 0 && data.gold.change == null ? (
        <p>{t("noActivity")}</p>
      ) : (
        <>
          <dl className="kpi-grid" aria-label={t("fleetTotals")}>
            <div className="kpi" data-tone="warn">
              <dt className="kpi-label">{t("goldChange")}</dt>
              <dd className="kpi-value">{number(data.gold.change, locale)}</dd>
            </div>
            {measures.map(([key, title]) => (
              <div className="kpi" key={key}
                data-tone={key === "deaths" && data.totals[key] ? "danger" : key === "rare_drops" && data.totals[key] ? "warn" : undefined}>
                <dt className="kpi-label">{t(title)}</dt>
                <dd className="kpi-value">
                  {key === "bot_seconds"
                    ? levelDuration(data.totals[key], locale) ?? "—"
                    : number(
                        data.totals[key],
                        locale,
                        key === "levels_change" ? 2 : 0,
                      )}
                </dd>
              </div>
            ))}
          </dl>
          {sections.map(({ group, members }) => {
            const label = group?.name ?? (sections.length > 1 ? rosterText("ungrouped") : undefined);
            const Container = label ? "section" : "div";
            const Heading = label ? "h3" : "h2";
            return <Container key={group?.id ?? "ungrouped"} aria-label={label} className="summary-character-group">
              {label && <h2>{label}</h2>}
              <div className="card-grid">
                {members.map((c) => (
                  <section className="panel" key={c.id}>
                    <Heading>
                      <Link to="/characters/$id" params={{ id: String(c.id) }}>
                        {c.name}
                      </Link>
                    </Heading>
                    <p>
                      {c.server}
                      {c.from_level != null &&
                        c.to_level != null &&
                        ` · ${t("levelRange", { first: number(c.from_level, locale), last: number(c.to_level, locale) })}`}
                    </p>
                    <dl>
                      {[
                        [t("xpChange"), number(c.xp_change, locale)],
                        [t("levelsGained"), number(c.levels_change, locale, 3)],
                        ...(gold.has(c.id) ? [[t("goldChange"), number(gold.get(c.id) ?? null, locale)]] : []),
                        [t("spChange"), number(c.sp_change, locale)],
                        [t("kills"), number(c.kills, locale)],
                        [t("deaths"), number(c.deaths, locale)],
                        [t("rareDrops"), number(c.rare_drops, locale)],
                        [t("botTime"), levelDuration(c.bot_seconds, locale) ?? "—"],
                      ].map(([k, v]) => (
                        <div key={k}>
                          <dt>{k}</dt>
                          <dd>{v}</dd>
                        </div>
                      ))}
                    </dl>
                    <small>
                      {c.samples > 0 && c.first_at != null && c.last_at != null
                        ? c.samples === 1
                          ? t("oneReport", {
                            count: c.samples.toLocaleString(locale),
                            time: sampleTime(c.first_at),
                          })
                          : t("multipleReports", {
                            count: c.samples.toLocaleString(locale),
                            first: sampleTime(c.first_at),
                            last: sampleTime(c.last_at),
                          })
                        : t((c.bot_seconds ?? 0) > 0 ? "botTimeAfterMidnight" : "eventsOnly")}
                    </small>
                  </section>
                ))}
              </div>
            </Container>;
          })}
        </>
      )}
    </>
  );
}
