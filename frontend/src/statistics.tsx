import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { api } from "./lib/api";
import { Button } from "./components/ui/button";
import type { Mark } from "./history-mark";

const metrics = {
  xp_percent_per_hour: "EXP % per hour",
  sp_per_hour: "SP per hour",
  level: "Level",
  gold: "Carried gold",
  kills: "Kills",
  drops: "Drops",
  rare_drops: "Rare drops",
  deaths: "Deaths",
} as const;
type Metric = keyof typeof metrics;
const keys = Object.keys(metrics) as Metric[];
type Bucket = Record<Metric, number | null> & { at: number; samples: number };
type Result = {
  start: number;
  end: number;
  bucket_seconds: number;
  buckets: Bucket[];
};
const ranges: Record<string, string> = {
  "6h": "6 hours",
  "24h": "24 hours",
  "7d": "7 days",
  "30d": "30 days",
};
const label = (n: number) =>
  n.toLocaleString(undefined, { maximumFractionDigits: 2 });
const moment = (at: number) => new Date(at * 1000).toLocaleString();

function Chart({ metric, buckets }: { metric: Metric; buckets: Bucket[] }) {
  const values = buckets.flatMap((b) =>
    b[metric] === null ? [] : [b[metric]],
  );
  const name = metrics[metric];
  const format = (n: number) => metric === "xp_percent_per_hour" ? `${label(n)}%` : label(n);
  if (!values.length)
    return (
      <figure className="statistics-chart">
        <figcaption>{name}</figcaption>
        <p>No measurements in this period.</p>
      </figure>
    );
  const low = Math.min(...values),
    high = Math.max(...values);
  const x = (index: number) =>
    4 + (index / Math.max(1, buckets.length - 1)) * 232;
  const y = (value: number) =>
    high === low ? 35 : 65 - ((value - low) / (high - low)) * 60;
  let path = "";
  let previous = false;
  for (const [index, bucket] of buckets.entries()) {
    const value = bucket[metric];
    if (value !== null)
      path += (previous ? " L" : " M") + x(index) + " " + y(value);
    previous = value !== null;
  }
  return (
    <figure className="statistics-chart">
      <figcaption>{name}</figcaption>
      <svg
        role="img"
        aria-label={name + " from " + format(low) + " to " + format(high)}
        viewBox="0 0 240 70"
      >
        <path
          d={path.trim()}
          fill="none"
          stroke="currentColor"
          strokeWidth="2"
        />
        {buckets.map(
          (bucket, index) =>
            bucket[metric] !== null && (
              <circle
                key={bucket.at}
                cx={x(index)}
                cy={y(bucket[metric])}
                r="2"
                fill="currentColor"
              >
                <title>
                  {moment(bucket.at) + " · " + format(bucket[metric])}
                </title>
              </circle>
            ),
        )}
      </svg>
      <small>
        Min {format(low)} · Max {format(high)}
      </small>
    </figure>
  );
}

export function LiveExperienceChart({ id }: { id: number }) {
  const timezone = Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
  const params = new URLSearchParams({ range: "today", timezone });
  const query = useQuery({
    queryKey: ["statistics", id, "today", timezone],
    meta: { characterAccess: true },
    refetchInterval: 20000,
    queryFn: () => api<Result>(`/api/characters/${id}/statistics?${params}`),
  });
  if (query.error) return <p role="alert">{query.error.message}</p>;
  if (!query.data) return <p role="status">Loading today’s EXP…</p>;
  const buckets = query.data.buckets;
  return <section className="panel" aria-label="Today’s experience rate">
    <Chart metric="xp_percent_per_hour" buckets={buckets} />
    <details>
      <summary>Hourly EXP rates today</summary>
      <dl>{buckets.map(({ at, xp_percent_per_hour }) => <div key={at}>
        <dt>{new Date(at * 1000).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit", timeZoneName: "short" })}</dt>
        <dd>{xp_percent_per_hour == null ? "—" : `${label(xp_percent_per_hour)}%`}</dd>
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
            {title}
          </Button>
        ))}
        {(available.length > 0 || mark) && (
          <label>
            Since mark{" "}
            <select
              value={mark ?? ""}
              onChange={(e) => changeMark(e.target.value || undefined)}
            >
              <option value="">Choose mark</option>
              {mark && !available.some((m) => m.id === mark) && (
                <option value={mark}>Selected mark</option>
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
      {marks.error && <p role="alert">{marks.error.message}</p>}
      {query.error ? (
        <p role="alert">{query.error.message}</p>
      ) : !query.data ? (
        <p role="status">Loading statistics…</p>
      ) : (
        <>
          <p>
            {moment(query.data.start)} – {moment(query.data.end)} ·{" "}
            {query.data.bucket_seconds / 60} min per point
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
            <summary>Measurements and coverage</summary>
            <div className="table-scroll">
              <table>
                <thead>
                  <tr>
                    <th>From</th>
                    <th>Reports</th>
                    {keys.map((k) => (
                      <th key={k}>{metrics[k]}</th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  {query.data.buckets.map((b) => (
                    <tr key={b.at}>
                      <td>{moment(b.at)}</td>
                      <td>{b.samples}</td>
                      {keys.map((k) => (
                        <td key={k}>{b[k] === null ? "—" : label(b[k])}</td>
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
  const [open, setOpen] = useState(false);
  return (
    <details
      className="panel"
      open={open}
      onToggle={(event) => setOpen(event.currentTarget.open)}
    >
      <summary>Statistics history</summary>
      {open && (
        <HistoryCharts key={id + "/" + (mark ?? "")} id={id} initialMark={mark} />
      )}
    </details>
  );
}
