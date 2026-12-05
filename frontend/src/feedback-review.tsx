import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { useState } from "react";
import { Button, buttonVariants } from "./components/ui/button";
import { readableQueryData, api } from "./lib/api";
import { feedbackCategories, feedbackCopy, feedbackNoticeCopy, type FeedbackCategory, type FeedbackNotice } from "./lib/feedback";
import { useCopy, useLocale } from "./lib/locale";
import { useSession } from "./lib/session";
import { RequestErrorText } from "./request-error-text";

type Entry = {
  id: string; created: number; category: FeedbackCategory; page: string | null;
  message: string; contact: string | null; relay_state: FeedbackNotice;
};
const path = "/api/feedback/review";

function FeedbackEntry({ entry, detail = false }: { entry: Entry; detail?: boolean }) {
  const locale = useLocale();
  const t = useCopy(feedbackCopy);
  const category = useCopy(feedbackCategories);
  const notice = useCopy(feedbackNoticeCopy);
  const date = new Date(entry.created * 1000);
  return <article className="panel feedback-entry">
    <h2>{category(entry.category)}</h2>
    <p><time dateTime={date.toISOString()}>{date.toLocaleString(locale)}</time> · {notice(entry.relay_state)}</p>
    {entry.page && <p><strong>{t("page")}</strong> {entry.page}</p>}
    {entry.contact && <p><strong>{t("contact")}</strong> {entry.contact}</p>}
    <p className="feedback-message">{entry.message}</p>
    {!detail && <Link to="/feedback/review/$id" params={{ id: entry.id }}>{t("openEntry")}</Link>}
  </article>;
}

export function FeedbackReview({ id }: { id?: string }) {
  const t = useCopy(feedbackCopy);
  const session = useSession();
  if (id && !/^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i.test(id)) {
    return <><h1>{t("feedback")}</h1><p role="alert">{t("unavailable")}</p></>;
  }
  if (session.isPending) return <p role="status">{t("opening")}</p>;
  if (session.isError && !session.data) return <p role="alert"><RequestErrorText error={session.error} /></p>;
  if (!session.data?.user) return <>
    <h1>{t("inbox")}</h1>
    <a className={buttonVariants()} href={id ? "/auth/login?feedback_entry=" + encodeURIComponent(id) : "/auth/login"}>
      {t("signIn")}
    </a>
  </>;
  if (session.data.user.locked) return <><h1>{t("inbox")}</h1><p>{t("unlockReview")}</p></>;
  const scope = session.data.cache_scope ?? null;
  return id ? <EntryView key={id + scope} id={id} scope={scope} /> : <Inbox key={scope} scope={scope} />;
}

function EntryView({ id, scope }: { id: string; scope: string | null }) {
  const t = useCopy(feedbackCopy);
  const result = useQuery({
    queryKey: ["feedback-review", scope, id],
    queryFn: ({ signal }) => api<Entry>(path + "/" + encodeURIComponent(id), { signal }),
    refetchInterval: 15000,
  });
  const entry = readableQueryData(result);
  return <>
    <h1>{t("entry")}</h1>
    <Link to="/feedback/review">{t("inbox")}</Link>
    {!entry && result.error ? <p role="alert"><RequestErrorText error={result.error} /></p> : !entry ? <p role="status">{t("loading")}</p>
      : <FeedbackEntry entry={entry} detail />}
  </>;
}

function Inbox({ scope }: { scope: string | null }) {
  const t = useCopy(feedbackCopy);
  const [offset, setOffset] = useState(0);
  const result = useQuery({
    queryKey: ["feedback-review", scope, "inbox", offset],
    queryFn: ({ signal }) => api<{ entries: Entry[]; next_offset: number | null }>(path + "?offset=" + offset, { signal }),
    refetchInterval: 15000,
  });
  const page = readableQueryData(result);
  return <>
    <h1>{t("inbox")}</h1>
    {!page && result.error ? <p role="alert"><RequestErrorText error={result.error} /></p> : !page ? <p role="status">{t("loading")}</p>
      : page.entries.length ? page.entries.map((entry) => <FeedbackEntry key={entry.id} entry={entry} />)
      : <p>{t("empty")}</p>}
    {(offset > 0 || page?.next_offset != null) && <nav className="actions" aria-label={t("pages")}>
      <Button variant="outline" disabled={!offset} onClick={() => setOffset(Math.max(0, offset - 50))}>{t("previous")}</Button>
      <Button variant="outline" disabled={page?.next_offset == null} onClick={() => {
        if (page?.next_offset != null) setOffset(page.next_offset);
      }}>{t("next")}</Button>
    </nav>}
  </>;
}
