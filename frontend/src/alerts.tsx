import { useId, useRef, useState } from "react";
import { GroupAlertSettings } from "./alert-groups";
import { useQuery, useQueryClient, useMutation } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { Popover } from "@base-ui/react/popover";
import { Bell } from "lucide-react";
import { readableQueryData, api, ApiError, post } from "./lib/api";
import { alertAge, alertCopy, alertKindLabel, alertLocation, alertTitle, alertUnreadBadge, describeDeathAlert,
  disconnectAlertContent, type AlertCharacter, type AlertPosition, type DeathAlert } from "./lib/alert-copy";
import { describeConsignmentSale, describeStallSale, type ConsignmentSale, type StallSale } from "./lib/history-events";
import { Button, buttonVariants } from "./components/ui/button";
import { QuietHours } from "./quiet-hours";
import { DiscordAlerts } from "./discord-alerts";
import { PushAlerts } from "./push-alerts";
import { TelegramAlerts } from "./telegram-alerts";
import { useSession } from "./lib/session";
import { useLiveView } from "./lib/live-views";
import { useCopy, useLocale } from "./lib/locale";
import { shellCopy } from "./lib/shell-copy";
import { RequestErrorText } from "./request-error-text";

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
  characters?: AlertCharacter[] | null;
  label: string | null;
  amount: number | null;
  position?: AlertPosition | null;
  stall_sale?: StallSale | null;
  consignment_sale?: ConsignmentSale | null;
  death_summary?: DeathAlert;
};
const triggerGroups = [
  ["stopped", ["offline", "game_disconnect", "back_in_game", "login_queue", "observed_bot_stop", "no_progress", "death", "repeated_deaths", "transport_death"]],
  ["people", ["gm", "gm_message", "private_message", "attack", "hunter", "thief"]],
  ["progress", ["level_up", "unique", "alchemy", "stall_sale", "consignment_sale", "entitlement_ending"]],
  ["drops", ["rare_drop", "drop_weapons", "drop_armor", "drop_shields", "drop_accessories", "drop"]],
] as const;
const settingsKey = ["alert-settings"],
  inboxKey = ["game-alerts"];

function useAlerts() {
  const scope = useSession(false).data?.cache_scope ?? null;
  const queryKey = [...inboxKey, scope];
  const live = useLiveView({ topic: "alert_inbox" }, queryKey, scope !== null);
  return useQuery({
    meta: { characterAccess: true },
    queryKey,
    queryFn: ({ signal }) => api<{ unread: number; alerts: Alert[] }>("/api/alerts", { signal, cacheScope: scope }),
    enabled: scope !== null && !live,
    refetchInterval: scope !== null && !live ? 5000 : false,
  });
}

function useAlertRead(csrf: string) {
  const cache = useQueryClient();
  return useMutation({
    mutationFn: (id: number | "all") => post(
      id === "all" ? "/api/alerts/read-all" : `/api/alerts/${id}/read`, csrf,
    ),
    onSettled: (_, error) => {
      if (!error || (error instanceof ApiError && error.status === 404)) {
        return cache.invalidateQueries({ queryKey: inboxKey });
      }
    },
  });
}

function AlertSummary({ alert, titleId, linked = false }: { alert: Alert; titleId: string; linked?: boolean }) {
  const locale = useLocale();
  const grouped = disconnectAlertContent(alert.characters, locale);
  const title = grouped?.title ?? alertTitle(alert.kind, alert.amount, locale);
  return <>
    {linked ? <h3 id={titleId}>{title}</h3> : <strong id={titleId}>{title}</strong>}
    {grouped && <p>{grouped.parts.map((part) => linked && part.character !== null
      ? <Link key={part.character} to="/characters/$id" params={{ id: String(part.character) }}>{part.text}</Link>
      : part.text)}</p>}
  </>;
}

function AlertDetails({ alert }: { alert: Alert }) {
  const locale = useLocale();
  if (alert.consignment_sale) return <p>{describeConsignmentSale(alert.consignment_sale, locale)}</p>;
  if (alert.death_summary) return <p>{describeDeathAlert(alert.death_summary, locale)}</p>;
  return <>
    {alert.label && <p>{alert.label}</p>}
    {alert.stall_sale && <p>{describeStallSale(alert.stall_sale, locale)}</p>}
  </>;
}

export function AlertBell({ csrf, locked }: { csrf: string; locked: boolean }) {
  const copy = useCopy(shellCopy);
  const t = useCopy(alertCopy);
  const locale = useLocale();
  const [open, setOpen] = useState(false);
  const titlePrefix = useId();
  const markAll = useRef<HTMLButtonElement>(null);
  const query = useAlerts();
  const read = useAlertRead(csrf);
  const data = readableQueryData(query);
  const unread = data?.unread;
  const disabled = locked || !csrf || read.isPending;
  const markAllDisabled = disabled || !unread;
  const badge = alertUnreadBadge(unread, locale);
  const recent = data?.alerts.slice(0, 10) ?? [];
  const now = Math.floor(Date.now() / 1000);
  return <Popover.Root open={open} onOpenChange={setOpen} modal="trap-focus">
    <Popover.Trigger className={buttonVariants({ variant: "outline", className: "dashboard-tool-bell" })}
      aria-label={unread === undefined ? copy("notifications")
        : copy("unreadNotifications", { count: unread.toLocaleString(locale) })}>
      <Bell aria-hidden="true" />
      {badge && <span aria-hidden="true">{badge}</span>}
    </Popover.Trigger>
    <Popover.Portal>
      <Popover.Positioner className="alert-bell-position" side="bottom" align="end" sideOffset={8} collisionPadding={8}>
        <Popover.Popup className="alert-bell-popup" lang={locale}>
          <Popover.Title>{t("notifications")}</Popover.Title>
          <Button ref={markAll} variant="outline" className="aria-disabled:opacity-50" disabled={markAllDisabled}
            focusableWhenDisabled onClick={() => read.mutate("all")}>
            {t("markAll")}
          </Button>
          {read.error && <p role="alert"><RequestErrorText error={read.error} /></p>}
          {!data && query.error ? <p role="alert"><RequestErrorText error={query.error} /></p>
            : query.isPending ? <p role="status">{t("loading")}</p>
            : recent.length ? <ul className="alert-bell-rows">
              {recent.map((alert) => <li key={alert.id}>
                <div className="row">
                  <div><AlertSummary alert={alert} titleId={`${titlePrefix}-${alert.id}`} /></div>
                  {!alert.read && <small className="badge" data-tone="primary" data-dot>{t("unread")}</small>}
                </div>
                <AlertDetails alert={alert} />
                <small>
                  {alert.character && !alert.characters && `${alert.name} · ${alert.server} · `}
                  <time dateTime={new Date(alert.at * 1000).toISOString()}>{alertAge(alert.at, now, locale)}</time>
                </small>
                {alert.position && <p>{alertLocation(alert.position, locale)}</p>}
                {!alert.read && <Button variant="ghost" disabled={disabled} aria-describedby={`${titlePrefix}-${alert.id}`}
                  onClick={() => {
                    markAll.current?.focus({ preventScroll: true });
                    read.mutate(alert.id);
                  }}>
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
  const scope = session.data?.cache_scope ?? null;
  const key = [...settingsKey, scope];
  const live = useLiveView({ topic: "alert_settings" }, key, scope !== null);
  const [watchTerm, setWatchTerm] = useState("");
  const titlePrefix = useId();
  const markAll = useRef<HTMLButtonElement>(null);
  const settings = useQuery({
    queryKey: key,
    queryFn: ({ signal }) => api<Options>("/api/alerts/settings", { signal }),
    enabled: scope !== null && !live,
    refetchInterval: scope !== null && !live ? 10000 : false,
  });
  const inbox = useAlerts();
  const save = useMutation({
    mutationFn: (data: Settings) =>
      api<Options>("/api/alerts/settings", {
        method: "PUT",
        headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf },
        body: JSON.stringify(data),
      }),
    onSuccess: (data) => {
      if (!live) client.setQueryData<Options>(key, (current) =>
        current && current.settings.revision > data.settings.revision ? current : data);
    },
  });
  const update = () => client.invalidateQueries({ queryKey: inboxKey });
  const test = useMutation({
    mutationFn: () => post("/api/alerts/test", csrf),
    onSuccess: update,
  });
  const read = useAlertRead(csrf);
  const options = readableQueryData(settings);
  const prefs = options?.settings;
  const recent = readableQueryData(inbox);
  const terms = prefs?.watch_terms ?? [];
  const disabled = !csrf || session.data?.user?.locked === true || save.isPending;
  const markAllDisabled = disabled || read.isPending || !recent?.unread;
  return (
    <>
      <div className="page-header">
        <div>
          <h1>{t("alerts")}</h1>
        </div>
      </div>
      {!options && settings.error && <p role="alert"><RequestErrorText error={settings.error} /></p>}
      {save.error && (
        <p role="alert">
          <span><RequestErrorText error={save.error} /></span>{" "}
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
      <section className="section-band" aria-label={t("delivery")}>
        <h2 className="card-label">{t("delivery")}</h2>
        <div className="delivery-grid">
          {prefs && (
            <section className="panel stack">
              <div className="row">
                <h3>{t("inApp")}</h3>
                <label className="checkbox-option">
                  <input
                    type="checkbox"
                    aria-label={t("inApp")}
                    checked={prefs.in_app}
                    disabled={disabled}
                    onChange={(e) =>
                      save.mutate({ ...prefs, in_app: e.target.checked })
                    }
                  />
                </label>
              </div>
              <div className="actions">
                <Button
                  size="sm"
                  variant="outline"
                  disabled={disabled || !prefs.in_app || test.isPending}
                  onClick={() => test.mutate()}
                >
                  {t("sendTest")}
                </Button>
              </div>
              {test.error && <p role="alert"><RequestErrorText error={test.error} /></p>}
            </section>
          )}
          <PushAlerts />
          <DiscordAlerts />
          <TelegramAlerts csrf={csrf} activeKinds={new Set(["reminder", ...(prefs?.kinds ?? []), ...(terms.length ? ["item_watch"] : [])])} />
        </div>
      </section>
      <div className="workspace-main-side">
        <div className="stack">
          {prefs && (
            <section className="panel stack">
              <h2>{t("triggers")}</h2>
              {triggerGroups.map(([title, group]) => {
                const available = group.filter((kind) => options?.available.includes(kind));
                if (available.length === 0) return null;
                return (
                  <div className="alert-category" key={title}>
                    <h3 className="card-label">{t(title)}</h3>
                    <div className="alert-category-grid">
                      {available.map((kind) => (
                        <label key={kind}>
                          <input type="checkbox" disabled={disabled} checked={prefs.kinds.includes(kind)}
                            onChange={(event) => save.mutate({
                              ...prefs,
                              kinds: event.target.checked
                                ? [...prefs.kinds, kind]
                                : prefs.kinds.filter((selected) => selected !== kind),
                            })} />
                          {label(kind)}
                        </label>
                      ))}
                    </div>
                    {title === "people" && (prefs.kinds.includes("gm_message") || prefs.kinds.includes("private_message")) && (
                      <p className="muted">{t("messageHelp")}</p>
                    )}
                    {title === "progress" && prefs.kinds.includes("entitlement_ending") && <p className="muted">{t("entitlementHelp")}</p>}
                    {title === "progress" && prefs.kinds.includes("consignment_sale") && <p className="muted">{t("consignmentHelp")}</p>}
                    {title === "stopped" && prefs.kinds.includes("login_queue") && <p className="muted">{t("queueHelp")}</p>}
                    {title === "stopped" && prefs.kinds.includes("no_progress") && (
                      <div className="actions" style={{ marginTop: "0.5rem" }}>
                        <label>
                          {t("after")}{" "}
                          <select disabled={disabled} value={prefs.no_progress_minutes} onChange={(event) =>
                            save.mutate({ ...prefs, no_progress_minutes: Number(event.target.value) })}>
                            {options?.no_progress_options.map((minutes) => (
                              <option key={minutes} value={minutes}>
                                {t(minutes === 1 ? "minute" : "minutes", { count: minutes.toLocaleString(locale) })}
                              </option>
                            ))}
                          </select>
                        </label>
                      </div>
                    )}
                  </div>
                );
              })}
              <div className="alert-category alert-watch-list">
                <h3 className="card-label">{t("watch")}</h3>
                <p>{t("watchHelp")}</p>
                <form className="actions" onSubmit={(event) => {
                  event.preventDefault();
                  if (disabled || !watchTerm.trim()) return;
                  save.mutate({ ...prefs, watch_terms: [...terms, watchTerm] }, { onSuccess: () => setWatchTerm("") });
                }}>
                  <input aria-label={t("watchInput")} placeholder={t("watchInput")} disabled={disabled} required maxLength={120} value={watchTerm}
                    onChange={(event) => setWatchTerm(event.target.value)} />
                  <Button type="submit" variant="outline" disabled={disabled || !watchTerm.trim()}>{t("add")}</Button>
                </form>
                {terms.length > 0 && <ul className="divided-list">{terms.map((term) => <li className="list-row list-row-center" key={term}>
                  <span>{term}</span>
                  <div className="actions">
                    <Button type="button" size="sm" variant="outline" disabled={disabled} aria-label={t("removeTerm", { term })}
                      onClick={() => save.mutate({ ...prefs, watch_terms: terms.filter((saved) => saved !== term) })}>
                      {t("remove")}
                    </Button>
                  </div>
                </li>)}</ul>}
              </div>
              <div className="alert-category">
                <label className="checkbox-option">
                  <input
                    type="checkbox"
                    checked={prefs.shared}
                    disabled={disabled}
                    onChange={(e) =>
                      save.mutate({ ...prefs, shared: e.target.checked })
                    }
                  />
                  {t("shared")}
                </label>
              </div>
            </section>
          )}
          <GroupAlertSettings csrf={csrf} disabled={disabled} label={label}
            kinds={options?.available ?? []} enabled={prefs?.kinds ?? []} />
        </div>
        <div className="stack">
          <QuietHours label={label} />
          <section className="panel">
            <div className="row">
              <h2>
                {t("recent")}
                {!!recent?.unread && (
                  <> <span className="badge" data-tone="warn">{t("unreadCount", { count: recent.unread.toLocaleString(locale) })}</span></>
                )}
              </h2>
              <Button ref={markAll} size="sm" variant="outline" className="aria-disabled:opacity-50" disabled={markAllDisabled}
                focusableWhenDisabled onClick={() => read.mutate("all")}>{t("markAll")}</Button>
            </div>
            {read.error && <p role="alert"><RequestErrorText error={read.error} /></p>}
            {!recent && inbox.error ? (
              <p role="alert"><RequestErrorText error={inbox.error} /></p>
            ) : !recent ? (
              <p role="status">{t("loading")}</p>
            ) : !recent.alerts.length ? (
              <p>{t("empty")}</p>
            ) : (
              <div className="divided-list alert-recent-list">
                {recent.alerts.map((a) => (
                  <article className="alert-recent-item" key={a.id}>
                    <div>
                      <AlertSummary alert={a} titleId={`${titlePrefix}-${a.id}`} linked />
                      {a.character && !a.characters && (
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
                      <AlertDetails alert={a} />
                      {a.position && <p>{alertLocation(a.position, locale)}</p>}
                      <time dateTime={new Date(a.at * 1000).toISOString()}>
                        {new Date(a.at * 1000).toLocaleString(locale)}
                      </time>
                    </div>
                    {!a.read && (
                      <Button
                        size="sm"
                        variant="outline"
                        disabled={disabled || read.isPending}
                        aria-describedby={`${titlePrefix}-${a.id}`}
                        onClick={() => {
                          markAll.current?.focus({ preventScroll: true });
                          read.mutate(a.id);
                        }}
                      >
                        {t("markRead")}
                      </Button>
                    )}
                  </article>
                ))}
              </div>
            )}
          </section>
        </div>
      </div>
    </>
  );
}
