import { lazy, Suspense, useEffect, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Popover } from "@base-ui/react/popover";
import { Tabs } from "@base-ui/react/tabs";
import { ChevronDown, ChevronUp, SlidersHorizontal } from "lucide-react";
import { api, type Character } from "./lib/api";
import { consoleCopy, consoleLogCategories } from "./lib/console-copy";
import { consoleMessage, type ConsoleEntry } from "./lib/console-events";
import { consoleLogRequest, visibleConsoleReporter } from "./lib/console-scope";
import { copyFor, useLocale } from "./lib/locale";
import { useSession } from "./lib/session";
import { Button, buttonVariants } from "./components/ui/button";
import { ConsoleReporters } from "./console-reporters";
import { RequestErrorText } from "./request-error-text";

const ConsoleChat = lazy(() => import("./console-chat"));

type LogCategory = keyof typeof consoleLogCategories;
const logCategoryIds = Object.keys(consoleLogCategories) as LogCategory[];
const sources = [
  ["events", "sourceEvents"], ["commands", "sourceCommands"], ["log", "sourceLog"],
] as const;

const consoleKey = (scope: string | null, query: string) => ["dashboard-console", scope, query] as const;
type ConsoleResult = { events: ConsoleEntry[] };

function useConsoleStream(scope: string | null, query: string, enabled: boolean) {
  const client = useQueryClient();
  const connection = enabled && scope ? JSON.stringify([scope, query]) : null;
  const [live, setLive] = useState<string | null>(null);

  useEffect(() => {
    if (!connection || !scope) return;
    const key = consoleKey(scope, query);
    const url = new URL("/api/console/live?" + query, location.href);
    url.protocol = location.protocol === "https:" ? "wss:" : "ws:";
    let socket: WebSocket | undefined;
    let retry: ReturnType<typeof setTimeout>;
    let delay = 750;

    function disconnect() {
      clearTimeout(retry);
      const previous = socket;
      socket = undefined;
      previous?.close();
    }

    function connect() {
      if (socket || document.hidden) return;
      const current = new WebSocket(url);
      socket = current;
      current.onmessage = ({ data }) => {
        if (socket !== current) return;
        let value: ConsoleResult;
        try { value = JSON.parse(data); } catch { return; }
        if (!Array.isArray(value?.events)) return;
        delay = 750;
        void client.cancelQueries({ queryKey: key, exact: true });
        client.setQueryData(key, value);
        setLive(connection);
      };
      current.onclose = ({ code }) => {
        if (socket !== current) return;
        socket = undefined;
        setLive(null);
        if (code === 1008) {
          void client.resetQueries({ queryKey: key, exact: true });
          return;
        }
        retry = setTimeout(connect, delay);
        delay = Math.min(15_000, delay * 2);
      };
    }

    function visibility() {
      if (document.hidden) {
        disconnect();
        setLive(null);
      } else connect();
    }
    document.addEventListener("visibilitychange", visibility);
    connect();
    return () => {
      document.removeEventListener("visibilitychange", visibility);
      disconnect();
      setLive(null);
    };
  }, [client, connection, query, scope]);
  return connection !== null && live === connection;
}

export default function DashboardConsole({
  members,
  character,
}: {
  members: Character[];
  character?: number;
}) {
  const locale = useLocale();
  const t = copyFor(consoleCopy, locale);
  const categoryName = copyFor(consoleLogCategories, locale);
  const [selected, setSelected] = useState("");
  const [shown, setShown] = useState({ events: true, commands: true, log: false });
  const [categories, setCategories] = useState(() => new Set(logCategoryIds));
  const [cleared, setCleared] = useState(() => new Map<string, string>());
  const [open, setOpen] = useState(true);
  const [tab, setTab] = useState<"log" | "chat">("log");
  const [chatReporter, setChatReporter] = useState("");
  const logReporter = visibleConsoleReporter(members, selected);
  const activeChatReporter = visibleConsoleReporter(members, chatReporter);
  if (selected !== logReporter) setSelected(logReporter);
  if (chatReporter !== activeChatReporter) setChatReporter(activeChatReporter);
  const { scope, after, query } = consoleLogRequest(
    character == null ? logReporter : String(character), shown, categories, cleared,
  );
  const sessionScope = useSession().data?.cache_scope ?? null;
  const observing = !!sessionScope && open && tab === "log";
  const live = useConsoleStream(sessionScope, query, observing);
  const events = useQuery({
    queryKey: consoleKey(sessionScope, query),
    meta: { characterAccess: true },
    queryFn: ({ signal }) => api<ConsoleResult>("/api/console?" + query, { signal }),
    enabled: observing && !live,
    refetchInterval: observing && !live ? (shown.log && categories.size ? 1500 : 5000) : false,
  });
  const rows = events.data?.events ?? [];

  function setClearCursor(cursor?: string) {
    setCleared((previous) => {
      const next = new Map(previous);
      if (cursor) next.set(scope, cursor);
      else next.delete(scope);
      return next;
    });
  }

  const logTools = (
    <div className="actions">
      <Popover.Root>
        <Popover.Trigger className={buttonVariants({ variant: "outline", size: "sm" })}>
          <SlidersHorizontal aria-hidden="true" />
          {t("show")}
        </Popover.Trigger>
        <Popover.Portal>
          <Popover.Positioner className="layout-popover-position" side="bottom" align="end" sideOffset={6} collisionPadding={8}>
            <Popover.Popup className="layout-popover-popup console-popover-popup" lang={locale}>
              <fieldset>
                <legend>{t("sources")}</legend>
                {sources.map(([key, label]) => <label key={key} className="checkbox-option">
                  <input type="checkbox" checked={shown[key]}
                    onChange={(event) => { const checked = event.target.checked; setShown((state) => ({ ...state, [key]: checked })); }} />
                  {t(label)}
                </label>)}
              </fieldset>
              <fieldset disabled={!shown.log}>
                <legend>{t("botLogLines")}</legend>
                {logCategoryIds.map((key) => <label key={key} className="checkbox-option">
                  <input type="checkbox" checked={categories.has(key)} onChange={(event) => {
                    const checked = event.target.checked;
                    setCategories((previous) => {
                      const next = new Set(previous);
                      if (checked) next.add(key);
                      else next.delete(key);
                      return next;
                    });
                  }} />
                  {categoryName(key)}
                </label>)}
              </fieldset>
              {shown.log && <p className="muted">{t("optIn")}</p>}
            </Popover.Popup>
          </Popover.Positioner>
        </Popover.Portal>
      </Popover.Root>
      <Button
        variant="outline"
        size="sm"
        disabled={!rows.length || events.isError}
        onClick={() => setClearCursor(rows[0].at + "." + rows[0].id)}
      >
        {t("clear")}
      </Button>
      {after && (
        <Button variant="outline" size="sm" onClick={() => setClearCursor()}>
          {t("earlier")}
        </Button>
      )}
    </div>
  );

  const log = (
    <>
      {events.error ? (
        <p role="alert"><RequestErrorText error={events.error} /></p>
      ) : events.isPending ? (
        <p role="status">{t("loading")}</p>
      ) : rows.length ? (
        <ol className="console-entries" aria-label={t("recent")}>
          {rows.map((e) => (
            <li key={e.id}>
              <time dateTime={new Date(e.at * 1000).toISOString()} title={e.source === "log" ? t("observed") : undefined}>
                {new Date(e.at * 1000).toLocaleTimeString(locale)}
              </time>
              {e.source === "log" && <span className="muted">{t("sourceLog")}</span>}
              <strong>{e.character}</strong> <span>{consoleMessage(e, locale)}</span>
            </li>
          ))}
        </ol>
      ) : (
        <p className="muted">{t("empty")}</p>
      )}
    </>
  );

  return (
    <section className="panel" lang={locale} aria-label={t("console")}>
      <Tabs.Root value={tab} onValueChange={setTab} className="stack">
        <div className="row console-card-head">
          <div className="actions">
            <h2>{t("console")}</h2>
            {open && (
              <Tabs.List className="segmented" aria-label={t("view")}>
                {(["log", "chat"] as const).map((view) => (
                  <Tabs.Tab key={view} value={view}
                    className={buttonVariants({ variant: tab === view ? "default" : "outline", size: "sm" })}>
                    {t(view)}
                  </Tabs.Tab>
                ))}
              </Tabs.List>
            )}
          </div>
          <div className="actions">
            {open && tab === "log" && logTools}
            <Button variant="outline" size="icon-sm" aria-expanded={open} aria-label={t(open ? "fold" : "expand")}
              title={t(open ? "fold" : "expand")} onClick={() => setOpen(!open)}>
              {open ? <ChevronDown aria-hidden="true" /> : <ChevronUp aria-hidden="true" />}
            </Button>
          </div>
        </div>
        {open && (
          <>
            <Tabs.Panel value="log" keepMounted>
              {tab === "log" && (character == null ? (
                <ConsoleReporters members={members} reporter={logReporter} onReporter={setSelected}>{log}</ConsoleReporters>
              ) : log)}
            </Tabs.Panel>
            <Tabs.Panel value="chat" keepMounted>
              {tab === "chat" && (
                <Suspense fallback={<p role="status">{t("openingChat")}</p>}>
                  <ConsoleChat key={character ?? "all"} members={members} character={character}
                    reporter={activeChatReporter} onReporter={setChatReporter} scope={sessionScope} />
                </Suspense>
              )}
            </Tabs.Panel>
          </>
        )}
      </Tabs.Root>
    </section>
  );
}
