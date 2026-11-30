import { Dialog } from "@base-ui/react/dialog";
import { useMutation, useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { useRef, useState } from "react";
import { Button } from "./components/ui/button";
import { api, post } from "./lib/api";
import { feedbackCategories, type FeedbackCategory } from "./lib/feedback";
import { useCopy } from "./lib/locale";
import { shellCopy } from "./lib/shell-copy";

type Info = { can_review: boolean; discord_notices: boolean };
type Submission = { category: FeedbackCategory; page: string; message: string; contact: string };
type Receipt = { id: string; created: number };

export function FeedbackControls({ page, csrf, scope, locked }: {
  page: string; csrf: string; scope: string | null; locked: boolean;
}) {
  const copy = useCopy(shellCopy);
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
    {info.data?.can_review && <Link to="/feedback/review">{copy("feedbackInbox")}</Link>}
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
      <Dialog.Trigger render={<Button variant="outline" />}>{copy("feedback")}</Dialog.Trigger>
      <Dialog.Portal>
        <Dialog.Backdrop className="pin-backdrop" />
        <Dialog.Popup className="panel pin-dialog feedback-dialog" lang="en">
          <Dialog.Title>Send feedback</Dialog.Title>
          {send.data ? <>
            <Dialog.Description role="status">Feedback received.</Dialog.Description>
            <Dialog.Close render={<Button variant="outline" autoFocus />}>Close</Dialog.Close>
          </> : <>
            <Dialog.Description>
              The team can read the fields you submit in its private inbox. Add a contact only if you want a reply.
              {info.data?.discord_notices && " The team also receives a Discord notice with a link to the inbox."}
            </Dialog.Description>
            {locked && <p role="status">Unlock your dashboard to send feedback.</p>}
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
                  What is it about?
                  <select required value={category}
                    onChange={(event) => setCategory(event.target.value as FeedbackCategory | "")}>
                    <option value="">Pick one</option>
                    {Object.entries(feedbackCategories).map(([value, label]) => (
                      <option value={value} key={value}>{label}</option>
                    ))}
                  </select>
                </label>
                <label>
                  Which page? <span className="muted">(optional)</span>
                  <input value={route} maxLength={240} onChange={(event) => setRoute(event.target.value)} />
                </label>
                <label>
                  Message
                  <textarea required rows={5} aria-describedby="feedback-length" aria-invalid={messageLength > 2000 || undefined}
                    value={message} onChange={(event) => setMessage(event.target.value)} />
                </label>
                <p id="feedback-length" className="muted">{messageLength.toLocaleString()} / 2,000 characters. Minimum 10.</p>
                <label>
                  Contact <span className="muted">(optional)</span>
                  <input value={contact} maxLength={160} placeholder="Discord name or email"
                    onChange={(event) => setContact(event.target.value)} />
                </label>
              </fieldset>
              {send.error && <p role="alert">{send.error.message}</p>}
              <div className="actions">
                <Dialog.Close render={<Button type="button" variant="outline" disabled={send.isPending} />}>Cancel</Dialog.Close>
                <Button type="submit" disabled={!ready}>{send.isPending ? "Sending…" : "Send feedback"}</Button>
              </div>
            </form>
          </>}
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  </div>;
}
