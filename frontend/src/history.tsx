import { lazy, Suspense } from "react";
const GoldHistoryView = lazy(() => import("./gold-history"));
const DailySummary = lazy(() =>
  import("./daily-summary").then((m) => ({ default: m.DailySummary })),
);
import { useState, type FormEvent } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { api, type Party } from "./lib/api";
import { Button } from "./components/ui/button";

const kinds = {
  all: "All events",
  drops: "All drops",
  gold: "Gold",
  storage_deposit: "Personal storage deposits",
  levels: "All level ups",
  level_up: "Character level ups",
  level_down: "Character level losses",
  job_level_up: "Job level ups",
  job_level_down: "Job level losses",
  job_reset: "Job tracking reset",
  death: "Deaths",
  transport_death: "Transport deaths",
  attack: "Attacks",
  gm: "GMs",
  unique: "Uniques",
  alchemy: "Alchemy",
  connection: "Bot and connection",
  first_report: "First reports",
  reconnected: "Publisher reconnects",
  game_disconnect: "Game disconnects",
  back_in_game: "Back in game",
  hunter: "Nearby hunters or traders",
  thief: "Nearby thieves",
  offline: "Character offline",
  observed_bot_stop: "Uncommanded bot stops",
  bot_start: "Bot starts",
  bot_stop: "Bot stops",
  drop: "Item drops",
  rare_drop: "Rare drops",
};
type HistoryEvent = {
  id: number;
  at: number;
  kind: keyof typeof kinds;
  label: string | null;
  amount: number | null;
  previous: number | null;
  elapsed_seconds: number | null;
  character_id: number;
  character: string;
  server: string;
};
function describe(e: HistoryEvent): string {
  if (e.kind === "storage_deposit" && e.amount != null)
    return e.amount.toLocaleString() + " gold deposited";
  if (e.kind === "gold" && e.amount != null)
    return e.previous == null
      ? `${e.amount.toLocaleString()} gold`
      : `${e.previous.toLocaleString()} → ${e.amount.toLocaleString()} gold`;
  if (
    ["level_up", "level_down", "job_level_up", "job_level_down"].includes(
      e.kind,
    )
  ) {
    const label = e.kind.startsWith("job_") ? "Job level" : "Level";
    const elapsed = e.elapsed_seconds;
    const duration =
      elapsed == null
        ? ""
        : elapsed < 60
          ? ` · ${elapsed}s`
          : ` · ${Math.floor(elapsed / 3600)}h ${Math.floor((elapsed % 3600) / 60)}m`;
    return `${label} ${e.previous} → ${e.amount}${duration}`;
  }
  return e.label ?? (e.amount != null ? `Model ${e.amount}` : "—");
}
export function History() {
  const [view, setView] = useState("Events");
  return (
    <>
      <h1>History</h1>
      <div className="actions history-views" aria-label="History views">
        {["Events", "Gold", "Daily summary"].map((label) => (
          <Button
            key={label}
            variant={view === label ? "default" : "outline"}
            aria-pressed={view === label}
            onClick={() => setView(label)}
          >
            {label}
          </Button>
        ))}
      </div>
      {view === "Gold" ? (
        <Suspense fallback={<p role="status">Loading gold history…</p>}>
          <GoldHistoryView />
        </Suspense>
      ) : view === "Daily summary" ? (
        <Suspense fallback={<p role="status">Loading daily summary…</p>}>
          <DailySummary />
        </Suspense>
      ) : (
        <EventHistory />
      )}
    </>
  );
}

function EventHistory() {
  const [range, setRange] = useState("7d");
  const [kind, setKind] = useState("all");
  const [character, setCharacter] = useState("");
  const [text, setText] = useState("");
  const [q, setQ] = useState("");
  const [pages, setPages] = useState<string[]>([]);
  const cursor = pages[pages.length - 1];
  const params = new URLSearchParams({ range, kind, q });
  if (character) params.set("character", character);
  if (cursor) params.set("before", cursor);
  const history = useQuery({
    meta: { characterAccess: true },
    queryKey: ["history", range, kind, character, q, cursor ?? ""],
    queryFn: () =>
      api<{ events: HistoryEvent[]; next: string | null }>(
        "/api/history?" + params,
      ),
    refetchInterval: cursor ? false : 10000,
  });
  const party = useQuery({
    queryKey: ["party"],
    queryFn: () => api<Party>("/api/party"),
  });
  function search(e: FormEvent) {
    e.preventDefault();
    setQ(text.trim());
    setPages([]);
  }
  return (
    <>
      <form className="panel actions" onSubmit={search}>
        <label>
          Period{" "}
          <select
            value={range}
            onChange={(e) => {
              setRange(e.target.value);
              setPages([]);
            }}
          >
            <option value="24h">24 hours</option>
            <option value="7d">7 days</option>
            <option value="30d">30 days</option>
            <option value="all">All time</option>
          </select>
        </label>
        <label>
          Event{" "}
          <select
            value={kind}
            onChange={(e) => {
              setKind(e.target.value);
              setPages([]);
            }}
          >
            {Object.entries(kinds).map(([v, label]) => (
              <option key={v} value={v}>
                {label}
              </option>
            ))}
          </select>
        </label>
        <label>
          Character{" "}
          <select
            value={character}
            onChange={(e) => {
              setCharacter(e.target.value);
              setPages([]);
            }}
          >
            <option value="">All characters</option>
            {party.data?.members.map((c) => (
              <option key={c.id} value={c.id}>
                {c.server} · {c.name}
              </option>
            ))}
          </select>
        </label>
        <label>
          Search events{" "}
          <input
            type="search"
            maxLength={120}
            value={text}
            onChange={(e) => setText(e.target.value)}
          />
        </label>
        <Button type="submit">Search</Button>
      </form>
      {history.isError ? (
        <p role="alert">{history.error.message}</p>
      ) : history.isPending ? (
        <p role="status">Loading history…</p>
      ) : history.data.events.length ? (
        <div className="panel table-scroll">
          <table>
            <thead>
              <tr>
                <th>When</th>
                <th>Character</th>
                <th>Event</th>
                <th>Details</th>
              </tr>
            </thead>
            <tbody>
              {history.data.events.map((e) => (
                <tr key={e.id}>
                  <td>{new Date(e.at * 1000).toLocaleString()}</td>
                  <td>
                    <Link
                      to="/characters/$id"
                      params={{ id: String(e.character_id) }}
                    >
                      {e.character}
                    </Link>
                    <br />
                    <small>{e.server}</small>
                  </td>
                  <td>{kinds[e.kind]}</td>
                  <td>{describe(e)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      ) : (
        <p>No matching events.</p>
      )}
      {(pages.length > 0 || history.data?.next) && (
        <nav className="actions" aria-label="History pages">
          <Button
            variant="outline"
            disabled={!pages.length}
            onClick={() => setPages(pages.slice(0, -1))}
          >
            Newer
          </Button>
          <Button
            variant="outline"
            disabled={!history.data?.next}
            onClick={() => {
              if (history.data?.next) setPages([...pages, history.data.next]);
            }}
          >
            Older
          </Button>
        </nav>
      )}
    </>
  );
}
