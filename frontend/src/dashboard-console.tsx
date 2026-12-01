import { lazy, Suspense, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { api, type Character } from "./lib/api";
import { consoleCopy, consoleLogCategories } from "./lib/console-copy";
import { consoleMessage, type ConsoleEntry } from "./lib/console-events";
import { copyFor, useLocale } from "./lib/locale";
import { Button } from "./components/ui/button";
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
    queryFn: () => api<{ events: ConsoleEntry[] }>("/api/console?" + params),
    enabled: open && tab === "log",
    refetchInterval: open && tab === "log" ? 5000 : false,
  });
  const rows = events.data?.events ?? [];
  return (
    <section className="panel" lang={locale} aria-label={t("console")}>
      <div className="row">
        <h2>{t("console")}</h2>
        <Button
          variant="outline"
          aria-expanded={open}
          onClick={() => setOpen(!open)}
        >
          {t(open ? "fold" : "expand")}
        </Button>
      </div>
      {open && (
        <div className="actions" role="group" aria-label={t("view")}>
          <Button variant="outline" aria-pressed={tab === "log"} onClick={() => setTab("log")}>{t("log")}</Button>
          <Button variant="outline" aria-pressed={tab === "chat"} onClick={() => setTab("chat")}>{t("chat")}</Button>
        </div>
      )}
      {open && tab === "chat" && (
        <Suspense fallback={<p role="status">{t("openingChat")}</p>}>
          <ConsoleChat key={character ?? "all"} members={members} character={character}
            reporter={chatReporter} onReporter={setChatReporter} />
        </Suspense>
      )}
      {open && tab === "log" && (
        <>
          <div className="actions">
            {character == null && <label>
              {t("character")}{" "}
              <select
                value={target}
                onChange={(e) => setSelected(e.target.value)}
              >
                <option value="">{t("allCharacters")}</option>
                {members.map((c) => (
                  <option value={c.id} key={c.id}>
                    {c.server} · {c.name}
                  </option>
                ))}
              </select>
            </label>}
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
              disabled={!rows.length}
              onClick={() => setAfter(rows[0].at + "." + rows[0].id)}
            >
              {t("clear")}
            </Button>
            {after && (
              <Button variant="outline" onClick={() => setAfter("")}>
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
      )}
    </section>
  );
}
