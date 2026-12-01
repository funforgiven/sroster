import { alchemyActions, botActions, tradeActions } from "./lib/commands";
import { lazy, Suspense, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { api, type Character } from "./lib/api";
import { describe, eventKindLabel, type HistoryEvent } from "./lib/history-events";
import { useLocale, type Locale } from "./lib/locale";
import { Button } from "./components/ui/button";
import { nativeTransitionLabels } from "./native-transition";
const ConsoleChat = lazy(() => import("./console-chat"));

type Entry =
  | (HistoryEvent & { source: "event" })
  | { id: number; at: number; character: string; source: "log"; kind: string;
      category: string; amount: number | null; x: number | null; y: number | null;
      label: string | null; sp?: number; version?: string; python_version?: string }
  | {
      id: number;
      at: number;
      character: string;
      source: "command";
      kind: string;
      status: string;
    };

const logCategories = {
  experience: "Experience", gold: "Gold", walking: "Walking", skills: "Skill and mastery level ups",
  town: "Return to town", notifications: "Notifications", plugins: "Plugins", other: "Everything else",
};
type LogCategory = keyof typeof logCategories;
const sources = { events: "Sroster events", commands: "Commands", log: "phBot log" };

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
  set_pet: "Save pet settings",
  set_quest_options: "Save quest options",
  edit_quest_rules: "Save quest rules",
  set_town: "Save town settings",
  set_party: "Save party settings",
  set_training: "Save training settings",
  set_trace: "Save trace settings",
  edit_training_area: "Save training area",
  assign_training_script: "Assign phBot script",
};
function message(e: Entry, locale: Locale) {
  if (e.source === "log") {
    if (e.kind === "walk") return `Walking to ${e.x}, ${e.y}`;
    if (e.kind === "gold_pickup") return `Picked up ${e.amount?.toLocaleString(locale)} gold`;
    if (e.kind === "gold_deposit") return `Stored ${e.amount?.toLocaleString(locale)} gold`;
    if (e.kind === "experience_gain") return `Gained ${e.amount?.toLocaleString(locale)} EXP and ${e.sp?.toLocaleString(locale)} SP`;
    if (e.kind === "character_level_up") return "Character leveled up";
    if (e.kind === "mastery_level_up") return `${e.label ?? "Mastery"} reached level ${e.amount}`;
    if (e.kind === "skill_level_up") return `${e.label ?? "Skill"} leveled up`;
    if (e.kind === "return_to_town_plugin") return "Returning to town at a plugin’s request";
    if (e.kind === "town_loaded") return "Town automation loaded";
    if (e.kind === "plugin_loaded") return `${e.label ?? "Plugin"} v${e.version} loaded (Python ${e.python_version})`;
    if (e.kind === "plugin_connected") return `${e.label ?? "Plugin"} connected for this character`;
    return logCategories[e.category as LogCategory] ?? "phBot log";
  }
  if (e.source === "command")
    return (actionNames[e.kind] ?? e.kind) + " · " +
      (e.kind === "reverse_return" && e.status === "done" ? "Requested in phBot" : e.status);
  const detail = describe(e, locale);
  return eventKindLabel(e.kind, locale) + (detail === "—" ? "" : " · " + detail);
}

export default function DashboardConsole({
  members,
  character,
}: {
  members: Character[];
  character?: number;
}) {
  const locale = useLocale();
  const [selected, setSelected] = useState("");
  const [shown, setShown] = useState({ events: true, commands: true, log: false });
  const [categories, setCategories] = useState(() => new Set(Object.keys(logCategories) as LogCategory[]));
  const [after, setAfter] = useState("");
  const [open, setOpen] = useState(true);
  const [tab, setTab] = useState<"log" | "chat">("log");
  const [chatReporter, setChatReporter] = useState("");
  const target = character == null
    ? (members.some((c) => String(c.id) === selected) ? selected : "")
    : String(character);
  const source = shown.events ? (shown.commands ? "all" : "events") : shown.commands ? "commands" : "log";
  const params = new URLSearchParams({ source });
  if (shown.log || source === "log") params.set("log_categories", shown.log ? [...categories].sort().join(",") : "");
  if (target) params.set("character", target);
  if (after) params.set("after", after);
  const events = useQuery({
    queryKey: ["dashboard-console", params.toString()],
    meta: { characterAccess: true },
    queryFn: () => api<{ events: Entry[] }>("/api/console?" + params),
    enabled: open && tab === "log",
    refetchInterval: open && tab === "log" ? 5000 : false,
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
          <Button variant="outline" aria-pressed={tab === "log"} onClick={() => setTab("log")}>Log</Button>
          <Button variant="outline" aria-pressed={tab === "chat"} onClick={() => setTab("chat")}>Chat</Button>
        </div>
      )}
      {open && tab === "chat" && (
        <Suspense fallback={<p role="status">Opening Console Chat…</p>}>
          <ConsoleChat key={character ?? "all"} members={members} character={character}
            reporter={chatReporter} onReporter={setChatReporter} />
        </Suspense>
      )}
      {open && tab === "log" && (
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
            <details className="console-filter">
              <summary>Show</summary>
              <fieldset>
                <legend>Console sources</legend>
                {(Object.keys(sources) as (keyof typeof sources)[]).map((key) => <label key={key}>
                  <input type="checkbox" checked={shown[key]}
                    onChange={(event) => { const checked = event.target.checked; setShown((state) => ({ ...state, [key]: checked })); }} />
                  {sources[key]}
                </label>)}
              </fieldset>
              <fieldset disabled={!shown.log}>
                <legend>phBot log lines</legend>
                {(Object.keys(logCategories) as LogCategory[]).map((key) => <label key={key}>
                  <input type="checkbox" checked={categories.has(key)} onChange={(event) => {
                    const checked = event.target.checked;
                    setCategories((previous) => {
                      const next = new Set(previous);
                      if (checked) next.add(key);
                      else next.delete(key);
                      return next;
                    });
                  }} />
                  {logCategories[key]}
                </label>)}
              </fieldset>
              {shown.log && <p className="muted">Opted-in publishers send recognized phBot log entries.</p>}
            </details>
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
            <p role="alert" lang="en">{events.error.message}</p>
          ) : events.isPending ? (
            <p role="status">Loading activity…</p>
          ) : rows.length ? (
            <ol className="console-entries" aria-label="Recent activity">
              {rows.map((e) => (
                <li key={e.id}>
                  <time lang={locale} dateTime={new Date(e.at * 1000).toISOString()} title={e.source === "log" ? "Observed by the publisher" : undefined}>
                    {new Date(e.at * 1000).toLocaleTimeString(locale)}
                  </time>
                  {e.source === "log" && <span className="muted">phBot log</span>}
                  <strong>{e.character}</strong> <span lang={e.source === "event" ? locale : "en"}>{message(e, locale)}</span>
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
