import { lazy, Suspense, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Tabs } from "@base-ui/react/tabs";
import { api, type Character } from "./lib/api";
import { consoleCopy, consoleLogCategories } from "./lib/console-copy";
import { consoleMessage, type ConsoleEntry } from "./lib/console-events";
import { consoleLogRequest, visibleConsoleReporter } from "./lib/console-scope";
import { copyFor, useLocale } from "./lib/locale";
import { Button, buttonVariants } from "./components/ui/button";
import { ConsoleReporters } from "./console-reporters";

const ConsoleChat = lazy(() => import("./console-chat"));

type LogCategory = keyof typeof consoleLogCategories;
const logCategoryIds = Object.keys(consoleLogCategories) as LogCategory[];
const sources = [
  ["events", "sourceEvents"], ["commands", "sourceCommands"], ["log", "sourceLog"],
] as const;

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
  const events = useQuery({
    queryKey: ["dashboard-console", query],
    meta: { characterAccess: true },
    queryFn: ({ signal }) => api<{ events: ConsoleEntry[] }>("/api/console?" + query, { signal }),
    enabled: open && tab === "log",
    refetchInterval: open && tab === "log" ? 5000 : false,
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

  const log = (
    <>
      <div className="actions">
        <details className="console-filter">
          <summary>{t("show")}</summary>
          <fieldset>
            <legend>{t("sources")}</legend>
            {sources.map(([key, label]) => <label key={key}>
              <input type="checkbox" checked={shown[key]}
                onChange={(event) => { const checked = event.target.checked; setShown((state) => ({ ...state, [key]: checked })); }} />
              {t(label)}
            </label>)}
          </fieldset>
          <fieldset disabled={!shown.log}>
            <legend>{t("botLogLines")}</legend>
            {logCategoryIds.map((key) => <label key={key}>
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
        </details>
        <Button
          variant="outline"
          disabled={!rows.length || events.isError}
          onClick={() => setClearCursor(rows[0].at + "." + rows[0].id)}
        >
          {t("clear")}
        </Button>
        {after && (
          <Button variant="outline" onClick={() => setClearCursor()}>
            {t("earlier")}
          </Button>
        )}
      </div>
      {events.error ? (
        <p role="alert" lang="en">{events.error.message}</p>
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
        <p>{t("empty")}</p>
      )}
    </>
  );

  return (
    <section className="panel" lang={locale} aria-label={t("console")}>
      <div className="row">
        <h2>{t("console")}</h2>
        <Button variant="outline" aria-expanded={open} onClick={() => setOpen(!open)}>
          {t(open ? "fold" : "expand")}
        </Button>
      </div>
      {open && (
        <Tabs.Root value={tab} onValueChange={setTab}>
          <Tabs.List className="segmented" aria-label={t("view")}>
            {(["log", "chat"] as const).map((view) => (
              <Tabs.Tab key={view} value={view}
                className={buttonVariants({ variant: tab === view ? "default" : "outline" })}>
                {t(view)}
              </Tabs.Tab>
            ))}
          </Tabs.List>
          <Tabs.Panel value="log" keepMounted>
            {tab === "log" && (character == null ? (
              <ConsoleReporters members={members} reporter={logReporter} onReporter={setSelected}>{log}</ConsoleReporters>
            ) : log)}
          </Tabs.Panel>
          <Tabs.Panel value="chat" keepMounted>
            {tab === "chat" && (
              <Suspense fallback={<p role="status">{t("openingChat")}</p>}>
                <ConsoleChat key={character ?? "all"} members={members} character={character}
                  reporter={activeChatReporter} onReporter={setChatReporter} />
              </Suspense>
            )}
          </Tabs.Panel>
        </Tabs.Root>
      )}
    </section>
  );
}
