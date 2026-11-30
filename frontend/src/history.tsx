import { useState, type FormEvent } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { api, type Party } from "./lib/api";
import { Button } from "./components/ui/button";

const kinds = {
  all: "All events",
  drops: "All drops",
  gold: "Gold",
  level_up: "Level ups",
  death: "Deaths",
  transport_death: "Transport deaths",
  attack: "Attacks",
  gm: "GMs",
  unique: "Uniques",
  alchemy: "Alchemy",
  connection: "Bot and connection",
  first_report: "First reports",
  reconnected: "Reconnects",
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
  character_id: number;
  character: string;
  server: string;
};
function describe(e: HistoryEvent): string {
  if (e.kind === "gold" && e.amount != null)
    return e.previous == null
      ? `${e.amount.toLocaleString()} gold`
      : `${e.previous.toLocaleString()} → ${e.amount.toLocaleString()} gold`;
  if (e.kind === "level_up") return `Level ${e.previous} → ${e.amount}`;
  return e.label ?? (e.amount != null ? `Model ${e.amount}` : "—");
}
export function History() {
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
      <h1>History</h1>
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
