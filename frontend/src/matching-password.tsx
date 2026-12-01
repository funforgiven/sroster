import { useEffect, useRef, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api, post } from "./lib/api";
import { profileLabel } from "./native-selection";

export type MatchingPanel = "party" | "academy";
type Operation = "replace" | "clear";

export function MatchingPasswordEditor({ id, name, panel, profile, revision, configured, required, csrf, busy }: {
  id: string; name: string; panel: MatchingPanel; profile: string | null; revision: string | null;
  configured: boolean; required: boolean; csrf: string; busy: boolean;
}) {
  const input = useRef<HTMLInputElement>(null);
  const [review, setReview] = useState<{ operation: Operation; revision: string } | null>(null);
  const [sending, setSending] = useState(false);
  const [receiptId, setReceiptId] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const cache = useQueryClient();
  const target = `/api/characters/${encodeURIComponent(id)}`;
  const receipt = useQuery({
    queryKey: ["commands", id, { id: receiptId }],
    meta: { characterAccess: true },
    enabled: receiptId !== null,
    queryFn: () => api<{ commands: { id: string; status: string }[] }>(`${target}/commands?id=${encodeURIComponent(receiptId!)}`),
    refetchInterval: (query) => {
      const status = query.state.data?.commands[0]?.status;
      return !status || status === "queued" || status === "dispatched" ? 1500 : false;
    },
  });
  const status = receipt.data?.commands[0]?.status;
  const waiting = sending || (receiptId !== null && (!status || status === "queued" || status === "dispatched"));
  const disabled = busy || waiting || !csrf || !revision || profile === null;

  useEffect(() => {
    if (status === "done") void cache.invalidateQueries({ queryKey: [panel, id] });
  }, [cache, id, panel, status]);

  useEffect(() => {
    if (input.current) input.current.value = "";
  }, [revision]);

  function cancel() {
    if (input.current) input.current.value = "";
    setReview(null);
  }

  async function save() {
    if (!review || disabled || profile === null || review.revision !== revision || (review.operation === "clear" && required)) return;
    const value = review.operation === "replace" ? input.current?.value ?? "" : "";
    if (review.operation === "replace" && !value.trim()) return;
    cancel();
    setMessage(null);
    setReceiptId(null);
    setSending(true);
    try {
      const accepted = await post<{ id: string }>(`${target}/matching-password`, csrf, {
        panel, profile, expected_revision: revision, password: value, request_id: crypto.randomUUID(),
      });
      setReceiptId(accepted.id);
    } catch (error) {
      setMessage(error instanceof Error ? error.message : "Unable to submit the matching password change.");
    } finally {
      setSending(false);
    }
  }

  if (!revision && !review && !receiptId && !sending && !message) return null;

  return <section className="panel stack" aria-label="Matching password">
    <h3>Matching password</h3>
    <div hidden={review !== null}><form className="actions" onSubmit={(event) => {
      event.preventDefault();
      if (!disabled && revision && input.current?.value.trim()) setReview({ operation: "replace", revision });
    }}>
      <label>New matching password <input ref={input} type="password" autoComplete="new-password"
        maxLength={64} required disabled={disabled} /></label>
      <Button type="submit" variant="outline" disabled={disabled}>Review password change</Button>
      {configured && <Button type="button" variant="outline" disabled={disabled || required}
        onClick={() => { if (revision) setReview({ operation: "clear", revision }); }}>Review clearing password</Button>}
    </form></div>
    {required && !review && <p className="muted">Turn off the password requirement before clearing the saved password.</p>}
    {review && <div className="stack">
      {profile !== null && <p>{review.operation === "clear" ? "Clear" : "Replace"} the matching password for {name} in {profileLabel(profile)}?</p>}
      {review.revision !== revision && <p role="status">The native password or requirement changed. Cancel and review the current profile.</p>}
      <div className="actions">
        <Button disabled={disabled || review.revision !== revision || (review.operation === "clear" && required)}
          onClick={() => void save()}>Confirm {review.operation === "clear" ? "clear" : "change"}</Button>
        <Button variant="outline" onClick={cancel}>Cancel review</Button>
      </div>
    </div>}
    {sending && <p role="status">Sending matching password change…</p>}
    {status && <p role="status">Matching password change · {status}</p>}
    {receipt.error && <p role="alert">Unable to load the matching password receipt.</p>}
    {message && <p role="alert">{message}</p>}
  </section>;
}
