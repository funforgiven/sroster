import { chatCategories, chatCategory, matchesChatSearch, type ChatFilter } from "./lib/chat-categories";
import type { ReceivedChat } from "./lib/chat-crypto";

export type TimelineRow = ReceivedChat & { id: string; at: number; reporter?: string };

export function ChatTimeline({ rows, filter }: { rows: TimelineRow[]; filter: ChatFilter }) {
  const shown = rows.filter((row) => filter.categories.includes(chatCategory(row.type))
    && matchesChatSearch(filter.search, row.sender, row.text, row.reporter));
  if (!shown.length) {
    return <p>{rows.length ? "No messages match the current filters." : "No readable messages yet."}</p>;
  }
  return <ol className="console-entries chat-messages" aria-label="Received game chat">
    {shown.map((row) => <li key={row.id}>
      <time dateTime={new Date(row.at * 1000).toISOString()}>{new Date(row.at * 1000).toLocaleString()}</time>
      {row.reporter && <span>{row.reporter}</span>}
      <span className="muted" title={`Native channel ${row.type}`}>{chatCategories[chatCategory(row.type)]}</span>
      {row.sender && <strong>{row.sender}</strong>}
      <span className="chat-text">{row.text}</span>
    </li>)}
  </ol>;
}
