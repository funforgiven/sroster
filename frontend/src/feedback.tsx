import { Dialog } from "@base-ui/react/dialog";
import { useMutation, useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { useRef, useState } from "react";
import { Button } from "./components/ui/button";
import { api, post } from "./lib/api";
import { feedbackCategories, feedbackCopy, type FeedbackCategory } from "./lib/feedback";
import { useCopy, useLocale } from "./lib/locale";
import { RequestErrorText } from "./request-error-text";

type Info = { can_review: boolean; discord_notices: boolean };
type Submission = { category: FeedbackCategory; page: string; message: string; contact: string };
type Receipt = { id: string; created: number };
const categoryIds = Object.keys(feedbackCategories) as FeedbackCategory[];

export function FeedbackControls({ page, csrf, scope, locked }: {
  page: string; csrf: string; scope: string | null; locked: boolean;
}) {
  const t = useCopy(feedbackCopy);
  const categoryLabel = useCopy(feedbackCategories);
  const locale = useLocale();
  const info = useQuery({
    queryKey: ["feedback-info", scope],
    queryFn: ({ signal }) => api<Info>("/api/feedback/info", { signal }),
    staleTime: 30000,
  });
  const [open, setOpen] = useState(false);
  const [category, setCategory] = useState<FeedbackCategory | "">("");
  const [route, setRoute] = useState("");
  const [message, setMessage] = useState("");
  const [contact, setContact] = useState("");
  const attempt = useRef<{ id: string; key: string } | null>(null);
  const send = useMutation({
    mutationFn: (submission: Submission & { request_id: string }) =>
      post<Receipt>("/api/feedback", csrf, submission),
  });
  const messageLength = Array.from(message).length;
  const ready = !locked && !!csrf && !send.isPending && category !== ""
    && Array.from(message.trim()).length >= 10 && messageLength <= 2000;

  return <div className="feedback-actions">
    {info.data?.can_review && <Link to="/feedback/review">{t("inbox")}</Link>}
    <Dialog.Root open={open} disablePointerDismissal onOpenChange={(next) => {
      if (send.isPending) return;
      if (next) {
        send.reset();
        attempt.current = null;
        setCategory("");
        setRoute(Array.from(page).slice(0, 240).join(""));
        setMessage("");
        setContact("");
      }
      setOpen(next);
    }}>
      <Dialog.Trigger render={<Button variant="outline" />}>{t("feedback")}</Dialog.Trigger>
      <Dialog.Portal>
        <Dialog.Backdrop className="pin-backdrop" />
        <Dialog.Popup className="panel pin-dialog feedback-dialog">
          <Dialog.Title>{t("send")}</Dialog.Title>
          {send.data ? <>
            <Dialog.Description role="status">{t("received")}</Dialog.Description>
            <Dialog.Close render={<Button variant="outline" autoFocus />}>{t("close")}</Dialog.Close>
          </> : <>
            <Dialog.Description>
              {t("intro")}
              {info.data?.discord_notices && <> {t("discord")}</>}
            </Dialog.Description>
            {locked && <p role="status">{t("unlockSend")}</p>}
            <form className="stack" onSubmit={(event) => {
              event.preventDefault();
              if (!ready || !category) return;
              const submission = { category, page: route.trim(), message: message.trim(), contact: contact.trim() };
              const key = JSON.stringify(submission);
              if (attempt.current?.key !== key) attempt.current = { id: crypto.randomUUID(), key };
              send.mutate({ ...submission, request_id: attempt.current.id });
            }}>
              <fieldset className="feedback-fields" disabled={locked || send.isPending}>
                <label>
                  {t("category")}
                  <select required value={category}
                    onChange={(event) => setCategory(event.target.value as FeedbackCategory | "")}>
                    <option value="">{t("choose")}</option>
                    {categoryIds.map((value) => (
                      <option value={value} key={value}>{categoryLabel(value)}</option>
                    ))}
                  </select>
                </label>
                <label>
                  {t("whichPage")}
                  <input value={route} maxLength={240} onChange={(event) => setRoute(event.target.value)} />
                </label>
                <label>
                  {t("message")}
                  <textarea required rows={5} aria-describedby="feedback-length" aria-invalid={messageLength > 2000 || undefined}
                    value={message} onChange={(event) => setMessage(event.target.value)} />
                </label>
                <p id="feedback-length" className="muted">{t("length", {
                  count: messageLength.toLocaleString(locale), limit: (2000).toLocaleString(locale), minimum: (10).toLocaleString(locale),
                })}</p>
                <label>
                  {t("contactOptional")}
                  <input value={contact} maxLength={160} placeholder={t("contactPlaceholder")}
                    onChange={(event) => setContact(event.target.value)} />
                </label>
              </fieldset>
              {send.error && <p role="alert"><RequestErrorText error={send.error} /></p>}
              <div className="actions">
                <Dialog.Close render={<Button type="button" variant="outline" disabled={send.isPending} />}>{t("cancel")}</Dialog.Close>
                <Button type="submit" disabled={!ready}>{t(send.isPending ? "sending" : "send")}</Button>
              </div>
            </form>
          </>}
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  </div>;
}
