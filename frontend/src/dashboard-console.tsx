import { botActions } from "./lib/commands";
import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { api, type Character } from "./lib/api";
import { kinds, describe, type HistoryEvent } from "./lib/history-events";
import { Button } from "./components/ui/button";

type Entry =
  | (HistoryEvent & { source: "event" })
  | {
      id: number;
      at: number;
      character: string;
      source: "command";
      kind: string;
      status: string;
    };
const actionNames: Record<string, string> = {
  ...botActions,
  sort_inventory: "Sort carried inventory",
  set_training_radius: "Set training radius",
  set_training_area: "Change training area",
  start_trace: "Trace",
  stop_trace: "Stop trace",
  set_profile: "Change profile",
};
function message(e: Entry) {
  if (e.source === "command")
    return (actionNames[e.kind] ?? e.kind) + " · " + e.status;
  const detail = describe(e);
  return (kinds[e.kind] ?? e.kind) + (detail === "—" ? "" : " · " + detail);
}

export default function DashboardConsole({
  members,
}: {
  members: Character[];
}) {
  const [selected, setSelected] = useState("");
  const [kind, setKind] = useState("all");
  const [after, setAfter] = useState("");
  const [open, setOpen] = useState(true);
  const target = members.some((c) => String(c.id) === selected) ? selected : "";
  const params = new URLSearchParams({ source: kind });
  if (target) params.set("character", target);
  if (after) params.set("after", after);
  const events = useQuery({
    queryKey: ["dashboard-console", target, kind, after],
    meta: { characterAccess: true },
    queryFn: () => api<{ events: Entry[] }>("/api/console?" + params),
    enabled: open,
    refetchInterval: open ? 5000 : false,
  });
  const rows = events.data?.events ?? [];
  return (
    <section className="panel" aria-label="Console">
      <div className="row">
        <h2>Console</h2>
        <Button
          variant="outline"
          aria-expanded={open}
          onClick={() => setOpen(!open)}
        >
          {open ? "Fold console" : "Expand console"}
        </Button>
      </div>
      {open && (
        <>
          <div className="actions">
            <label>
              Character{" "}
              <select
                value={target}
                onChange={(e) => setSelected(e.target.value)}
              >
                <option value="">All characters</option>
                {members.map((c) => (
                  <option value={c.id} key={c.id}>
                    {c.server} · {c.name}
                  </option>
                ))}
              </select>
            </label>
            <label>
              Show{" "}
              <select value={kind} onChange={(e) => setKind(e.target.value)}>
                <option value="all">Events and command activity</option>
                <option value="events">Game events</option>
                <option value="commands">Command activity</option>
              </select>
            </label>
            <Button
              variant="outline"
              disabled={!rows.length}
              onClick={() => setAfter(rows[0].at + "." + rows[0].id)}
            >
              Clear displayed entries
            </Button>
            {after && (
              <Button variant="outline" onClick={() => setAfter("")}>
                Show earlier entries
              </Button>
            )}
          </div>
          {events.error ? (
            <p role="alert">{events.error.message}</p>
          ) : events.isPending ? (
            <p role="status">Loading activity…</p>
          ) : rows.length ? (
            <ol className="console-entries" aria-label="Recent activity">
              {rows.map((e) => (
                <li key={e.id}>
                  <time dateTime={new Date(e.at * 1000).toISOString()}>
                    {new Date(e.at * 1000).toLocaleTimeString()}
                  </time>
                  <strong>{e.character}</strong> <span>{message(e)}</span>
                </li>
              ))}
            </ol>
          ) : (
            <p>No matching activity.</p>
          )}
        </>
      )}
    </section>
  );
}
