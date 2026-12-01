import { useEffect, useRef, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api, post } from "./lib/api";
import { commandReceiptStatus } from "./lib/console-events";
import { useCopy, useLocale } from "./lib/locale";
import { profileEditorCopy } from "./lib/profile-editor-copy";
import { profileLabel } from "./native-selection";
import { RequestErrorText } from "./request-error-text";

export type MatchingPanel = "party" | "academy";
type Operation = "replace" | "clear";

export function MatchingPasswordEditor({ id, name, panel, profile, revision, configured, required, csrf, busy }: {
  id: string; name: string; panel: MatchingPanel; profile: string | null; revision: string | null;
  configured: boolean; required: boolean; csrf: string; busy: boolean;
}) {
  const locale = useLocale();
  const t = useCopy(profileEditorCopy);
  const input = useRef<HTMLInputElement>(null);
  const [review, setReview] = useState<{ operation: Operation; revision: string } | null>(null);
  const [sending, setSending] = useState(false);
  const [receiptId, setReceiptId] = useState<string | null>(null);
  const [failure, setFailure] = useState<{ error?: Error } | null>(null);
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
    setFailure(null);
    setReceiptId(null);
    setSending(true);
    try {
      const accepted = await post<{ id: string }>(`${target}/matching-password`, csrf, {
        panel, profile, expected_revision: revision, password: value, request_id: crypto.randomUUID(),
      });
      setReceiptId(accepted.id);
    } catch (error) {
      setFailure({ error: error instanceof Error ? error : undefined });
    } finally {
      setSending(false);
    }
  }

  if (!revision && !review && !receiptId && !sending && !failure) return null;

  return <section className="panel stack" aria-label={t("matchingPassword")}>
    <h3>{t("matchingPassword")}</h3>
    <div hidden={review !== null}><form className="actions" onSubmit={(event) => {
      event.preventDefault();
      if (!disabled && revision && input.current?.value.trim()) setReview({ operation: "replace", revision });
    }}>
      <label>{t("newMatchingPassword")} <input ref={input} type="password" autoComplete="new-password"
        maxLength={64} required disabled={disabled} /></label>
      <Button type="submit" variant="outline" disabled={disabled}>{t("reviewPassword")}</Button>
      {configured && <Button type="button" variant="outline" disabled={disabled || required}
        onClick={() => { if (revision) setReview({ operation: "clear", revision }); }}>{t("reviewPasswordClear")}</Button>}
    </form></div>
    {required && !review && <p className="muted">{t("disablePasswordFirst")}</p>}
    {review && <div className="stack">
      {profile !== null && <p>{t(review.operation === "clear" ? "clearPasswordFor" : "replacePasswordFor", {
        name, profile: profileLabel(profile, locale),
      })}</p>}
      {review.revision !== revision && <p role="status">{t("passwordChanged")}</p>}
      <div className="actions">
        <Button disabled={disabled || review.revision !== revision || (review.operation === "clear" && required)}
          onClick={() => void save()}>{t(review.operation === "clear" ? "confirmClearPassword" : "confirmReplacePassword")}</Button>
        <Button variant="outline" onClick={cancel}>{t("cancelReview")}</Button>
      </div>
    </div>}
    {sending && <p role="status">{t("sendingPassword")}</p>}
    {status && <p role="status">{t("passwordChange")} · {commandReceiptStatus("set_matching_password", status, locale)}</p>}
    {receipt.error && <p role="alert">{t("passwordReceiptUnavailable")}</p>}
    {failure && <p role="alert">{failure.error ? <RequestErrorText error={failure.error} /> : t("passwordSubmitError")}</p>}
  </section>;
}
