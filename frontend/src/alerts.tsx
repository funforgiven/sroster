import { useState } from "react";
import { useQuery, useQueryClient, useMutation } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { api, post } from "./lib/api";
import { Button } from "./components/ui/button";
import { PageTour } from "./guided-tours";
import { QuietHours } from "./quiet-hours";
import { DiscordAlerts } from "./discord-alerts";
import { PushAlerts } from "./push-alerts";
import { useSession } from "./lib/session";

type Settings = {
  revision: number;
  in_app: boolean;
  shared: boolean;
  kinds: string[];
  no_progress_minutes: number;
  watch_terms?: string[];
};
type Options = { settings: Settings; available: string[]; no_progress_options: number[] };
type Alert = {
  id: number;
  kind: string;
  at: number;
  read: boolean;
  character: number | null;
  name: string | null;
  server: string | null;
  label: string | null;
  amount: number | null;
};
const names: Record<string, string> = {
  game_disconnect: "Disconnected from the game",
  back_in_game: "Back in game",
  hunter: "Hunter or trader nearby",
  thief: "Thief nearby",
  offline: "Character offline",
  observed_bot_stop: "Bot stopped on its own",
  no_progress: "Stuck: no progress",
  level_up: "Level up",
  death: "Died",
  repeated_deaths: "Three deaths in 30 minutes",
  transport_death: "Pet or transport died",
  attack: "Attacked by a player",
  gm: "GM nearby",
  gm_message: "GM message",
  reminder: "Reminders",
  unique: "Unique spawned",
  alchemy: "Alchemy finished",
  rare_drop: "Rare equipment drop",
  drop: "Standard equipment drop",
  drop_weapons: "Weapon drop",
  drop_armor: "Armor drop",
  drop_shields: "Shield drop",
  drop_accessories: "Accessory drop",
  item_watch: "Watched item drop",
  test: "Test alert",
};
const triggerGroups = [
  ["Botting stopped", ["offline", "game_disconnect", "back_in_game", "observed_bot_stop", "no_progress", "death", "repeated_deaths", "transport_death"]],
  ["People around you", ["gm", "attack", "hunter", "thief"]],
  ["Progress and loot", ["level_up", "unique", "alchemy"]],
  ["Drops", ["rare_drop", "drop_weapons", "drop_armor", "drop_shields", "drop_accessories", "drop"]],
] as const;
const settingsKey = ["alert-settings"],
  inboxKey = ["game-alerts"];

export function Alerts({ csrf }: { csrf: string }) {
  const client = useQueryClient();
  const session = useSession();
  const [watchTerm, setWatchTerm] = useState("");
  const settings = useQuery({
    queryKey: settingsKey,
    queryFn: () => api<Options>("/api/alerts/settings"),
  });
  const inbox = useQuery({
    meta: { characterAccess: true },
    queryKey: inboxKey,
    queryFn: () => api<{ unread: number; alerts: Alert[] }>("/api/alerts"),
    refetchInterval: 5000,
  });
  const save = useMutation({
    mutationFn: (data: Settings) =>
      api<Options>("/api/alerts/settings", {
        method: "PUT",
        headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf },
        body: JSON.stringify(data),
      }),
    onSuccess: (data) => client.setQueryData(settingsKey, data),
  });
  const update = () => client.invalidateQueries({ queryKey: inboxKey });
  const test = useMutation({
    mutationFn: () => post("/api/alerts/test", csrf),
    onSuccess: update,
  });
  const read = useMutation({
    mutationFn: (id: number) => post(`/api/alerts/${id}/read`, csrf),
    onSuccess: update,
  });
  const prefs = settings.data?.settings;
  const terms = prefs?.watch_terms ?? [];
  const disabled = !csrf || session.data?.user?.locked === true || save.isPending;
  return (
    <>
      <h1>Alerts</h1>
      <PageTour tour="alerts" />
      {settings.error && <p role="alert">{settings.error.message}</p>}
      {save.error && (
        <p role="alert">
          {save.error.message}{" "}
          <Button
            variant="outline"
            onClick={() => {
              save.reset();
              void settings.refetch();
            }}
          >
            Reload settings
          </Button>
        </p>
      )}
      {prefs && (
        <section className="panel">
          <h2>Where to send alerts</h2>
          <div className="actions">
            <label>
              <input
                type="checkbox"
                checked={prefs.in_app}
                disabled={disabled}
                onChange={(e) =>
                  save.mutate({ ...prefs, in_app: e.target.checked })
                }
              />{" "}
              In the app
            </label>
            <Button
              variant="outline"
              disabled={disabled || !prefs.in_app || test.isPending}
              onClick={() => test.mutate()}
            >
              Send test alert
            </Button>
          </div>
          {test.error && <p role="alert">{test.error.message}</p>}
        </section>
      )}
      <PushAlerts />
      <DiscordAlerts />
      {prefs && (
        <section className="panel alert-settings">
          <h2>What sends an alert</h2>
          {triggerGroups.map(([title, group]) => {
            const available = group.filter((kind) => settings.data?.available.includes(kind));
            if (available.length === 0) return null;
            return <fieldset key={title} disabled={disabled}>
              <legend>{title}</legend>
              {available.map((kind) => (
                <label key={kind}>
                  <input type="checkbox" checked={prefs.kinds.includes(kind)}
                    onChange={(event) => save.mutate({
                      ...prefs,
                      kinds: event.target.checked
                        ? [...prefs.kinds, kind]
                        : prefs.kinds.filter((selected) => selected !== kind),
                    })} />
                  {names[kind]}
                </label>
              ))}
              {title === "Botting stopped" && prefs.kinds.includes("no_progress") && (
                <label>
                  No progress after{" "}
                  <select value={prefs.no_progress_minutes} onChange={(event) =>
                    save.mutate({ ...prefs, no_progress_minutes: Number(event.target.value) })}>
                    {settings.data?.no_progress_options.map((minutes) => (
                      <option key={minutes} value={minutes}>{minutes} minutes</option>
                    ))}
                  </select>
                </label>
              )}
            </fieldset>;
          })}
          <fieldset className="alert-watch-list" disabled={disabled}>
            <legend>Items on my list</legend>
            <p>Match a term against the name of a recorded drop.</p>
            <form className="actions" onSubmit={(event) => {
              event.preventDefault();
              const term = watchTerm.trim();
              if (disabled || !term) return;
              save.mutate({ ...prefs, watch_terms: [...terms, term] }, { onSuccess: () => setWatchTerm("") });
            }}>
              <label>Item name or words <input required value={watchTerm}
                onChange={(event) => setWatchTerm(event.target.value)} /></label>
              <Button type="submit" disabled={!watchTerm.trim()}>Add</Button>
            </form>
            {terms.length > 0 && <ul>{terms.map((term) => <li className="actions" key={term}>
              <span>{term}</span>
              <Button type="button" variant="outline" aria-label={`Remove ${term}`}
                onClick={() => save.mutate({ ...prefs, watch_terms: terms.filter((saved) => saved !== term) })}>
                Remove
              </Button>
            </li>)}</ul>}
          </fieldset>
          <label>
            <input
              type="checkbox"
              checked={prefs.shared}
              disabled={disabled}
              onChange={(e) =>
                save.mutate({ ...prefs, shared: e.target.checked })
              }
            />{" "}
            Include characters shared with me
          </label>
        </section>
      )}
      <QuietHours labels={names} />
      <section>
        <h2>
          Recent alerts
          {inbox.data?.unread ? ` · ${inbox.data.unread} unread` : ""}
        </h2>
        {read.error && <p role="alert">{read.error.message}</p>}
        {inbox.error ? (
          <p role="alert">{inbox.error.message}</p>
        ) : !inbox.data ? (
          <p role="status">Loading alerts…</p>
        ) : !inbox.data.alerts.length ? (
          <p>No alerts yet.</p>
        ) : (
          inbox.data.alerts.map((a) => (
            <article className="panel row" key={a.id}>
              <div>
                <h3>
                  {names[a.kind]}
                  {a.kind === "level_up" && a.amount !== null
                    ? ` · ${a.amount}`
                    : ""}
                  {a.kind === "no_progress" && a.amount !== null && ` for at least ${a.amount} min`}
                </h3>
                {a.character && (
                  <p>
                    <Link
                      to="/characters/$id"
                      params={{ id: String(a.character) }}
                    >
                      {a.name}
                    </Link>{" "}
                    · {a.server}
                  </p>
                )}
                {a.label && <p>{a.label}</p>}
                <time dateTime={new Date(a.at * 1000).toISOString()}>
                  {new Date(a.at * 1000).toLocaleString()}
                </time>
              </div>
              {!a.read && (
                <Button
                  variant="outline"
                  disabled={read.isPending}
                  onClick={() => read.mutate(a.id)}
                >
                  Mark read
                </Button>
              )}
            </article>
          ))
        )}
      </section>
    </>
  );
}
