import { useState } from "react";
import { GroupAlertSettings } from "./alert-groups";
import { useQuery, useQueryClient, useMutation } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { Popover } from "@base-ui/react/popover";
import { Bell } from "lucide-react";
import { api, post } from "./lib/api";
import { alertAge, alertCopy, alertKindLabel, alertLocation, alertTitle, type AlertPosition } from "./lib/alert-copy";
import { describeStallSale, type StallSale } from "./lib/history-events";
import { Button, buttonVariants } from "./components/ui/button";
import { PageTour } from "./guided-tours";
import { QuietHours } from "./quiet-hours";
import { DiscordAlerts } from "./discord-alerts";
import { PushAlerts } from "./push-alerts";
import { useSession } from "./lib/session";
import { useCopy, useLocale } from "./lib/locale";
import { shellCopy } from "./lib/shell-copy";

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
  position?: AlertPosition | null;
  stall_sale?: StallSale | null;
};
const triggerGroups = [
  ["stopped", ["offline", "game_disconnect", "back_in_game", "observed_bot_stop", "no_progress", "death", "repeated_deaths", "transport_death"]],
  ["people", ["gm", "gm_message", "private_message", "attack", "hunter", "thief"]],
  ["progress", ["level_up", "unique", "alchemy", "stall_sale", "entitlement_ending"]],
  ["drops", ["rare_drop", "drop_weapons", "drop_armor", "drop_shields", "drop_accessories", "drop"]],
] as const;
const settingsKey = ["alert-settings"],
  inboxKey = ["game-alerts"];

function useAlerts() {
  return useQuery({
    meta: { characterAccess: true },
    queryKey: inboxKey,
    queryFn: () => api<{ unread: number; alerts: Alert[] }>("/api/alerts"),
    refetchInterval: 5000,
  });
}

function useAlertRead(csrf: string) {
  const cache = useQueryClient();
  return useMutation({
    mutationFn: (id: number | "all") => post(
      id === "all" ? "/api/alerts/read-all" : `/api/alerts/${id}/read`, csrf,
    ),
    onSuccess: () => cache.invalidateQueries({ queryKey: inboxKey }),
  });
}

export function AlertBell({ csrf, locked }: { csrf: string; locked: boolean }) {
  const copy = useCopy(shellCopy);
  const t = useCopy(alertCopy);
  const locale = useLocale();
  const [open, setOpen] = useState(false);
  const query = useAlerts();
  const read = useAlertRead(csrf);
  const unread = query.data?.unread;
  const disabled = locked || !csrf || read.isPending;
  const recent = query.data?.alerts.slice(0, 10) ?? [];
  const now = Math.floor(Date.now() / 1000);
  return <Popover.Root open={open} onOpenChange={setOpen} modal="trap-focus">
    <Popover.Trigger className={buttonVariants({ variant: "outline", className: "dashboard-tool-bell" })}
      aria-label={unread === undefined ? copy("notifications")
        : copy("unreadNotifications", { count: unread.toLocaleString(locale) })}>
      <Bell aria-hidden="true" />
      {!!unread && <span aria-hidden="true">{unread > 99 ? "99+" : unread}</span>}
    </Popover.Trigger>
    <Popover.Portal>
      <Popover.Positioner className="alert-bell-position" side="bottom" align="end" sideOffset={8} collisionPadding={8}>
        <Popover.Popup className="alert-bell-popup" lang={locale}>
          <Popover.Title>{t("notifications")}</Popover.Title>
          <Button variant="outline" disabled={disabled || !unread} onClick={() => read.mutate("all")}>
            {t("markAll")}
          </Button>
          {read.error && <p role="alert" lang="en">{read.error.message}</p>}
          {query.error ? <p role="alert" lang="en">{query.error.message}</p>
            : query.isPending ? <p role="status">{t("loading")}</p>
            : recent.length ? <ul className="alert-bell-rows">
              {recent.map((alert) => <li key={alert.id}>
                <div className="row">
                  <strong>{alertTitle(alert.kind, alert.amount, locale)}</strong>
                  {!alert.read && <small>{t("unread")}</small>}
                </div>
                {alert.label && <p>{alert.label}</p>}
                {alert.stall_sale && <p>{describeStallSale(alert.stall_sale, locale)}</p>}
                <small>
                  {alert.character && `${alert.name} · ${alert.server} · `}
                  <time dateTime={new Date(alert.at * 1000).toISOString()}>{alertAge(alert.at, now, locale)}</time>
                </small>
                {alert.position && <p>{alertLocation(alert.position, locale)}</p>}
                {!alert.read && <Button variant="ghost" disabled={disabled} onClick={() => read.mutate(alert.id)}>
                  {t("markRead")}
                </Button>}
              </li>)}
            </ul> : <p>{t("empty")}</p>}
          <div className="row">
            <Link to="/alerts" onClick={() => setOpen(false)}>{t("allAlerts")}</Link>
            <Popover.Close className={buttonVariants({ variant: "ghost" })}>{t("close")}</Popover.Close>
          </div>
        </Popover.Popup>
      </Popover.Positioner>
    </Popover.Portal>
  </Popover.Root>;
}

export function Alerts({ csrf }: { csrf: string }) {
  const t = useCopy(alertCopy);
  const locale = useLocale();
  const label = (kind: string) => alertKindLabel(kind, locale);
  const client = useQueryClient();
  const session = useSession();
  const [watchTerm, setWatchTerm] = useState("");
  const settings = useQuery({
    queryKey: settingsKey,
    queryFn: () => api<Options>("/api/alerts/settings"),
  });
  const inbox = useAlerts();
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
  const read = useAlertRead(csrf);
  const prefs = settings.data?.settings;
  const terms = prefs?.watch_terms ?? [];
  const disabled = !csrf || session.data?.user?.locked === true || save.isPending;
  return (
    <>
      <h1>{t("alerts")}</h1>
      <PageTour tour="alerts" />
      {settings.error && <p role="alert" lang="en">{settings.error.message}</p>}
      {save.error && (
        <p role="alert">
          <span lang="en">{save.error.message}</span>{" "}
          <Button
            variant="outline"
            onClick={() => {
              save.reset();
              void settings.refetch();
            }}
          >
            {t("reload")}
          </Button>
        </p>
      )}
      {prefs && (
        <section className="panel">
          <h2>{t("delivery")}</h2>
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
              {t("inApp")}
            </label>
            <Button
              variant="outline"
              disabled={disabled || !prefs.in_app || test.isPending}
              onClick={() => test.mutate()}
            >
              {t("sendTest")}
            </Button>
          </div>
          {test.error && <p role="alert" lang="en">{test.error.message}</p>}
        </section>
      )}
      <PushAlerts />
      <DiscordAlerts />
      {prefs && (
        <section className="panel alert-settings">
          <h2>{t("triggers")}</h2>
          {triggerGroups.map(([title, group]) => {
            const available = group.filter((kind) => settings.data?.available.includes(kind));
            if (available.length === 0) return null;
            return <fieldset key={title} disabled={disabled}>
              <legend>{t(title)}</legend>
              {available.map((kind) => (
                <label key={kind}>
                  <input type="checkbox" checked={prefs.kinds.includes(kind)}
                    onChange={(event) => save.mutate({
                      ...prefs,
                      kinds: event.target.checked
                        ? [...prefs.kinds, kind]
                        : prefs.kinds.filter((selected) => selected !== kind),
                    })} />
                  {label(kind)}
                </label>
              ))}
              {title === "people" && (prefs.kinds.includes("gm_message") || prefs.kinds.includes("private_message")) && (
                <p>{t("messageHelp")}</p>
              )}
              {title === "progress" && prefs.kinds.includes("entitlement_ending") && <p>{t("entitlementHelp")}</p>}
              {title === "stopped" && prefs.kinds.includes("no_progress") && (
                <label>
                  {t("after")}{" "}
                  <select value={prefs.no_progress_minutes} onChange={(event) =>
                    save.mutate({ ...prefs, no_progress_minutes: Number(event.target.value) })}>
                    {settings.data?.no_progress_options.map((minutes) => (
                      <option key={minutes} value={minutes}>{t("minutes", { count: minutes.toLocaleString(locale) })}</option>
                    ))}
                  </select>
                </label>
              )}
            </fieldset>;
          })}
          <fieldset className="alert-watch-list" disabled={disabled}>
            <legend>{t("watch")}</legend>
            <p>{t("watchHelp")}</p>
            <form className="actions" onSubmit={(event) => {
              event.preventDefault();
              const term = watchTerm.trim();
              if (disabled || !term) return;
              save.mutate({ ...prefs, watch_terms: [...terms, term] }, { onSuccess: () => setWatchTerm("") });
            }}>
              <label>{t("watchInput")} <input required value={watchTerm}
                onChange={(event) => setWatchTerm(event.target.value)} /></label>
              <Button type="submit" disabled={!watchTerm.trim()}>{t("add")}</Button>
            </form>
            {terms.length > 0 && <ul>{terms.map((term) => <li className="actions" key={term}>
              <span>{term}</span>
              <Button type="button" variant="outline" aria-label={t("removeTerm", { term })}
                onClick={() => save.mutate({ ...prefs, watch_terms: terms.filter((saved) => saved !== term) })}>
                {t("remove")}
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
            {t("shared")}
          </label>
        </section>
      )}
      <QuietHours label={label} />
      <section>
        <div className="row">
          <h2>{t("recent")}{inbox.data?.unread
            ? ` · ${t("unreadCount", { count: inbox.data.unread.toLocaleString(locale) })}` : ""}</h2>
          <Button variant="outline" disabled={disabled || read.isPending || !inbox.data?.unread}
            onClick={() => read.mutate("all")}>{t("markAll")}</Button>
        </div>
        {read.error && <p role="alert" lang="en">{read.error.message}</p>}
        {inbox.error ? (
          <p role="alert" lang="en">{inbox.error.message}</p>
        ) : !inbox.data ? (
          <p role="status">{t("loading")}</p>
        ) : !inbox.data.alerts.length ? (
          <p>{t("empty")}</p>
        ) : (
          inbox.data.alerts.map((a) => (
            <article className="panel row" key={a.id}>
              <div>
                <h3>{alertTitle(a.kind, a.amount, locale)}</h3>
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
                {a.stall_sale && <p>{describeStallSale(a.stall_sale, locale)}</p>}
                {a.position && <p>{alertLocation(a.position, locale)}</p>}
                <time dateTime={new Date(a.at * 1000).toISOString()}>
                  {new Date(a.at * 1000).toLocaleString(locale)}
                </time>
              </div>
              {!a.read && (
                <Button
                  variant="outline"
                  disabled={disabled || read.isPending}
                  onClick={() => read.mutate(a.id)}
                >
                  {t("markRead")}
                </Button>
              )}
            </article>
          ))
        )}
      </section>
      <GroupAlertSettings csrf={csrf} disabled={disabled} label={label}
        kinds={settings.data?.available ?? []} enabled={prefs?.kinds ?? []} />
    </>
  );
}
