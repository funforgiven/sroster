import { useEffect, useState, type FormEvent } from "react";
import { useQuery } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api, post } from "./lib/api";
import {
  chatSendLabels, isChatSendChannel, needsChatTarget, sealChatSend, type SealedChatSend,
} from "./lib/chat-crypto";

type Receipt = {
  id: string;
  created: number;
  expires: number;
  finished: number | null;
  status: "queued" | "dispatched" | "sent" | "failed" | "cancelled" | "expired" | "unconfirmed";
};
type Outgoing = { binding: string | null; session: string | null; channels: string[]; receipts: Receipt[] };
const labels: Record<Receipt["status"], string> = {
  queued: "Queued",
  dispatched: "Awaiting phBot",
  sent: "Accepted by phBot",
  failed: "Send declined",
  cancelled: "Cancelled before send",
  expired: "Expired before send",
  unconfirmed: "Send unconfirmed",
};

export function ChatComposer({ path, scope, csrf, binding, secret }: {
  path: string; scope: string; csrf: string; binding: string; secret: CryptoKey;
}) {
  const endpoint = path + "/outgoing";
  const outgoing = useQuery({
    queryKey: ["chat-outgoing", scope, endpoint, binding],
    queryFn: ({ signal }) => api<Outgoing>(endpoint, { signal }),
    meta: { characterAccess: true },
    refetchOnMount: "always",
    staleTime: 0,
    gcTime: 0,
    refetchInterval: (query) => query.state.data?.receipts.some(isPending) ? 2000 : 8000,
  });
  const state = outgoing.isSuccess && outgoing.isFetchedAfterMount && outgoing.data.binding === binding
    ? outgoing.data : null;
  const [chosen, setChosen] = useState("");
  const [target, setTarget] = useState("");
  const [text, setText] = useState("");
  const [confirmGlobal, setConfirmGlobal] = useState(false);
  const [attempt, setAttempt] = useState<SealedChatSend | null>(null);
  const [localReceipt, setLocalReceipt] = useState("");
  const [sending, setSending] = useState(false);
  const [failure, setFailure] = useState("");
  const receipts = state?.receipts ?? [];
  const channels = state?.channels.filter(isChatSendChannel) ?? [];
  const channel = isChatSendChannel(chosen) && channels.includes(chosen) ? chosen : null;
  const recovered = attempt ? receipts.find((receipt) => receipt.id === attempt.id) : undefined;
  const retry = attempt && attempt.session === state?.session && !recovered ? attempt : null;
  const staleAttempt = attempt && state?.session && attempt.session !== state.session;
  const pending = receipts.some(isPending) || (!!localReceipt && !receipts.some((receipt) => receipt.id === localReceipt));
  const addressed = channel !== null && needsChatTarget(channel);
  const canCompose = Boolean(csrf && state?.session && channel && !sending && !pending && !recovered && !staleAttempt);

  useEffect(() => {
    if (!recovered) return;
    setAttempt(null);
    setText("");
    setConfirmGlobal(false);
    setFailure("");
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
    setFailure("");
    setConfirmGlobal(false);
  }

  async function send(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!canCompose || !state?.session || !channel || (channel === "global" && !confirmGlobal && !retry)) return;
    setSending(true);
    setFailure("");
    try {
      const sealed = retry ?? await sealChatSend(secret, binding, state.session, channel, addressed ? target.trim() : null, text);
      setAttempt(sealed);
      const result = await post<{ id: string }>(endpoint, csrf, sealed);
      setLocalReceipt(result.id);
      setAttempt(null);
      setText("");
      setConfirmGlobal(false);
    } catch (error) {
      setFailure(error instanceof Error ? error.message : "Chat send unavailable.");
    } finally {
      setSending(false);
      void outgoing.refetch();
    }
  }

  if (outgoing.isError) return <p role="alert">{outgoing.error.message}</p>;
  if (!state) return <p role="status">Checking available chat channels…</p>;
  return (
    <div className="chat-compose">
      {channels.length && state.session ? (
        <form className="stack" onSubmit={(event) => void send(event)}>
          <div className="actions">
            <label>
              Send to
              <select value={channel ?? ""} disabled={sending} required onChange={(event) => {
                setChosen(event.target.value);
                edit();
              }}>
                <option value="">Choose a channel</option>
                {channels.map((name) => <option key={name} value={name}>{chatSendLabels[name]}</option>)}
              </select>
            </label>
            {addressed && (
              <label>
                Recipient
                <input autoComplete="off" value={target} required disabled={sending} maxLength={128}
                  onChange={(event) => { setTarget(event.target.value); edit(); }} />
              </label>
            )}
          </div>
          <label>
            Message
            <input autoComplete="off" value={text} disabled={sending} required maxLength={512}
              onChange={(event) => { setText(event.target.value); edit(); }} />
          </label>
          {channel === "global" && !retry && (
            <label className="inline">
              <input type="checkbox" checked={confirmGlobal} disabled={sending}
                onChange={(event) => setConfirmGlobal(event.target.checked)} />
              Confirm global broadcast
            </label>
          )}
          <div className="actions">
            <Button type="submit" disabled={!canCompose || (channel === "global" && !confirmGlobal && !retry)}>
              {sending ? "Queueing…" : retry ? "Retry same send" : "Send message"}
            </Button>
            {pending && <span role="status">Waiting for phBot</span>}
          </div>
          {staleAttempt && <p role="status">The game login changed. Edit the message to start a new send.</p>}
        </form>
      ) : <p>Sending is unavailable on this character’s current publisher.</p>}
      {failure && <p role="alert">{failure}</p>}
      {receipts.length > 0 && (
        <details>
          <summary>Recent sends · {labels[receipts[0].status]}</summary>
          <ol className="console-entries" aria-label="Chat send receipts">
            {receipts.map((receipt) => (
              <li key={receipt.id}>
                <time dateTime={new Date(receipt.created * 1000).toISOString()}>
                  {new Date(receipt.created * 1000).toLocaleTimeString()}
                </time>
                <span>{labels[receipt.status]}</span>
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
