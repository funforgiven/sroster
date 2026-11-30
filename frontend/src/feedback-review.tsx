import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { useState } from "react";
import { Button, buttonVariants } from "./components/ui/button";
import { api } from "./lib/api";
import { feedbackCategories, type FeedbackCategory } from "./lib/feedback";
import { useSession } from "./lib/session";

type Notice = "not_configured" | "queued" | "sending" | "sent" | "failed" | "unconfirmed" | "cancelled";
type Entry = {
  id: string; created: number; category: FeedbackCategory; page: string | null;
  message: string; contact: string | null; relay_state: Notice;
};
const path = "/api/feedback/review";
const noticeLabels: Record<Notice, string> = {
  not_configured: "Inbox only", queued: "Discord notice queued", sending: "Sending Discord notice",
  sent: "Discord notice sent", failed: "Discord notice failed", unconfirmed: "Discord notice unconfirmed",
  cancelled: "Discord notice cancelled",
};

function FeedbackEntry({ entry, detail = false }: { entry: Entry; detail?: boolean }) {
  const date = new Date(entry.created * 1000);
  return <article className="panel feedback-entry">
    <h2>{feedbackCategories[entry.category]}</h2>
    <p><time dateTime={date.toISOString()}>{date.toLocaleString()}</time> · {noticeLabels[entry.relay_state]}</p>
    {entry.page && <p><strong>Page</strong> {entry.page}</p>}
    {entry.contact && <p><strong>Contact</strong> {entry.contact}</p>}
    <p className="feedback-message">{entry.message}</p>
    {!detail && <Link to="/feedback/review/$id" params={{ id: entry.id }}>Open entry</Link>}
  </article>;
}

export function FeedbackReview({ id }: { id?: string }) {
  const session = useSession();
  if (id && !/^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i.test(id)) {
    return <><h1>Feedback</h1><p role="alert">Feedback entry unavailable.</p></>;
  }
  if (session.isPending) return <p role="status">Opening feedback inbox…</p>;
  if (session.isError && !session.data) return <p role="alert">{session.error.message}</p>;
  if (!session.data?.user) return <>
    <h1>Feedback inbox</h1>
    <a className={buttonVariants()} href={id ? "/auth/login?feedback_entry=" + encodeURIComponent(id) : "/auth/login"}>
      Sign in to review feedback
    </a>
  </>;
  if (session.data.user.locked) return <><h1>Feedback inbox</h1><p>Unlock your dashboard to review feedback.</p></>;
  const scope = session.data.cache_scope ?? null;
  return id ? <EntryView key={id + scope} id={id} scope={scope} /> : <Inbox key={scope} scope={scope} />;
}

function EntryView({ id, scope }: { id: string; scope: string | null }) {
  const result = useQuery({
    queryKey: ["feedback-review", scope, id],
    queryFn: ({ signal }) => api<Entry>(path + "/" + encodeURIComponent(id), { signal }),
    refetchInterval: 15000,
  });
  return <>
    <h1>Feedback entry</h1>
    <Link to="/feedback/review">Feedback inbox</Link>
    {result.error ? <p role="alert">{result.error.message}</p> : !result.data ? <p role="status">Loading feedback…</p>
      : <FeedbackEntry entry={result.data} detail />}
  </>;
}

function Inbox({ scope }: { scope: string | null }) {
  const [offset, setOffset] = useState(0);
  const result = useQuery({
    queryKey: ["feedback-review", scope, "inbox", offset],
    queryFn: ({ signal }) => api<{ entries: Entry[]; next_offset: number | null }>(path + "?offset=" + offset, { signal }),
    refetchInterval: 15000,
  });
  const page = result.data;
  return <>
    <h1>Feedback inbox</h1>
    {result.error ? <p role="alert">{result.error.message}</p> : !page ? <p role="status">Loading feedback…</p>
      : page.entries.length ? page.entries.map((entry) => <FeedbackEntry key={entry.id} entry={entry} />)
      : <p>No feedback on this page.</p>}
    {(offset > 0 || page?.next_offset != null) && <nav className="actions" aria-label="Feedback pages">
      <Button variant="outline" disabled={!offset} onClick={() => setOffset(Math.max(0, offset - 50))}>Previous</Button>
      <Button variant="outline" disabled={page?.next_offset == null} onClick={() => {
        if (page?.next_offset != null) setOffset(page.next_offset);
      }}>Next</Button>
    </nav>}
  </>;
}
