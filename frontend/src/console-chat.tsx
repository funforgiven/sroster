import { lazy, Suspense } from "react";
import { useQuery } from "@tanstack/react-query";
import { api, type Character } from "./lib/api";
import { matchesChatSearch } from "./lib/chat-categories";
import { chatCopy } from "./lib/chat-copy";
import { copyFor, useLocale } from "./lib/locale";
import { ChatFilterControls, useChatDisplay } from "./chat-filters";

const GameChat = lazy(() => import("./chat"));
const ConsoleInbox = lazy(() => import("./console-inbox"));

type Announcement = {
  id: number;
  at: number;
  server: string;
  name: string;
  reporters: { id: number; name: string }[];
};

function UniqueAnnouncements({ character, search }: { character?: number; search: string }) {
  const locale = useLocale();
  const t = copyFor(chatCopy, locale);
  const path = character === undefined ? "/api/console/uniques" : `/api/console/uniques?character=${character}`;
  const query = useQuery({
    queryKey: ["console-uniques", character ?? "all"],
    queryFn: () => api<{ announcements: Announcement[] }>(path),
    meta: { characterAccess: true },
    refetchInterval: 5000,
  });
  const shown = query.data?.announcements.filter((row) => matchesChatSearch(
    search, row.name, row.server, ...row.reporters.map((reporter) => reporter.name),
  )) ?? [];
  return <section aria-label={t("uniques")}>
    <h3>{t("uniques")}</h3>
    {query.error ? <p role="alert" lang="en">{query.error.message}</p>
      : query.isPending ? <p role="status">{t("loadingUniques")}</p>
      : shown.length ? <ol className="console-entries">
        {shown.map(({ id, at, server, name, reporters }) => <li key={id}>
          <time dateTime={new Date(at * 1000).toISOString()}>{new Date(at * 1000).toLocaleTimeString(locale)}</time>
          <strong>{name}</strong>
          <span>{server}</span>
          <span title={reporters.map((reporter) => reporter.name).join(", ")}>
            {reporters.length === 1 ? t("seenBy", { name: reporters[0].name })
              : t("seenByMany", { count: reporters.length.toLocaleString(locale) })}
          </span>
        </li>)}
      </ol> : <p>{t(search.trim() ? "noMatchingUniques" : "noUniques")}</p>}
  </section>;
}

export default function ConsoleChat({ members, character, reporter, onReporter }: {
  members: Character[]; character?: number; reporter: string; onReporter: (reporter: string) => void;
}) {
  const locale = useLocale();
  const t = copyFor(chatCopy, locale);
  const display = useChatDisplay();
  const selected = members.find((member) => character === undefined
    ? String(member.id) === reporter : member.id === character);
  return <div className="stack" lang={locale}>
    {character === undefined && <label className="actions">
      {t("character")}
      <select value={selected?.id ?? ""} onChange={(event) => onReporter(event.target.value)}>
        <option value="">{t("allCharacters")}</option>
        {members.map((member) => <option key={member.id} value={member.id}>
          {member.server} · {member.name}
        </option>)}
      </select>
    </label>}
    <ChatFilterControls display={display} />
    {display.filter.categories.includes("unique") &&
      <UniqueAnnouncements character={character ?? selected?.id} search={display.filter.search} />}
    {selected?.access === "owner" ? (
      <Suspense fallback={<p role="status">{t("openingGameChat")}</p>}>
        <GameChat key={selected.id} character={String(selected.id)} compact filter={display.filter} />
      </Suspense>
    ) : character === undefined && !selected && members.some((member) => member.access === "owner") ? (
      <Suspense fallback={<p role="status">{t("openingGameChat")}</p>}>
        <ConsoleInbox filter={display.filter} onReporter={onReporter} />
      </Suspense>
    ) : <p>{t("ownerOnly")}</p>}
  </div>;
}
