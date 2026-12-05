import { lazy, Suspense } from "react";
import { useQuery } from "@tanstack/react-query";
import { readableQueryData, api, type Character } from "./lib/api";
import { matchesChatSearch } from "./lib/chat-categories";
import { chatCopy } from "./lib/chat-copy";
import { useLiveView } from "./lib/live-views";
import { copyFor, useLocale } from "./lib/locale";
import { ChatFilterControls, useChatDisplay } from "./chat-filters";
import { ConsoleReporters } from "./console-reporters";
import { RequestErrorText } from "./request-error-text";

const GameChat = lazy(() => import("./chat"));
const ConsoleInbox = lazy(() => import("./console-inbox"));

type Announcement = {
  id: number;
  at: number;
  server: string;
  name: string;
  reporters: { id: number; name: string }[];
};

function UniqueAnnouncements({ character, search, scope }: { character?: number; search: string; scope: string | null }) {
  const locale = useLocale();
  const t = copyFor(chatCopy, locale);
  const queryKey = ["console-uniques", scope, character ?? null] as const;
  const live = useLiveView({ topic: "console_uniques", character: character ?? null }, queryKey, scope !== null);
  const path = character === undefined ? "/api/console/uniques" : `/api/console/uniques?character=${character}`;
  const query = useQuery({
    queryKey,
    queryFn: ({ signal }) => api<{ announcements: Announcement[] }>(path, { signal, cacheScope: scope }),
    enabled: scope !== null && !live,
    meta: { characterAccess: true },
    refetchInterval: scope !== null && !live ? 5000 : false,
  });
  const shown = readableQueryData(query)?.announcements.filter((row) => matchesChatSearch(
    search, row.name, row.server, ...row.reporters.map((reporter) => reporter.name),
  )) ?? [];
  return <section aria-label={t("uniques")}>
    <h3>{t("uniques")}</h3>
    {!shown && query.error ? <p role="alert"><RequestErrorText error={query.error} /></p>
      : query.isPending ? <p role="status">{t("loadingUniques")}</p>
      : shown.length ? <ol className="console-entries" tabIndex={0} aria-label={t("uniques")}>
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

export default function ConsoleChat({ members, character, reporter, onReporter, scope }: {
  members: Character[]; character?: number; reporter: string; onReporter: (reporter: string) => void;
  scope: string | null;
}) {
  const locale = useLocale();
  const t = copyFor(chatCopy, locale);
  const display = useChatDisplay();
  const selected = members.find((member) => character === undefined
    ? String(member.id) === reporter : member.id === character);
  const contents = <div className="stack" lang={locale}>
    <ChatFilterControls display={display} />
    {display.filter.categories.includes("unique") &&
      <UniqueAnnouncements character={character ?? selected?.id} search={display.filter.search} scope={scope} />}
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
  return character === undefined
    ? <ConsoleReporters members={members} reporter={reporter} onReporter={onReporter}>{contents}</ConsoleReporters>
    : contents;
}
