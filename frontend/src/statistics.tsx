import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { api } from "./lib/api";
import { Button } from "./components/ui/button";
import type { Mark } from "./history-mark";
import { copyFor, useLocale } from "./lib/locale";
import { statisticsCopy } from "./lib/statistics-copy";
import { formatPing, formatStatistics, formatStatisticsHour } from "./lib/statistics-format";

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

function Chart({ metric, buckets }: { metric: Metric; buckets: Bucket[] }) {
  const locale = useLocale();
  const t = copyFor(statisticsCopy, locale);
  const { number, percent } = formatStatistics(locale);
  const ping = metric === "ping_ms";
  const format = ping ? (value: unknown) => formatPing(value, locale) : metric === "xp_percent_per_hour" ? percent : number;
  const values = buckets.flatMap((bucket) => {
    const value = bucket[metric];
    return value == null ? [] : [value];
  });
  const name = t(metrics[metric]);
  if (!values.length)
    return (
      <figure className="statistics-chart">
        <figcaption>{name}</figcaption>
        <p>{t("noMeasurements")}</p>
      </figure>
    );
  const low = Math.min(...values),
    high = Math.max(...values);
  const extent = { low: format(low), high: format(high) };
  const x = (index: number) =>
    4 + (index / Math.max(1, buckets.length - 1)) * 232;
  const y = (value: number) =>
    high === low ? 35 : 65 - ((value - low) / (high - low)) * 60;
  let path = "";
  let previous = false;
  for (const [index, bucket] of buckets.entries()) {
    const value = bucket[metric];
    if (value != null)
      path += (previous ? " L" : " M") + x(index) + " " + y(value);
    previous = value != null;
  }
  return (
    <figure className="statistics-chart">
      <figcaption>{name}</figcaption>
      {ping && <p>{t("gameHostRoundTrip")}</p>}
      <svg
        role="img"
        aria-label={t("chartExtent", { metric: name, ...extent })}
        viewBox="0 0 240 70"
      >
        <path
          d={path.trim()}
          fill="none"
          stroke="currentColor"
          strokeWidth="2"
        />
        {buckets.map((bucket, index) => {
          const value = bucket[metric];
          return value == null ? null : (
            <circle key={bucket.at} cx={x(index)} cy={y(value)} r="2" fill="currentColor">
              <title>
                {new Date(bucket.at * 1000).toLocaleString(locale)} · {format(value)}
                {ping && bucket.ping_max_ms != null &&
                  ` · ${t("pingCoverage", { peak: format(bucket.ping_max_ms), count: number(bucket.ping_samples) })}`}
              </title>
            </circle>
          );
        })}
      </svg>
      <small>
        {t("extremes", extent)}
      </small>
    </figure>
  );
}

export function LiveExperienceChart({ id }: { id: number }) {
  const locale = useLocale();
  const t = copyFor(statisticsCopy, locale);
  const { percent } = formatStatistics(locale);
  const timezone = Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
  const params = new URLSearchParams({ range: "today", timezone });
  const query = useQuery({
    queryKey: ["statistics", id, "today", timezone],
    meta: { characterAccess: true },
    refetchInterval: 20000,
    queryFn: () => api<Result>(`/api/characters/${id}/statistics?${params}`),
  });
  if (query.error) return <p role="alert" lang="en">{query.error.message}</p>;
  if (!query.data) return <p role="status" lang={locale}>{t("loadingToday")}</p>;
  const buckets = query.data.buckets;
  return <section className="panel" lang={locale} aria-label={t("todayRate")}>
    <Chart metric="xp_percent_per_hour" buckets={buckets} />
    <details>
      <summary>{t("hourlyRates")}</summary>
      <dl>{buckets.map(({ at, xp_percent_per_hour }) => <div key={at}>
        <dt><time dateTime={new Date(at * 1000).toISOString()}>{formatStatisticsHour(at, locale, timezone)}</time></dt>
        <dd>{percent(xp_percent_per_hour)}</dd>
      </div>)}</dl>
    </details>
  </section>;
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
  const [period, setPeriod] = useState("24h");
  const [localMark, setLocalMark] = useState(initialMark);
  const mark = markSelection ? markSelection.id : localMark;
  const changeMark = markSelection?.onChange ?? setLocalMark;
  const marks = useQuery({
    queryKey: ["history-marks"],
    meta: { characterAccess: true },
    queryFn: () => api<{ marks: Mark[] }>("/api/history/marks"),
    enabled: active,
  });
  const available =
    marks.data?.marks.filter((m) => m.characters.some((c) => c.id === id)) ??
    [];
  const query = useQuery({
    queryKey: ["statistics", id, mark ?? period],
    meta: { characterAccess: true },
    enabled: active,
    refetchInterval: active ? 20000 : false,
    queryFn: () =>
      api<Result>(
        "/api/characters/" +
          id +
          "/statistics?" +
          new URLSearchParams(mark ? { mark } : { range: period }),
      ),
  });
  return (
    <>
      <div className="actions">
        {Object.entries(ranges).map(([p, title]) => (
          <Button
            key={p}
            variant={!mark && p === period ? "default" : "outline"}
            aria-pressed={!mark && p === period}
            onClick={() => { changeMark(undefined); setPeriod(p); }}
          >
            {t(title)}
          </Button>
        ))}
        {(available.length > 0 || mark) && (
          <label>
            {t("sinceMark")}{" "}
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
      {marks.error && <p role="alert" lang="en">{marks.error.message}</p>}
      {query.error ? (
        <p role="alert" lang="en">{query.error.message}</p>
      ) : !query.data ? (
        <p role="status">{t("loadingStatistics")}</p>
      ) : (
        <>
          <p>
            {moment(query.data.start)} – {moment(query.data.end)} ·{" "}
            {t("minPerPoint", { minutes: number(query.data.bucket_seconds / 60) })}
          </p>
          <div className="statistics-charts">
            {keys.map((metric) => (
              <Chart
                key={metric}
                metric={metric}
                buckets={query.data.buckets}
              />
            ))}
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
                  {query.data.buckets.map((b) => (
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
    </>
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
