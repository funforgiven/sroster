import { botActions } from "./lib/commands";
import { useEffect, useState, type FormEvent } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api } from "./lib/api";
import { useSession } from "./lib/session";
import { RequestErrorText } from "./request-error-text";

interface Target {
  id: number;
  name: string;
  server: string;
}
interface Schedule {
  id: string;
  revision: number;
  character: number | null;
  all_owned: boolean;
  available: boolean;
  action: string;
  time: string;
  days: number[];
  timezone: string;
  enabled: boolean;
  next_at: number | null;
  last_at: number | null;
  last_count: number | null;
}
type Draft = Pick<
  Schedule,
  "id" | "revision" | "action" | "time" | "days" | "timezone" | "enabled"
> & { target: string };
const weekdays = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const presets: Record<string, number[]> = {
  "Every day": [1, 2, 3, 4, 5, 6, 7],
  Weekdays: [1, 2, 3, 4, 5],
  Weekends: [6, 7],
};
const actions: Record<string, string> = botActions;
const browserZone = Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
const browserClock = new Intl.DateTimeFormat(undefined, {
  hour: "numeric",
  minute: "2-digit",
  timeZone: browserZone,
});
function blank(): Draft {
  return {
    id: crypto.randomUUID(),
    revision: 0,
    action: "return_to_town",
    time: "00:00",
    timezone: browserZone,
    days: [...presets["Every day"]],
    enabled: true,
    target: "all",
  };
}
function fromSchedule(s: Schedule): Draft {
  return {
    id: s.id,
    revision: s.revision,
    action: s.action,
    time: s.time,
    days: s.days,
    timezone: s.timezone,
    enabled: s.enabled,
    target: s.all_owned
      ? "all"
      : s.character === null
        ? ""
        : String(s.character),
  };
}
function recurrence(days: number[]) {
  return (
    Object.entries(presets).find(
      ([, list]) => list.join() === days.join(),
    )?.[0] ?? days.map((d) => weekdays[d - 1]).join(", ")
  );
}
function when(at: number, timezone: string) {
  return new Intl.DateTimeFormat(undefined, {
    timeZone: timezone,
    weekday: "short",
    hour: "2-digit",
    minute: "2-digit",
    month: "short",
    day: "numeric",
  }).format(at * 1000);
}

function LocalClock() {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const timer = window.setTimeout(
      () => setNow(Date.now()),
      60000 - (Date.now() % 60000),
    );
    return () => window.clearTimeout(timer);
  }, [now]);
  return (
    <p>
      Your time: {browserClock.format(now)} ({browserZone})
    </p>
  );
}

interface ScheduleReceipt {
  id: string;
  name: string;
  server: string;
  action: string;
  status: string;
}

function ScheduleReceipts({ id, at }: { id: string; at: number }) {
  const result = useQuery({
    meta: { characterAccess: true },
    queryKey: ["schedule-receipts", id, at],
    queryFn: () =>
      api<{ at: number | null; commands: ScheduleReceipt[] }>(
        `/api/schedules/${id}/receipts`,
      ),
    refetchInterval: 5000,
  });
  if (result.isError) return <p role="alert"><RequestErrorText error={result.error} /></p>;
  if (!result.data || result.data.at !== at)
    return <p role="status">Loading results…</p>;
  if (result.data.commands.length === 0)
    return <p>No command results available for this run.</p>;
  return (
    <ul aria-label="Command results">
      {result.data.commands.map((command) => (
        <li key={command.id}>
          {command.server} · {command.name} — {actions[command.action]} (
          {command.status})
        </li>
      ))}
    </ul>
  );
}

export function Schedules({ csrf }: { csrf: string }) {
  const [draft, setDraft] = useState<Draft>(blank);
  const [expanded, setExpanded] = useState<string | null>(null);
  const client = useQueryClient();
  const session = useSession();
  const canWrite = !!csrf && !session.data?.user?.locked;
  const [notice, setNotice] = useState("");
  const result = useQuery({
    meta: { characterAccess: true },
    queryKey: ["schedules"],
    queryFn: ({ signal }) =>
      api<{ schedules: Schedule[]; characters: Target[] }>("/api/schedules", { signal }),
    refetchInterval: 10000,
  });
  const headers = { "Content-Type": "application/json", "X-CSRF-Token": csrf };
  const change = useMutation({
    mutationFn: async (
      action:
        { kind: "save"; data: Draft }
        | { kind: "toggle"; data: Schedule }
        | { kind: "delete"; data: Schedule },
    ) => {
      const { data } = action;
      if (action.kind === "delete") {
        await api(`/api/schedules/${data.id}?revision=${data.revision}`, {
          method: "DELETE",
          headers,
        });
        return "Schedule removed.";
      }
      if (action.kind === "toggle") {
        await api(`/api/schedules/${data.id}`, {
          method: "PATCH",
          headers,
          body: JSON.stringify({ revision: data.revision, enabled: !data.enabled }),
        });
        return data.enabled ? "Schedule paused." : "Schedule resumed.";
      }
      const d = action.data;
      await api(`/api/schedules/${d.id}`, {
        method: "PUT",
        headers,
        body: JSON.stringify({
          revision: d.revision,
          scope: d.target === "all" ? "all_owned" : "character",
          character: d.target === "all" ? null : Number(d.target),
          action: d.action,
          time: d.time,
          days: d.days,
          timezone: d.timezone,
          enabled: d.enabled,
        }),
      });
      return d.revision ? "Schedule updated." : "Schedule added.";
    },
    onSuccess: async (message, action) => {
      setNotice(message);
      if (action.data.id === draft.id) setDraft(blank());
      await client.invalidateQueries({ queryKey: ["schedules"] });
    },
    onError: () => client.invalidateQueries({ queryKey: ["schedules"] }),
  });
  function patch(values: Partial<Draft>) {
    setDraft((d) => ({ ...d, ...values }));
    setNotice("");
  }
  const targetAllowed = draft.target === "all" || (!result.isError
    && result.data?.characters.some((target) => String(target.id) === draft.target) === true);
  function submit(e: FormEvent) {
    e.preventDefault();
    if (canWrite && targetAllowed && !change.isPending && draft.days.length)
      change.mutate({ kind: "save", data: draft });
  }
  const preset =
    Object.keys(presets).find((p) => presets[p].join() === draft.days.join()) ??
    "Custom";
  return (
    <>
      <div className="page-header">
        <div>
          <h1>Schedules</h1>
          <p>Start, stop, or send characters to town at set times.</p>
        </div>
      </div>
      <div className="workspace-form-list">
        <form onSubmit={submit} className="panel stack">
          <h2>{draft.revision ? "Edit schedule" : "New schedule"}</h2>
          <label>
            Who
            <select
              value={targetAllowed ? draft.target : ""}
              required
              onChange={(e) => patch({ target: e.target.value })}
            >
              <option value="">Choose a target</option>
              <option value="all">Every owned character</option>
              {result.data?.characters.map((c) => (
                <option key={c.id} value={String(c.id)}>
                  {c.server} · {c.name}
                </option>
              ))}
            </select>
          </label>
          {draft.target && !targetAllowed && result.isSuccess &&
            <p role="status">Choose a character you have permission to control.</p>}
          <label>
            What
            <select
              value={draft.action}
              onChange={(e) => patch({ action: e.target.value })}
            >
              {Object.entries(actions).map(([k, name]) => (
                <option key={k} value={k}>
                  {name}
                </option>
              ))}
            </select>
          </label>
          <div className="schedule-form-pair">
            <label>
              At
              <input
                type="text"
                pattern="([01][0-9]|2[0-3]):[0-5][0-9]"
                placeholder="HH:MM"
                title="24-hour time, HH:MM"
                maxLength={5}
                required
                value={draft.time}
                onChange={(e) => patch({ time: e.target.value })}
              />
            </label>
            <label>
              On
              <select
                value={preset}
                onChange={(e) => {
                  if (presets[e.target.value])
                    patch({ days: [...presets[e.target.value]] });
                }}
              >
                {Object.keys(presets).map((name) => (
                  <option key={name}>{name}</option>
                ))}
                <option disabled>Custom</option>
              </select>
            </label>
          </div>
          <div className="schedule-day-pills" role="group" aria-label="Repeat days">
            {weekdays.map((day, i) => (
              <label className="schedule-day-pill" key={day}>
                <input
                  type="checkbox"
                  checked={draft.days.includes(i + 1)}
                  onChange={(e) =>
                    patch({
                      days: e.target.checked
                        ? [...draft.days, i + 1].sort((a, b) => a - b)
                        : draft.days.filter((d) => d !== i + 1),
                    })
                  }
                />
                <span>{day}</span>
              </label>
            ))}
          </div>
          <label>
            Time zone
            <input
              required
              maxLength={100}
              value={draft.timezone}
              onChange={(e) => patch({ timezone: e.target.value })}
            />
          </label>
          <LocalClock />
          <label className="checkbox-option">
            <input
              type="checkbox"
              checked={draft.enabled}
              onChange={(e) => patch({ enabled: e.target.checked })}
            />
            Enabled
          </label>
          <div className="actions">
            <Button
              type="submit"
              disabled={!canWrite || change.isPending || !targetAllowed || !draft.days.length}
            >
              {draft.revision ? "Save changes" : "Add schedule"}
            </Button>
            {draft.revision > 0 && (
              <Button
                type="button"
                variant="outline"
                onClick={() => setDraft(blank())}
              >
                Cancel edit
              </Button>
            )}
          </div>
          {notice && <p role="status">{notice}</p>}
          {change.error && <p role="alert"><RequestErrorText error={change.error} /></p>}
        </form>
        <section className="panel" aria-labelledby="schedules-list-heading">
          <div className="row">
            <h2 id="schedules-list-heading">
              My schedules{" "}
              {result.data && (
                <span className="badge">{result.data.schedules.length}</span>
              )}
            </h2>
          </div>
          {result.isError ? (
            <p role="alert"><RequestErrorText error={result.error} /></p>
          ) : result.isPending ? (
            <p role="status">Loading schedules…</p>
          ) : !result.data.schedules.length ? (
            <p>No schedules yet.</p>
          ) : (
            <div className="divided-list">
              {result.data.schedules.map((s) => {
                const c = result.data.characters.find(
                  (c) => c.id === s.character,
                );
                const name = s.all_owned
                  ? "Every owned character"
                  : c
                    ? `${c.server} · ${c.name}`
                    : "Character unavailable";
                return (
                  <article className="stack" key={s.id}>
                    <div className="row">
                      <div>
                        <div className="actions">
                          <strong>{actions[s.action]}</strong>
                          <span className="badge" data-tone={s.enabled ? "ok" : undefined}>
                            {s.enabled ? "Enabled" : "Paused"}
                          </span>
                        </div>
                        <p className="schedule-item-meta">
                          {name} · {s.time} {recurrence(s.days)} · {s.timezone}
                          {s.next_at !== null && ` · Next ${when(s.next_at, s.timezone)}`}
                        </p>
                        <p className={s.last_at !== null ? "schedule-item-run" : "schedule-item-meta"}>
                          {s.last_at === null
                            ? "Not run yet"
                            : `Last run ${when(s.last_at, s.timezone)} · ${s.last_count} queued`}
                        </p>
                      </div>
                      <div className="actions">
                        {s.last_at !== null && s.available && (
                          <Button
                            size="sm"
                            variant="ghost"
                            aria-expanded={expanded === s.id}
                            onClick={() =>
                              setExpanded(expanded === s.id ? null : s.id)
                            }
                          >
                            {expanded === s.id ? "Hide results" : "Results"}
                          </Button>
                        )}
                        <Button
                          size="sm"
                          variant="outline"
                          disabled={!canWrite || !s.available || change.isPending}
                          onClick={() => {
                            setDraft(fromSchedule(s));
                            setNotice("");
                          }}
                        >
                          Edit
                        </Button>
                        <Button
                          size="sm"
                          variant="outline"
                          disabled={!canWrite || (!s.enabled && !s.available) || change.isPending}
                          onClick={() =>
                            change.mutate({ kind: "toggle", data: s })
                          }
                        >
                          {s.enabled ? "Pause" : "Resume"}
                        </Button>
                        <Button
                          size="sm"
                          variant="ghost"
                          disabled={!canWrite || change.isPending}
                          onClick={() =>
                            change.mutate({ kind: "delete", data: s })
                          }
                        >
                          Remove
                        </Button>
                      </div>
                    </div>
                    {expanded === s.id && s.last_at !== null && s.available && (
                      <ScheduleReceipts id={s.id} at={s.last_at} />
                    )}
                  </article>
                );
              })}
            </div>
          )}
        </section>
      </div>
    </>
  );
}
