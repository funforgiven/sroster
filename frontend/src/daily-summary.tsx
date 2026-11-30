import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { Button } from "./components/ui/button";
import { api } from "./lib/api";
import { goldAmount, useTodayGold } from "./lib/gold";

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
function localDay(date: Date) {
  return [
    String(date.getFullYear()).padStart(4, "0"),
    String(date.getMonth() + 1).padStart(2, "0"),
    String(date.getDate()).padStart(2, "0"),
  ].join("-");
}
function dayOffset(day: string, offset: number) {
  const date = new Date(day + "T12:00:00");
  date.setDate(date.getDate() + offset);
  return localDay(date);
}
function number(n: number | null, digits = 0) {
  return n == null
    ? "—"
    : n.toLocaleString(undefined, { maximumFractionDigits: digits });
}
function duration(n: number | null) {
  if (n == null) return "—";
  if (n < 60) return Math.floor(n) + "s";
  const minutes = Math.floor(n / 60);
  return minutes < 60
    ? minutes + "m"
    : Math.floor(minutes / 60) + "h " + (minutes % 60) + "m";
}
const measures: [keyof Metrics, string][] = [
  ["levels_change", "Levels gained"],
  ["kills", "Kills"],
  ["deaths", "Deaths"],
  ["rare_drops", "Rare drops"],
  ["bot_seconds", "Botting time"],
];
function useDay(day: string, today: string) {
  const timezone = Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
  const params = new URLSearchParams({ date: day, timezone });
  const result = useQuery({
    meta: { characterAccess: true },
    queryKey: ["daily-summary", day, timezone],
    queryFn: () => api<Summary>("/api/history/summary?" + params),
    refetchInterval: day === today ? 15000 : false,
  });
  return { result, timezone };
}

export function CharacterGold({ id }: { id: number }) {
  const today = useTodayGold(id);
  return (
    <div>
      <dt>Gold today</dt>
      <dd>{today.isError ? "Unavailable" : goldAmount(today.data?.change)}</dd>
    </div>
  );
}

export function TodayPanel() {
  const today = localDay(new Date());
  const { result } = useDay(today, today);
  const data = result.data;
  return (
    <section className="panel" aria-label="Today">
      <h2>Today</h2>
      <div className="actions">
        <Link to="/preferences" search={{ section: "features" }}>Change what gold counts</Link>
        <Link to="/history" search={{ view: "summary" }}>Day summary</Link>
      </div>
      {result.error ? (
        <p role="alert">{result.error.message}</p>
      ) : !data ? (
        <p role="status">Loading today’s totals…</p>
      ) : (
        <>
          <dl className="gold-summary">
            {[
              ["Gold change", number(data.gold.change)],
              ["EXP gained", number(data.totals.xp_change)],
              ["Botting time", duration(data.totals.bot_seconds)],
              ["Deaths", number(data.totals.deaths)],
              ["Rare drops", number(data.totals.rare_drops)],
            ].map(([title, value]) => (
              <div key={title}>
                <dt>{title}</dt>
                <dd>{value}</dd>
              </div>
            ))}
          </dl>
          {data.gold.aggregation === "by_group" && data.gold.groups.length > 0 && (
            <dl aria-label="Gold by group" className="gold-summary">
              {data.gold.groups.map((group) => (
                <div key={group.id}>
                  <dt>{group.name}{group.server && ` · ${group.server}`}</dt>
                  <dd>{number(group.change)}</dd>
                </div>
              ))}
            </dl>
          )}
        </>
      )}
    </section>
  );
}

export function DailySummary() {
  const today = localDay(new Date());
  const [day, setDay] = useState(today);
  const { result, timezone } = useDay(day, today);
  const gold = new Map<number, number | null>(
    result.data?.gold.characters.map((row) => [row.id, row.change]),
  );
  return (
    <>
      <div className="panel actions">
        <Button variant="outline" onClick={() => setDay(dayOffset(day, -1))}>
          Day before
        </Button>
        <label>
          Summary date{" "}
          <input
            type="date"
            max={today}
            value={day}
            onChange={(e) => {
              const d = e.target.value;
              if (d && d <= today) setDay(d);
            }}
          />
        </label>
        <Button
          variant="outline"
          disabled={day >= today}
          onClick={() => setDay(dayOffset(day, 1))}
        >
          Day after
        </Button>
        <small>{timezone}</small>
      </div>
      {result.isError ? (
        <p role="alert">{result.error.message}</p>
      ) : result.isPending ? (
        <p role="status">Loading daily summary…</p>
      ) : result.data.characters.length === 0 && result.data.gold.change == null ? (
        <p>No character activity recorded for this day.</p>
      ) : (
        <>
          <div className="summary-metrics" aria-label="Fleet totals">
            <div className="panel">
              <span>Gold change</span>
              <strong>{number(result.data.gold.change)}</strong>
            </div>
            {measures.map(([key, title]) => (
              <div className="panel" key={key}>
                <span>{title}</span>
                <strong>
                  {key === "bot_seconds"
                    ? duration(result.data.totals[key])
                    : number(
                        result.data.totals[key],
                        key === "levels_change" ? 2 : 0,
                      )}
                </strong>
              </div>
            ))}
          </div>
          <div className="columns">
            {result.data.characters.map((c) => (
              <section className="panel" key={c.id}>
                <h2>
                  <Link to="/characters/$id" params={{ id: String(c.id) }}>
                    {c.name}
                  </Link>
                </h2>
                <p>
                  {c.server}
                  {c.from_level != null &&
                    c.to_level != null &&
                    ` · Level ${c.from_level} → ${c.to_level}`}
                </p>
                <dl>
                  {[
                    ["EXP change", number(c.xp_change)],
                    ["Levels gained", number(c.levels_change, 3)],
                    ...(gold.has(c.id) ? [["Gold change", number(gold.get(c.id) ?? null)]] : []),
                    ["SP change", number(c.sp_change)],
                    ["Kills", number(c.kills)],
                    ["Deaths", number(c.deaths)],
                    ["Rare drops", number(c.rare_drops)],
                    ["Botting time", duration(c.bot_seconds)],
                  ].map(([k, v]) => (
                    <div key={k}>
                      <dt>{k}</dt>
                      <dd>{v}</dd>
                    </div>
                  ))}
                </dl>
                <small>
                  {c.samples > 0 && c.first_at != null && c.last_at != null
                    ? `${c.samples.toLocaleString()} reports · ${new Date(c.first_at * 1000).toLocaleTimeString()} – ${new Date(c.last_at * 1000).toLocaleTimeString()}`
                    : "Event history only"}
                </small>
              </section>
            ))}
          </div>
        </>
      )}
    </>
  );
}
