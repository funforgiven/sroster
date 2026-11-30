import { alchemyActions, botActions, tradeActions } from "./lib/commands";
import { lazy, Suspense, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { api, type Character } from "./lib/api";
import { kinds, describe, type HistoryEvent } from "./lib/history-events";
import { Button } from "./components/ui/button";
import { nativeTransitionLabels } from "./native-transition";
const GameChat = lazy(() => import("./chat"));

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
  ...tradeActions,
  ...alchemyActions,
  ...nativeTransitionLabels,
  sort_inventory: "Sort carried inventory",
  set_training_radius: "Set training radius",
  set_training_area: "Change training area",
  start_trace: "Trace",
  stop_trace: "Stop trace",
  reverse_return: "Reverse return",
  set_profile: "Change profile",
  set_auto_mastery: "Save auto leveling",
  set_protection: "Save protection settings",
  set_attack: "Save attack settings",
  set_town: "Save town settings",
  set_party: "Save party settings",
  set_training: "Save training settings",
  edit_training_area: "Save training area",
  assign_training_script: "Assign training script",
};
function message(e: Entry) {
  if (e.source === "command")
    return (actionNames[e.kind] ?? e.kind) + " · " +
      (e.kind === "reverse_return" && e.status === "done" ? "Requested in phBot" : e.status);
  const detail = describe(e);
  return (kinds[e.kind] ?? e.kind) + (detail === "—" ? "" : " · " + detail);
}

export default function DashboardConsole({
  members,
  character,
}: {
  members: Character[];
  character?: number;
}) {
  const [selected, setSelected] = useState("");
  const [kind, setKind] = useState("all");
  const [after, setAfter] = useState("");
  const [open, setOpen] = useState(true);
  const [tab, setTab] = useState<"log" | "chat">("log");
  const [chatCharacter, setChatCharacter] = useState("");
  const owners = members.filter((member) => member.access === "owner" && (character == null || member.id === character));
  const ownsSelection = owners.find((character) => String(character.id) === chatCharacter) ?? owners[0];
  const activeTab = character != null && !ownsSelection ? "log" : tab;
  const target = character == null
    ? (members.some((c) => String(c.id) === selected) ? selected : "")
    : String(character);
  const params = new URLSearchParams({ source: kind });
  if (target) params.set("character", target);
  if (after) params.set("after", after);
  const events = useQuery({
    queryKey: ["dashboard-console", target, kind, after],
    meta: { characterAccess: true },
    queryFn: () => api<{ events: Entry[] }>("/api/console?" + params),
    enabled: open && activeTab === "log",
    refetchInterval: open && activeTab === "log" ? 5000 : false,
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
        <div className="actions" role="group" aria-label="Console view">
          <Button variant="outline" aria-pressed={activeTab === "log"} onClick={() => setTab("log")}>Log</Button>
          {(character == null || ownsSelection?.id === character) && (
            <Button variant="outline" aria-pressed={activeTab === "chat"} onClick={() => setTab("chat")}>Chat</Button>
          )}
        </div>
      )}
      {open && activeTab === "chat" && (
        ownsSelection ? (
          <>
            {character == null && <label className="actions">
              Character
              <select value={ownsSelection.id} onChange={(event) => setChatCharacter(event.target.value)}>
                {owners.map((character) => (
                  <option key={character.id} value={character.id}>{character.server} · {character.name}</option>
                ))}
              </select>
            </label>}
            <Suspense fallback={<p role="status">Opening game chat…</p>}>
              <GameChat key={ownsSelection.id} character={String(ownsSelection.id)} compact />
            </Suspense>
          </>
        ) : <p>Connect one of your characters to view its chat.</p>
      )}
      {open && activeTab === "log" && (
        <>
          <div className="actions">
            {character == null && <label>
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
            </label>}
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
