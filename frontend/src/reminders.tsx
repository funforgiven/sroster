import { useState } from "react";
import { Link } from "@tanstack/react-router";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Bell } from "lucide-react";
import { NavigationIcon } from "./components/navigation-icon";
import { Button } from "./components/ui/button";
import { PageTour } from "./guided-tours";
import { api, post } from "./lib/api";

const labels = {
  time: "At a time",
  level: "Reaches level",
  gold: "Gold above",
  death: "Dies",
  offline: "Goes offline",
  bot_stop: "Bot stops",
};
type Kind = keyof typeof labels;
export interface Reminder {
  id: string;
  kind: Kind;
  character: number | null;
  threshold: number | null;
  fired?: number | null;
}
type Character = { id: number; name: string; server: string };
function description(kind: Kind, value: number | null) {
  if (kind === "time" && value != null)
    return new Date(value * 1000).toLocaleString();
  if (value != null) return `${labels[kind]} ${value.toLocaleString()}`;
  return labels[kind];
}
export function ReminderFields({
  value,
  onChange,
  characters,
}: {
  value: Reminder[];
  onChange: (value: Reminder[]) => void;
  characters: Character[];
}) {
  const [kind, setKind] = useState<Kind>("time");
  const [target, setTarget] = useState("");
  const [clockTarget, setClockTarget] = useState("");
  const [amount, setAmount] = useState("");
  const [time, setTime] = useState(() => {
    const local = new Date(Date.now() + 3_600_000);
    return new Date(local.getTime() - local.getTimezoneOffset() * 60_000)
      .toISOString()
      .slice(0, 16);
  });
  const requested = kind === "time" ? clockTarget : target;
  const matched = characters.find((c) => String(c.id) === requested)?.id;
  const selected = matched ?? (kind === "time" ? null : characters[0]?.id ?? null);
  const number =
    kind === "time"
      ? new Date(time).getTime() / 1000
      : /^[0-9]+$/.test(amount.trim()) ? Number(amount) : NaN;
  const numeric = kind === "level" || kind === "gold";
  const valid =
    kind === "time"
      ? Number.isSafeInteger(number) && number > 0 && number <= 253402300799
      : selected !== null &&
        (!numeric ||
          (Number.isSafeInteger(number) &&
            number >= (kind === "level" ? 1 : 0) &&
            (kind !== "level" || number <= 255)));
  function add() {
    if (!valid || value.length >= 50) return;
    onChange([
      ...value,
      {
        id: crypto.randomUUID(),
        kind,
        character: selected,
        threshold: kind === "time" || numeric ? number : null,
      },
    ]);
    setAmount("");
  }
  return (
    <fieldset>
      <legend>Reminders</legend>
      {value.map((r) => (
        <div className="row" key={r.id}>
          <span>
            {description(r.kind, r.threshold)}
            {r.character != null &&
              " · " +
                (characters.find((c) => c.id === r.character)?.name ??
                  "Unlinked character")}
            {r.fired ? " · Delivered" : ""}
          </span>
          <Button
            type="button"
            variant="outline"
            onClick={() => onChange(value.filter((i) => i.id !== r.id))}
          >
            Remove reminder
          </Button>
        </div>
      ))}
      <div className="actions">
        <label>
          Reminder type{" "}
          <select
            value={kind}
            onChange={(e) => {
              setKind(e.target.value as Kind);
              setAmount("");
            }}
          >
            {Object.entries(labels).map(([v, text]) => (
              <option key={v} value={v}>
                {text}
              </option>
            ))}
          </select>
        </label>
        {characters.length > 0 && (
          <label>
            {kind === "time" ? "Character (optional)" : "Reminder character"}{" "}
            <select value={selected ?? ""} onChange={(e) => {
              if (kind === "time") setClockTarget(e.target.value);
              else setTarget(e.target.value);
            }}>
              {kind === "time" && <option value="">No character</option>}
              {characters.map((c) => (
                <option key={c.id} value={c.id}>{c.server} · {c.name}</option>
              ))}
            </select>
          </label>
        )}
        {kind === "time" && (
          <label>
            Local date and time{" "}
            <input
              type="datetime-local"
              value={time}
              onChange={(e) => setTime(e.target.value)}
            />
          </label>
        )}
        {numeric && selected !== null && (
          <label>
            {kind === "level" ? "Level" : "Gold"}{" "}
            <input
              inputMode="numeric"
              value={amount}
              onChange={(e) => setAmount(e.target.value)}
            />
          </label>
        )}
        <Button
          type="button"
          variant="outline"
          disabled={!valid || value.length >= 50}
          onClick={add}
        >
          Add reminder
        </Button>
      </div>
      {kind !== "time" && !characters.length && (
        <p>Link a character to use this trigger.</p>
      )}
      <p className="muted">
        Times use {Intl.DateTimeFormat().resolvedOptions().timeZone}. Each reminder fires once.
        An already reached level or gold threshold is checked on the next report.
      </p>
    </fieldset>
  );
}
interface Notification {
  id: string;
  note: string;
  title: string;
  kind: Kind;
  character: string | null;
  server: string | null;
  threshold: number | null;
  fired: number;
  read: boolean;
}
function useNotifications() {
  return useQuery({
    meta: { characterAccess: true },
    queryKey: ["notifications"],
    queryFn: () =>
      api<{ unread: number; notifications: Notification[] }>(
        "/api/notifications",
      ),
    refetchInterval: 5000,
  });
}
export function NotificationLink() {
  const query = useNotifications();
  return (
    <Link to="/notifications">
      <NavigationIcon icon={Bell} tone="gold" />
      Reminders{query.data?.unread ? ` (${query.data.unread})` : ""}
    </Link>
  );
}
export function Notifications({ csrf }: { csrf: string }) {
  const query = useNotifications();
  const client = useQueryClient();
  const read = useMutation({
    mutationFn: (n: Notification) =>
      post("/api/notifications/read", csrf, { note: n.note, id: n.id }),
    onSuccess: () => client.invalidateQueries({ queryKey: ["notifications"] }),
  });
  return (
    <>
      <h1>Notifications</h1>
      <PageTour tour="notifications" />
      {read.error && <p role="alert">{read.error.message}</p>}
      {query.isError ? (
        <p role="alert">{query.error.message}</p>
      ) : query.isPending ? (
        <p role="status">Loading notifications…</p>
      ) : query.data.notifications.length ? (
        query.data.notifications.map((n) => (
          <section key={n.note + n.id} className="panel row">
            <div>
              <h2>{n.title}</h2>
              <p>
                {description(n.kind, n.threshold)}
                {n.character && ` · ${n.server} · ${n.character}`}
              </p>
              <small>{new Date(n.fired * 1000).toLocaleString()}</small>
            </div>
            {!n.read && (
              <Button
                variant="outline"
                disabled={read.isPending}
                onClick={() => read.mutate(n)}
              >
                Mark read
              </Button>
            )}
          </section>
        ))
      ) : (
        <p>No notifications yet.</p>
      )}
    </>
  );
}
