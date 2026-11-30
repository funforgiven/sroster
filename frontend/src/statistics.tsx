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
        aria-label={name + " from " + label(low) + " to " + label(high)}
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
                  {moment(bucket.at) + " · " + label(bucket[metric])}
                </title>
              </circle>
            ),
        )}
      </svg>
      <small>
        Min {label(low)} · Max {label(high)}
      </small>
    </figure>
  );
}

function Charts({ id, initialMark }: { id: number; initialMark?: string }) {
  const [period, setPeriod] = useState(initialMark ?? "24h");
  const mark = period in ranges ? undefined : period;
  const marks = useQuery({
    queryKey: ["history-marks"],
    meta: { characterAccess: true },
    queryFn: () => api<{ marks: Mark[] }>("/api/history/marks"),
  });
  const available =
    marks.data?.marks.filter((m) => m.characters.some((c) => c.id === id)) ??
    [];
  const query = useQuery({
    queryKey: ["statistics", id, period],
    meta: { characterAccess: true },
    refetchInterval: 20000,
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
            variant={p === period ? "default" : "outline"}
            aria-pressed={p === period}
            onClick={() => setPeriod(p)}
          >
            {title}
          </Button>
        ))}
        {(available.length > 0 || mark) && (
          <label>
            Since mark{" "}
            <select
              value={mark ?? ""}
              onChange={(e) => setPeriod(e.target.value || "24h")}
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
  expanded = false,
}: {
  id: number;
  mark?: string;
  expanded?: boolean;
}) {
  const [open, setOpen] = useState(expanded);
  return (
    <details
      className="panel"
      open={open}
      onToggle={(event) => setOpen(event.currentTarget.open)}
    >
      <summary>Statistics history</summary>
      {open && (
        <Charts key={id + "/" + (mark ?? "")} id={id} initialMark={mark} />
      )}
    </details>
  );
}
