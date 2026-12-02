import { chatCategory, matchesChatSearch, type ChatFilter } from "./lib/chat-categories";
import { chatCategoryCopy, chatCopy } from "./lib/chat-copy";
import type { ReceivedChat } from "./lib/chat-crypto";
import { copyFor, useLocale } from "./lib/locale";

export type TimelineRow = ReceivedChat & { id: string; at: number; reporter?: string };

export function ChatTimeline({ rows, filter }: { rows: TimelineRow[]; filter: ChatFilter }) {
  const locale = useLocale();
  const t = copyFor(chatCopy, locale);
  const categoryName = copyFor(chatCategoryCopy, locale);
  const shown = rows.filter((row) => filter.categories.includes(chatCategory(row.type))
    && matchesChatSearch(filter.search, row.sender, row.text, row.reporter));
  if (!shown.length) {
    return <p>{t(rows.length ? "noMatches" : "noReadable")}</p>;
  }
  return <ol className="console-entries chat-messages" tabIndex={0} aria-label={t("received")}>
    {shown.map((row) => <li key={row.id}>
      <time dateTime={new Date(row.at * 1000).toISOString()}>{new Date(row.at * 1000).toLocaleString(locale)}</time>
      {row.reporter && <span>{row.reporter}</span>}
      <span className="muted" title={t("nativeChannel", { number: String(row.type) })}>{categoryName(chatCategory(row.type))}</span>
      {row.sender && <strong dir="auto">{row.sender}</strong>}
      <span className="chat-text" dir="auto">{row.text}</span>
    </li>)}
  </ol>;
}
