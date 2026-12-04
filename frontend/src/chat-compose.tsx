import { useEffect, useState, type FormEvent } from "react";
import { useQuery } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { ChatError } from "./chat-error";
import { api } from "./lib/api";
import { useConfirmedChatData } from "./lib/chat-query";
import { useLiveView } from "./lib/live-views";
import { chatCategoryCopy, chatCopy, chatReceiptCopy } from "./lib/chat-copy";
import {
  isChatSendChannel, needsChatTarget, sealChatSend, type SealedChatSend,
} from "./lib/chat-crypto";
import { copyFor, useLocale } from "./lib/locale";

type Receipt = {
  id: string;
  created: number;
  expires: number;
  finished: number | null;
  status: "queued" | "dispatched" | "sent" | "failed" | "cancelled" | "expired" | "unconfirmed";
};
type Outgoing = { binding: string | null; session: string | null; channels: string[]; receipts: Receipt[] };
export function ChatComposer({ path, scope, csrf, binding, secret, character }: {
  path: string; scope: string; csrf: string; binding: string; secret: CryptoKey; character: string;
}) {
  const locale = useLocale();
  const t = copyFor(chatCopy, locale);
  const channelName = copyFor(chatCategoryCopy, locale);
  const receiptName = copyFor(chatReceiptCopy, locale);
  const endpoint = path + "/outgoing";
  const queryKey = ["chat-outgoing", scope, endpoint, binding];
  const streaming = useLiveView({ topic: "chat_outgoing", character: Number(character) }, queryKey, true);
  const outgoing = useQuery({
    queryKey,
    queryFn: ({ signal }) => api<Outgoing>(endpoint, { signal, cacheScope: scope }),
    meta: { characterAccess: true },
    refetchOnMount: "always",
    staleTime: 0,
    gcTime: 0,
    refetchInterval: (query) => streaming ? false : query.state.data?.receipts.some(isPending) ? 2000 : 8000,
    refetchOnWindowFocus: !streaming,
  });
  const confirmed = useConfirmedChatData(outgoing);
  const state = confirmed?.binding === binding ? confirmed : null;
  const [chosen, setChosen] = useState("");
  const [target, setTarget] = useState("");
  const [text, setText] = useState("");
  const [confirmGlobal, setConfirmGlobal] = useState(false);
  const [attempt, setAttempt] = useState<SealedChatSend | null>(null);
  const [localReceipt, setLocalReceipt] = useState("");
  const [sending, setSending] = useState(false);
  const [failure, setFailure] = useState<Error>();
  const receipts = state?.receipts ?? [];
  const channels = state?.channels.filter(isChatSendChannel) ?? [];
  const channel = isChatSendChannel(chosen) && channels.includes(chosen) ? chosen : null;
  const recovered = attempt ? receipts.find((receipt) => receipt.id === attempt.id) : undefined;
  const retry = attempt && attempt.session === state?.session && !recovered ? attempt : null;
  const staleAttempt = attempt && state?.session && attempt.session !== state.session;
  const pending = receipts.some(isPending) || (!!localReceipt && !receipts.some((receipt) => receipt.id === localReceipt));
  const addressed = channel !== null && needsChatTarget(channel);
  const canCompose = Boolean(csrf && !outgoing.isError && state?.session && channel && !sending && !pending && !recovered && !staleAttempt);

  useEffect(() => {
    if (!recovered) return;
    setAttempt(null);
    setText("");
    setConfirmGlobal(false);
    setFailure(undefined);
  }, [recovered]);

  useEffect(() => {
    if (!localReceipt) return;
    if (state?.receipts.some((receipt) => receipt.id === localReceipt)) {
      setLocalReceipt("");
      return;
    }
    const timer = setTimeout(() => setLocalReceipt(""), 65_000);
    return () => clearTimeout(timer);
  }, [localReceipt, state?.receipts]);

  function edit() {
    setAttempt(null);
    setFailure(undefined);
    setConfirmGlobal(false);
  }

  async function send(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!canCompose || !state?.session || !channel || (channel === "global" && !confirmGlobal && !retry)) return;
    setSending(true);
    setFailure(undefined);
    try {
      const sealed = retry ?? await sealChatSend(secret, binding, state.session, channel, addressed ? target.trim() : null, text);
      setAttempt(sealed);
      const result = await api<{ id: string }>(endpoint, {
        cacheScope: scope,
        method: "POST",
        headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf },
        body: JSON.stringify(sealed),
      });
      setLocalReceipt(result.id);
      setAttempt(null);
      setText("");
      setConfirmGlobal(false);
    } catch (error) {
      setFailure(error instanceof Error ? error : new Error());
    } finally {
      setSending(false);
      void outgoing.refetch();
    }
  }

  if (!state && outgoing.isError) return <ChatError error={outgoing.error} fallback="sendUnavailable" />;
  if (!state) return <p role="status">{t("checkingChannels")}</p>;
  return (
    <div className="chat-compose">
      {channels.length && state.session ? (
        <form className="stack" onSubmit={(event) => void send(event)}>
          <div className="actions chat-compose-fields">
            <label>
              {t("sendTo")}
              <select value={channel ?? ""} disabled={sending} required onChange={(event) => {
                setChosen(event.target.value);
                edit();
              }}>
                <option value="">{t("chooseChannel")}</option>
                {channels.map((name) => <option key={name} value={name}>{channelName(name === "all" ? "general" : name)}</option>)}
              </select>
            </label>
            {addressed && (
              <label>
                {t("recipient")}
                <input autoComplete="off" value={target} required disabled={sending} maxLength={128}
                  onChange={(event) => { setTarget(event.target.value); edit(); }} />
              </label>
            )}
          </div>
          <label>
            {t("message")}
            <input autoComplete="off" value={text} disabled={sending} required maxLength={512}
              onChange={(event) => { setText(event.target.value); edit(); }} />
          </label>
          {channel === "global" && !retry && (
            <label className="checkbox-option">
              <input type="checkbox" checked={confirmGlobal} disabled={sending}
                onChange={(event) => setConfirmGlobal(event.target.checked)} />
              {t("confirmGlobal")}
            </label>
          )}
          <div className="actions">
            <Button type="submit" disabled={!canCompose || (channel === "global" && !confirmGlobal && !retry)}>
              {t(sending ? "queueing" : retry ? "retrySend" : "send")}
            </Button>
            {pending && <span role="status">{t("waiting")}</span>}
          </div>
          {staleAttempt && <p role="status">{t("loginChanged")}</p>}
        </form>
      ) : <p>{t("senderUnavailable")}</p>}
      {failure && <ChatError error={failure} fallback="sendUnavailable" />}
      {receipts.length > 0 && (
        <details>
          <summary>{t("recentSends", { status: receiptName(receipts[0].status) })}</summary>
          <ol className="console-entries" tabIndex={0} aria-label={t("receipts")}>
            {receipts.map((receipt) => (
              <li key={receipt.id}>
                <time dateTime={new Date(receipt.created * 1000).toISOString()}>
                  {new Date(receipt.created * 1000).toLocaleTimeString(locale)}
                </time>
                <span>{receiptName(receipt.status)}</span>
              </li>
            ))}
          </ol>
        </details>
      )}
    </div>
  );
}

function isPending(receipt: Receipt) {
  return receipt.status === "queued" || receipt.status === "dispatched";
}
