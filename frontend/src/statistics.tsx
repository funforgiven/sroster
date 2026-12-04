import { useEffect, useMemo, useRef, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { api, readableQueryData } from "./lib/api";
import { Button } from "./components/ui/button";
import { HourlyBarChart, TimeSeriesChart, type ChartSeries } from "./components/charts";
import { useHistoryMarks, type Mark } from "./history-mark";
import { useSession } from "./lib/session";
import { useLiveView, type StatisticsPeriod } from "./lib/live-views";
import { copyFor, useLocale } from "./lib/locale";
import { statisticsCopy } from "./lib/statistics-copy";
import { formatPing, formatStatistics, formatStatisticsHour } from "./lib/statistics-format";
import { RequestErrorText } from "./request-error-text";

const metrics = {
  xp_percent_per_hour: "xpPercentHour",
  sp_per_hour: "spHour",
  level: "level",
  gold: "carriedGold",
  kills: "kills",
  drops: "drops",
  rare_drops: "rareDrops",
  deaths: "deaths",
  ping_ms: "ping",
} as const;
type Metric = keyof typeof metrics;
const keys = Object.keys(metrics) as Metric[];
type Bucket = Record<Exclude<Metric, "ping_ms">, number | null> & {
  at: number;
  samples: number;
  ping_ms?: number | null;
  ping_max_ms?: number | null;
  ping_samples?: number;
};
type Result = {
  start: number;
  end: number;
  bucket_seconds: number;
  buckets: Bucket[];
};
const ranges = {
  "6h": "rangeHours6",
  "24h": "hours24",
  "7d": "days7",
  "30d": "days30",
} as const;

function rangeSummary(values: number[], format: (v: unknown) => string) {
  if (!values.length) return undefined;
  return {
    low: format(Math.min(...values)),
    high: format(Math.max(...values)),
  };
}

export function LiveExperienceChart({ id }: { id: number }) {
  const locale = useLocale();
  const t = copyFor(statisticsCopy, locale);
  const { percent } = formatStatistics(locale);
  const timezone = Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
  const params = new URLSearchParams({ range: "today", timezone });
  const scope = useSession(false).data?.cache_scope ?? null;
  const queryKey = ["statistics", id, "today", timezone, scope];
  const live = useLiveView({ topic: "statistics_today", character: id, timezone }, queryKey, scope !== null);
  const query = useQuery({
    queryKey,
    meta: { characterAccess: true },
    enabled: scope !== null,
    refetchInterval: live ? false : 20000,
    queryFn: ({ signal }) => api<Result>(`/api/characters/${id}/statistics?${params}`, { signal, cacheScope: scope }),
  });
  const data = readableQueryData(query);
  if (!data && query.error) return <p role="alert"><RequestErrorText error={query.error} /></p>;
  if (!data) return <p role="status" lang={locale}>{t("loadingToday")}</p>;
  const buckets = data.buckets;
  const numeric = buckets.flatMap((b) =>
    typeof b.xp_percent_per_hour === "number" && Number.isFinite(b.xp_percent_per_hour)
      ? [b.xp_percent_per_hour]
      : [],
  );
  const extent = rangeSummary(numeric, percent);
  return (
    <HourlyBarChart
      title={t("xpPercentHour")}
      items={buckets.map((bucket) => ({ at: bucket.at, value: bucket.xp_percent_per_hour }))}
      locale={locale}
      timeZone={timezone}
      formatValue={percent}
      formatHourLabel={(at) => formatStatisticsHour(at, locale, timezone)}
      summary={extent ? t("extremes", extent) : undefined}
      emptyMessage={t("noMeasurements")}
      ariaLabel={extent ? t("chartExtent", { metric: t("xpPercentHour"), ...extent }) : t("todayRate")}
      footer={
        <details>
          <summary>{t("hourlyRates")}</summary>
          <dl>
            {buckets.map(({ at, xp_percent_per_hour }) => (
              <div key={at}>
                <dt>
                  <time dateTime={new Date(at * 1000).toISOString()}>
                    {formatStatisticsHour(at, locale, timezone)}
                  </time>
                </dt>
                <dd>{percent(xp_percent_per_hour)}</dd>
              </div>
            ))}
          </dl>
        </details>
      }
    />
  );
}

type HistoryMarker = { sample_at: number | null; latest_event: number | null; mark_at: number | null };

function useStatisticsHistory(id: number, period: StatisticsPeriod, mark: Mark | undefined, enabled: boolean) {
  const client = useQueryClient();
  const scope = useSession(false).data?.cache_scope ?? null;
  const markId = mark?.id;
  const markAt = mark?.at ?? null;
  const selection = markId ? { kind: "mark", mark: markId } as const : { kind: "range", range: period } as const;
  const range = markId ?? period;
  const markerKey = ["statistics-history-marker", id, range, markAt, scope];
  const queryKey = useMemo(() => ["statistics", id, range, markAt, scope], [id, range, markAt, scope]);
  const live = useLiveView({ topic: "statistics_history", character: id, selection }, markerKey, enabled && scope !== null);
  const marker = useQuery<HistoryMarker>({ queryKey: markerKey, meta: { characterAccess: true }, enabled: false }).data;
  const wasLive = useRef(false);
  const query = useQuery({
    queryKey,
    meta: { characterAccess: true },
    enabled: enabled && scope !== null,
    queryFn: ({ signal }) => {
      const filter = new URLSearchParams(markId ? { mark: markId } : { range: period });
      return api<Result>(`/api/characters/${id}/statistics?${filter}`, { signal, cacheScope: scope });
    },
    refetchInterval: ({ state }) => {
      if (!enabled) return false;
      const data = state.data;
      if (!live || !markId || !data || state.error) return 20000;
      const { start, end, bucket_seconds: step } = data;
      const nextBucket = start + (Math.floor((end - start) / step) + 1) * step;
      const nextResize = start + step * 120;
      const delay = (Math.min(nextBucket, nextResize) - end) * 1000 - (Date.now() - state.dataUpdatedAt);
      return Math.max(250, Math.min(3600000, delay));
    },
    refetchOnWindowFocus: !live,
  });

  useEffect(() => {
    const refresh = enabled && (live || wasLive.current);
    wasLive.current = live;
    if (!refresh) return;
    const target = { queryKey, exact: true };
    if (live && !marker) {
      void client.resetQueries(target);
      return;
    }
    let current = true;
    void client.cancelQueries(target).then(() => {
      if (current) void client.invalidateQueries(target, { cancelRefetch: false });
    });
    return () => { current = false; };
  }, [client, enabled, live, marker, queryKey]);

  return { data: live && !marker ? undefined : query.data, error: query.error };
}

export function HistoryCharts({ id, initialMark, markSelection, active = true }: {
  id: number;
  initialMark?: string;
  markSelection?: { id?: string; onChange: (mark?: string) => void };
  active?: boolean;
}) {
  const locale = useLocale();
  const t = copyFor(statisticsCopy, locale);
  const { number, percent } = formatStatistics(locale);
  const moment = (at: number) => new Date(at * 1000).toLocaleString(locale);
  const [period, setPeriod] = useState<StatisticsPeriod>("24h");
  const [localMark, setLocalMark] = useState(initialMark);
  const mark = markSelection ? markSelection.id : localMark;
  const changeMark = markSelection?.onChange ?? setLocalMark;
  const marks = useHistoryMarks(active);
  const available =
    readableQueryData(marks)?.marks.filter((m) => m.characters.some((c) => c.id === id)) ??
    [];
  const selectedMark = available.find((entry) => entry.id === mark);
  const readAllowed = !mark || selectedMark !== undefined;
  const query = useStatisticsHistory(id, period, selectedMark, active && readAllowed);

  const series = readAllowed ? readableQueryData(query) : undefined;
  const buckets = series?.buckets ?? [];
  const metricValues = (metric: Metric) =>
    buckets.flatMap((bucket) => {
      const value = bucket[metric];
      return typeof value === "number" && Number.isFinite(value) ? [value] : [];
    });

  const xpExtent = rangeSummary(metricValues("xp_percent_per_hour"), percent);
  const spExtent = rangeSummary(metricValues("sp_per_hour"), number);
  const levelExtent = rangeSummary(metricValues("level"), number);
  const goldExtent = rangeSummary(metricValues("gold"), number);
  const pingValues = metricValues("ping_ms");
  const pingExtent = rangeSummary(pingValues, (v) => formatPing(v, locale));
  const hasPingPeak = buckets.some(
    (b) => typeof b.ping_max_ms === "number" && b.ping_max_ms !== b.ping_ms,
  );

  const sessionSeries: ChartSeries<Bucket>[] = [
    { key: "kills", label: t("kills"), color: "var(--chart-1)", value: (b) => b.kills, format: number },
    { key: "drops", label: t("drops"), color: "var(--chart-2)", value: (b) => b.drops, format: number },
    { key: "rare_drops", label: t("rareDrops"), color: "var(--chart-3)", value: (b) => b.rare_drops, format: number },
    { key: "deaths", label: t("deaths"), color: "var(--chart-4)", value: (b) => b.deaths, format: number },
  ];

  const pingSeries: ChartSeries<Bucket>[] = [
    {
      key: "ping_ms",
      label: t("ping"),
      color: "var(--chart-5)",
      value: (b) => b.ping_ms,
      format: (v) => formatPing(v, locale),
      area: true,
    },
    ...(hasPingPeak
      ? [
          {
            key: "ping_max_ms",
            label: t("ping"),
            color: "var(--chart-5)",
            value: (b: Bucket) => b.ping_max_ms,
            format: (v: number | null | undefined) => formatPing(v, locale),
            dashed: true,
            area: false,
            optional: true,
            inTooltip: false,
          },
        ]
      : []),
  ];

  return (
    <div className="stack">
      <div className="row">
        <div className="actions">
          <div className="segmented" role="group" aria-label={t("statisticsHistory")}>
            {(Object.keys(ranges) as StatisticsPeriod[]).map((p) => (
              <Button
                key={p}
                size="sm"
                variant="ghost"
                aria-pressed={!mark && p === period}
                onClick={() => {
                  changeMark(undefined);
                  setPeriod(p);
                }}
              >
                {t(ranges[p])}
              </Button>
            ))}
          </div>
          {(available.length > 0 || mark) && (
            <label className="actions">
              <small className="muted">{t("sinceMark")}</small>
              <select
                value={mark ?? ""}
                onChange={(e) => changeMark(e.target.value || undefined)}
              >
                <option value="">{t("chooseMark")}</option>
                {mark && !available.some((m) => m.id === mark) && (
                  <option value={mark}>{t("selectedMark")}</option>
                )}
                {available.map((m) => (
                  <option key={m.id} value={m.id}>
                    {m.name} · {moment(m.at)}
                  </option>
                ))}
              </select>
            </label>
          )}
        </div>
        {series && (
          <small className="muted">
            {moment(series.start)} – {moment(series.end)} ·{" "}
            {t("minPerPoint", { minutes: number(series.bucket_seconds / 60) })}
          </small>
        )}
      </div>
      {marks.error && <p role="alert"><RequestErrorText error={marks.error} /></p>}
      {!readAllowed && marks.isSuccess ? (
        <p role="alert"><RequestErrorText error="Mark unavailable." /></p>
      ) : !series && query.error ? (
        <p role="alert"><RequestErrorText error={query.error} /></p>
      ) : !series ? (
        <p role="status">{t("loadingStatistics")}</p>
      ) : (
        <>
          <div className="statistics-charts">
            <TimeSeriesChart
              title={t("xpPercentHour")}
              items={buckets}
              series={[
                {
                  key: "xp_percent_per_hour",
                  label: t("xpPercentHour"),
                  color: "var(--chart-1)",
                  value: (b) => b.xp_percent_per_hour,
                  format: percent,
                },
              ]}
              locale={locale}
              axisKind="percent"
              scaleOptions={{ zeroFloor: true }}
              summary={xpExtent ? t("extremes", xpExtent) : undefined}
              emptyMessage={t("noMeasurements")}
              ariaLabel={xpExtent ? t("chartExtent", { metric: t("xpPercentHour"), ...xpExtent }) : t("xpPercentHour")}
            />

            <TimeSeriesChart
              title={t("spHour")}
              items={buckets}
              series={[
                {
                  key: "sp_per_hour",
                  label: t("spHour"),
                  color: "var(--chart-2)",
                  value: (b) => b.sp_per_hour,
                  format: number,
                },
              ]}
              locale={locale}
              axisKind="number"
              scaleOptions={{ zeroFloor: false }}
              summary={spExtent ? t("extremes", spExtent) : undefined}
              emptyMessage={t("noMeasurements")}
              ariaLabel={spExtent ? t("chartExtent", { metric: t("spHour"), ...spExtent }) : t("spHour")}
            />

            <TimeSeriesChart
              title={t("level")}
              items={buckets}
              series={[
                {
                  key: "level",
                  label: t("level"),
                  color: "var(--chart-5)",
                  value: (b) => b.level,
                  format: number,
                },
              ]}
              locale={locale}
              axisKind="number"
              scaleOptions={{ zeroFloor: false, integer: true }}
              summary={levelExtent ? t("extremes", levelExtent) : undefined}
              emptyMessage={t("noMeasurements")}
              ariaLabel={levelExtent ? t("chartExtent", { metric: t("level"), ...levelExtent }) : t("level")}
            />

            <TimeSeriesChart
              title={t("carriedGold")}
              items={buckets}
              series={[
                {
                  key: "gold",
                  label: t("carriedGold"),
                  color: "var(--chart-3)",
                  value: (b) => b.gold,
                  format: number,
                },
              ]}
              locale={locale}
              axisKind="number"
              scaleOptions={{ zeroFloor: false }}
              summary={goldExtent ? t("extremes", goldExtent) : undefined}
              emptyMessage={t("noMeasurements")}
              ariaLabel={goldExtent ? t("chartExtent", { metric: t("carriedGold"), ...goldExtent }) : t("carriedGold")}
            />

            <TimeSeriesChart
              title={t("sessionActivity")}
              items={buckets}
              series={sessionSeries}
              locale={locale}
              axisKind="number"
              scaleOptions={{ zeroFloor: true, integer: true }}
              toggleable
              emptyMessage={t("noMeasurements")}
              ariaLabel={t("sessionActivity")}
            />

            <TimeSeriesChart
              title={t("ping")}
              subtitle={t("gameHostRoundTrip")}
              items={buckets}
              series={pingSeries}
              locale={locale}
              axisKind="ms"
              scaleOptions={{ zeroFloor: true }}
              summary={pingExtent ? t("extremes", pingExtent) : undefined}
              emptyMessage={t("noMeasurements")}
              ariaLabel={pingExtent ? t("chartExtent", { metric: t("ping"), ...pingExtent }) : t("ping")}
              tooltipNote={(bucket) =>
                bucket.ping_max_ms != null
                  ? t("pingCoverage", {
                      peak: formatPing(bucket.ping_max_ms, locale),
                      count: number(bucket.ping_samples),
                    })
                  : null
              }
            />
          </div>

          <details>
            <summary>{t("coverage")}</summary>
            <div className="table-scroll">
              <table>
                <thead>
                  <tr>
                    <th scope="col">{t("from")}</th>
                    <th scope="col">{t("reports")}</th>
                    {keys.map((k) => (
                      <th key={k} scope="col">{t(metrics[k])}</th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  {buckets.map((b) => (
                    <tr key={b.at}>
                      <td><time dateTime={new Date(b.at * 1000).toISOString()}>{moment(b.at)}</time></td>
                      <td>{number(b.samples)}</td>
                      {keys.map((k) => (
                        <td key={k}>{k === "ping_ms" ? formatPing(b[k], locale) : k === "xp_percent_per_hour" ? percent(b[k]) : number(b[k])}</td>
                      ))}
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </details>
        </>
      )}
    </div>
  );
}

export default function Statistics({
  id,
  mark,
}: {
  id: number;
  mark?: string;
}) {
  const locale = useLocale();
  const t = copyFor(statisticsCopy, locale);
  const [open, setOpen] = useState(false);
  return (
    <details
      className="panel"
      lang={locale}
      open={open}
      onToggle={(event) => setOpen(event.currentTarget.open)}
    >
      <summary>{t("statisticsHistory")}</summary>
      {open && (
        <HistoryCharts key={id + "/" + (mark ?? "")} id={id} initialMark={mark} />
      )}
    </details>
  );
}
