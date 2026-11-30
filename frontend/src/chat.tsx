import { useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { ChatComposer } from "./chat-compose";
import { ChatFilterControls, useChatDisplay } from "./chat-filters";
import { api } from "./lib/api";
import { chatCategories, chatCategory, matchesChatSearch, type ChatFilter } from "./lib/chat-categories";
import { useSession } from "./lib/session";
import {
  generateChatKey, importChatKey, openReceivedChat,
  type ChatKey, type ChatPacket, type ReceivedChat,
} from "./lib/chat-crypto";
import { forgetChatKey, readChatKey, rememberChatKey, watchChatKey } from "./lib/chat-keys";

type Pairing = { revision: number; key_id: string | null; binding: string | null };
type Envelope = ChatPacket & { sequence: number };
type Inbox = {
  pairing: Pairing;
  messages: Envelope[];
  next_before: number | null;
  oldest_sequence: number | null;
};
type LocalKey = { binding: string; key: CryptoKey };
type Draft = Awaited<ReturnType<typeof generateChatKey>> & { revision: number };

function retained(oldest: number | null, ...pages: Envelope[][]) {
  if (oldest === null) return [];
  const unique = new Map<string, Envelope>();
  for (const page of pages) {
    for (const packet of page) {
      if (packet.sequence >= oldest) unique.set(packet.id, packet);
    }
  }
  return [...unique.values()].sort((a, b) => b.sequence - a.sequence);
}

export default function GameChat({ character, compact = false, filter }: {
  character: string; compact?: boolean; filter?: ChatFilter;
}) {
  const session = useSession();
  const scope = session.isSuccess ? session.data.cache_scope : null;
  const unlocked = Boolean(scope && session.data?.user && !session.data.user.locked);
  const section = useRef<HTMLElement>(null);
  useEffect(() => {
    if (!compact && location.hash === "#game-chat") section.current?.scrollIntoView();
  }, [character, compact]);
  return (
    <section ref={section} className={compact ? "game-chat" : "panel game-chat"}
      aria-label="Game chat" id={compact ? undefined : "game-chat"}>
      {!compact && <h2>Game chat</h2>}
      {session.data?.user?.locked ? <p>Unlock the dashboard to open chat.</p>
        : !window.isSecureContext || !window.crypto?.subtle ? <p>Game chat needs a secure browser connection.</p>
        : unlocked && scope ? (filter ? (
          <OwnerChat key={scope + ":" + character} scope={scope} character={character}
            csrf={session.data?.csrf_token ?? ""} filter={filter} />
        ) : <StandaloneOwnerChat key={scope + ":" + character} scope={scope} character={character}
          csrf={session.data?.csrf_token ?? ""} />)
          : session.isSuccess && session.data.user ? <p>Chat requires an updated Sroster API.</p> : null}
    </section>
  );
}

type OwnerScope = { scope: string; character: string; csrf: string };

function StandaloneOwnerChat(props: OwnerScope) {
  const display = useChatDisplay();
  return <>
    <ChatFilterControls display={display} />
    <OwnerChat {...props} filter={display.filter} />
  </>;
}

function OwnerChat({ scope, character, csrf, filter }: OwnerScope & { filter: ChatFilter }) {
  const client = useQueryClient();
  const path = `/api/characters/${encodeURIComponent(character)}/chat`;
  const cache = ["chat-inbox", scope, character];
  const inbox = useQuery({
    queryKey: cache,
    queryFn: ({ signal }) => api<Inbox>(path, { signal }),
    meta: { characterAccess: true },
    gcTime: 0,
    staleTime: 0,
    refetchOnMount: "always",
    refetchInterval: 10000,
  });
  const ready = inbox.isSuccess && inbox.isFetchedAfterMount ? inbox.data : null;
  const pairing = ready?.pairing;
  const binding = pairing?.binding;
  const fingerprint = pairing?.key_id;
  const [stored, setStored] = useState<LocalKey | null>(null);
  const [local, setLocal] = useState<LocalKey | null>(null);
  const key = local?.binding === binding ? local?.key : stored?.binding === binding ? stored?.key : null;
  const [remember, setRemember] = useState(true);
  const [draft, setDraft] = useState<Draft | null>(null);
  const [confirmRemoval, setConfirmRemoval] = useState<number | null>(null);
  const [pending, setPending] = useState(false);
  const [feedback, setFeedback] = useState("");
  const [failure, setFailure] = useState("");

  useEffect(() => {
    if (!binding || !fingerprint) return;
    let current = true;
    let request = 0;
    function load() {
      if (!binding || !fingerprint) return;
      const started = ++request;
      void readChatKey(binding, fingerprint).then((value) => {
        if (current && request === started) setStored(value ? { binding, key: value } : null);
      }, () => {
        if (current && request === started) setStored(null);
      });
    }
    load();
    const stop = watchChatKey(binding, () => {
      setStored(null);
      setLocal(null);
      load();
    });
    return () => { current = false; stop?.(); };
  }, [binding, fingerprint]);

  const currentRevision = pairing?.revision;
  useEffect(() => {
    if (currentRevision === undefined) return;
    setDraft((value) => value?.revision === currentRevision ? value : null);
    setConfirmRemoval((value) => value === currentRevision ? value : null);
  }, [currentRevision]);

  async function work(operation: () => Promise<void>) {
    if (pending) return;
    setPending(true);
    setFailure("");
    setFeedback("");
    try {
      await operation();
    } catch (error) {
      setFailure(error instanceof Error ? error.message : "Chat operation unavailable.");
    } finally {
      setPending(false);
    }
  }

  async function install(binding: string, value: ChatKey) {
    setLocal({ binding, key: value.key });
    if (remember) {
      try {
        await rememberChatKey(binding, { key: value.key, keyId: value.keyId });
        setFeedback("Key saved in this browser.");
        return;
      } catch {
        setFeedback("Browser storage is unavailable. The key stays available while this view is open.");
        return;
      }
    }
    setFeedback("Key opened for this view.");
  }

  async function change(revision: number, keyId: string | null) {
    const response = await api<{ pairing: Pairing }>(path + "/pairing", {
      method: "PUT",
      headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf },
      body: JSON.stringify({ revision, key_id: keyId }),
    }).catch((error: unknown) => {
      void inbox.refetch();
      throw error;
    });
    await client.cancelQueries({ queryKey: cache, exact: true });
    client.setQueryData<Inbox>(cache, {
      pairing: response.pairing, messages: [], next_before: null, oldest_sequence: null,
    });
    setLocal(null);
    setStored(null);
    if (binding && binding !== response.pairing.binding) {
      void forgetChatKey(binding).catch(() => {});
    }
    void inbox.refetch();
    return response.pairing;
  }

  function importKey(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const input = event.currentTarget.elements.namedItem("key") as HTMLInputElement;
    const token = input.value;
    input.value = "";
    if (!binding || !fingerprint) return;
    void work(async () => {
      const value = await importChatKey(token);
      if (value.keyId !== fingerprint) throw new Error("This key does not match the character’s current pairing.");
      await install(binding, value);
    });
  }

  if (inbox.isError) return <p role="alert">{inbox.error.message}</p>;
  if (!ready || !pairing) return <p role="status">Opening encrypted chat…</p>;
  const revision = pairing.revision;
  const currentDraft = draft?.revision === revision ? draft : null;
  const wantsRemoval = confirmRemoval === revision;
  const rememberControl = (
    <label className="inline">
      <input type="checkbox" checked={remember} disabled={pending} onChange={(event) => setRemember(event.target.checked)} />
      Remember key in this browser
    </label>
  );
  return (
    <>
      {!binding && <p>Pair this character to receive encrypted game chat.</p>}
      {binding && !key && !currentDraft && !wantsRemoval && (
        <form className="stack" onSubmit={importKey}>
          <label>
            Chat key
            <input name="key" type="password" autoComplete="off" spellCheck={false} maxLength={80} required />
          </label>
          {rememberControl}
          <Button type="submit" disabled={pending}>Open chat</Button>
        </form>
      )}
      <div className="actions">
        {key && binding && (
          <Button variant="outline" disabled={pending} onClick={() => void work(async () => {
            setLocal(null);
            setStored(null);
            await forgetChatKey(binding);
            setFeedback("Key removed from this browser.");
          })}>Forget browser key</Button>
        )}
        {csrf && !currentDraft && !wantsRemoval && (
          <Button variant="outline" disabled={pending} onClick={() => void work(async () => {
            setDraft({ ...(await generateChatKey()), revision });
          })}>{binding ? "Replace chat key" : "Create chat key"}</Button>
        )}
        {csrf && binding && !currentDraft && !wantsRemoval && (
          <Button variant="outline" disabled={pending} onClick={() => setConfirmRemoval(revision)}>
            Remove pairing
          </Button>
        )}
      </div>
      {currentDraft && (
        <div className="stack chat-transfer">
          <p>Save this key to the private chat key file for this character on the phBot PC, then activate it here.</p>
          <label>
            New chat key
            <input value={currentDraft.token} readOnly autoComplete="off" spellCheck={false} />
          </label>
          {rememberControl}
          {binding && <p>Activating a replacement clears this character’s retained chat.</p>}
          <div className="actions">
            <Button variant="outline" disabled={pending} onClick={() => void work(async () => {
              await navigator.clipboard.writeText(currentDraft.token);
              setFeedback("Chat key copied.");
            })}>Copy key</Button>
            <Button disabled={pending || !csrf} onClick={() => void work(async () => {
              const saved = await change(currentDraft.revision, currentDraft.keyId);
              if (!saved.binding) throw new Error("Chat pairing unavailable.");
              await install(saved.binding, currentDraft);
              setDraft(null);
            })}>{binding ? "Replace key and clear chat" : "Activate key"}</Button>
            <Button variant="outline" disabled={pending} onClick={() => { setDraft(null); setFeedback(""); }}>
              Cancel
            </Button>
          </div>
        </div>
      )}
      {wantsRemoval && (
        <div className="stack chat-transfer">
          <p>Removing the pairing clears this character’s retained chat and stops new messages.</p>
          <div className="actions">
            <Button disabled={pending || !csrf} onClick={() => void work(async () => {
              await change(revision, null);
              setConfirmRemoval(null);
            })}>Remove pairing and clear chat</Button>
            <Button variant="outline" disabled={pending} onClick={() => setConfirmRemoval(null)}>Cancel</Button>
          </div>
        </div>
      )}
      {feedback && <p role="status">{feedback}</p>}
      {failure && <p role="alert">{failure}</p>}
      {binding && key && (
        <div key={binding}>
          <ChatMessages binding={binding} secret={key} inbox={ready} path={path} filter={filter}
            refresh={() => { void inbox.refetch(); }} />
          <ChatComposer binding={binding} secret={key} scope={scope} csrf={csrf} path={path} />
        </div>
      )}
    </>
  );
}

function ChatMessages({ binding, secret, inbox, path, refresh, filter }: {
  binding: string; secret: CryptoKey; inbox: Inbox; path: string; refresh: () => void; filter: ChatFilter;
}) {
  const [earlier, setEarlier] = useState<{ messages: Envelope[]; cursor: number | null } | null>(null);
  const [loading, setLoading] = useState(false);
  const [failure, setFailure] = useState("");
  const [view, setView] = useState<{
    packets: Envelope[]; secret: CryptoKey; rows: (ReceivedChat & { id: string; at: number })[]; invalid: number;
  } | null>(null);

  const latest = inbox.messages;
  const oldest = inbox.oldest_sequence;
  const packets = useMemo(() => retained(oldest, earlier?.messages ?? [], latest), [earlier, latest, oldest]);
  useEffect(() => {
    setEarlier((before) => before
      ? { ...before, messages: retained(oldest, before.messages, latest) }
      : null);
  }, [latest, oldest]);
  useEffect(() => {
    let active = true;
    void Promise.all(packets.map(async (packet) => {
      try {
        return { ...(await openReceivedChat(secret, binding, packet)), id: packet.id, at: packet.at };
      } catch {
        return null;
      }
    })).then((decoded) => {
      if (active) {
        const rows = decoded.filter((row) => row !== null);
        setView({ packets, secret, rows, invalid: decoded.length - rows.length });
      }
    });
    return () => { active = false; };
  }, [binding, packets, secret]);
  const visible = view?.packets === packets && view.secret === secret ? view : null;
  const rows = visible?.rows.filter((row) => filter.categories.includes(chatCategory(row.type))
    && matchesChatSearch(filter.search, row.sender, row.text)) ?? [];
  const cursor = earlier ? earlier.cursor : inbox.next_before;
  const more = cursor !== null && inbox.oldest_sequence !== null && cursor > inbox.oldest_sequence;
  async function loadMore() {
    setLoading(true);
    setFailure("");
    try {
      const page = await api<Inbox>(path + "?before=" + cursor);
      if (page.pairing.binding !== binding) {
        refresh();
        return;
      }
      setEarlier((before) => ({
        messages: retained(oldest, before?.messages ?? [], latest, page.messages),
        cursor: page.next_before,
      }));
    } catch (error) {
      setFailure(error instanceof Error ? error.message : "Earlier messages are unavailable.");
      refresh();
    } finally {
      setLoading(false);
    }
  }
  return (
    <div>
      {visible && visible.invalid > 0 && <p role="status">{visible.invalid} messages could not be authenticated.</p>}
      {!visible && packets.length > 0 ? <p role="status">Decrypting messages…</p>
        : rows.length ? (
          <ol className="console-entries chat-messages" aria-label="Received game chat">
            {rows.map((row) => (
              <li key={row.id}>
                <time dateTime={new Date(row.at * 1000).toISOString()}>{new Date(row.at * 1000).toLocaleString()}</time>
                <span className="muted" title={`Native channel ${row.type}`}>{chatCategories[chatCategory(row.type)]}</span>
                {row.sender && <strong>{row.sender}</strong>}
                <span className="chat-text">{row.text}</span>
              </li>
            ))}
          </ol>
        ) : <p>{visible?.rows.length ? "No messages match the current filters." : "No readable messages yet."}</p>}
      {more && <Button variant="outline" disabled={loading} onClick={() => void loadMore()}>
        {loading ? "Loading…" : "Load earlier messages"}
      </Button>}
      {failure && <p role="alert">{failure}</p>}
    </div>
  );
}
