import { useContext, useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { ChatComposer } from "./chat-compose";
import { ChatError } from "./chat-error";
import { ChatFilterControls, useChatDisplay } from "./chat-filters";
import { ChatTimeline } from "./chat-timeline";
import { api } from "./lib/api";
import type { ChatFilter } from "./lib/chat-categories";
import { chatCopy } from "./lib/chat-copy";
import { copyFor, useCopy, useLocale } from "./lib/locale";
import { useSession } from "./lib/session";
import { LiveRosterContext } from "./lib/party";
import {
  ChatInputError, generateChatKey, importChatKey, openReceivedChat,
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
type KeyFeedback = "keySaved" | "keyStorageUnavailable" | "keyOpened" | "keyForgotten" | "keyCopied";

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
  const locale = useLocale();
  const t = copyFor(chatCopy, locale);
  const session = useSession();
  const scope = session.isSuccess ? session.data.cache_scope : null;
  const unlocked = Boolean(scope && session.data?.user && !session.data.user.locked);
  const section = useRef<HTMLElement>(null);
  useEffect(() => {
    if (!compact && location.hash === "#game-chat") section.current?.scrollIntoView();
  }, [character, compact]);
  return (
    <section ref={section} className={compact ? "game-chat" : "panel game-chat"}
      lang={locale} aria-label={t("gameChat")} id={compact ? undefined : "game-chat"}>
      {!compact && <h2>{t("gameChat")}</h2>}
      {session.data?.user?.locked ? <p>{t("unlock")}</p>
        : !window.isSecureContext || !window.crypto?.subtle ? <p>{t("secureConnection")}</p>
        : unlocked && scope ? (filter ? (
          <OwnerChat key={scope + ":" + character} scope={scope} character={character}
            csrf={session.data?.csrf_token ?? ""} filter={filter} />
        ) : <StandaloneOwnerChat key={scope + ":" + character} scope={scope} character={character}
          csrf={session.data?.csrf_token ?? ""} />)
          : session.isSuccess && session.data.user ? <p>{t("updateApi")}</p> : null}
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
  const t = useCopy(chatCopy);
  const client = useQueryClient();
  const path = `/api/characters/${encodeURIComponent(character)}/chat`;
  const cache = ["chat-inbox", scope, character];
  const live = useContext(LiveRosterContext);
  const inbox = useQuery({
    queryKey: cache,
    queryFn: ({ signal }) => api<Inbox>(path, { signal }),
    meta: { characterAccess: true },
    gcTime: 0,
    staleTime: 0,
    refetchOnMount: "always",
    refetchInterval: live ? false : 10000,
    refetchOnWindowFocus: !live,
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
  const [feedback, setFeedback] = useState<KeyFeedback>();
  const [failure, setFailure] = useState<Error>();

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
    setFailure(undefined);
    setFeedback(undefined);
    try {
      await operation();
    } catch (error) {
      setFailure(error instanceof Error ? error : new Error());
    } finally {
      setPending(false);
    }
  }

  async function install(binding: string, value: ChatKey) {
    setLocal({ binding, key: value.key });
    if (remember) {
      try {
        await rememberChatKey(binding, { key: value.key, keyId: value.keyId });
        setFeedback("keySaved");
        return;
      } catch {
        setFeedback("keyStorageUnavailable");
        return;
      }
    }
    setFeedback("keyOpened");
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
      if (value.keyId !== fingerprint) throw new ChatInputError("keyMismatch");
      await install(binding, value);
    });
  }

  if (inbox.isError) return <ChatError error={inbox.error} fallback="operationUnavailable" />;
  if (!ready || !pairing) return <p role="status">{t("openingEncrypted")}</p>;
  const revision = pairing.revision;
  const currentDraft = draft?.revision === revision ? draft : null;
  const wantsRemoval = confirmRemoval === revision;
  const rememberControl = (
    <label className="inline">
      <input type="checkbox" checked={remember} disabled={pending} onChange={(event) => setRemember(event.target.checked)} />
      {t("remember")}
    </label>
  );
  return (
    <>
      {!binding && <p>{t("pairCharacter")}</p>}
      {binding && !key && !currentDraft && !wantsRemoval && (
        <form className="stack" onSubmit={importKey}>
          <label>
            {t("chatKey")}
            <input name="key" type="password" autoComplete="off" spellCheck={false} maxLength={80} required />
          </label>
          {rememberControl}
          <Button type="submit" disabled={pending}>{t("openChat")}</Button>
        </form>
      )}
      <div className="actions">
        {key && binding && (
          <Button variant="outline" disabled={pending} onClick={() => void work(async () => {
            setLocal(null);
            setStored(null);
            await forgetChatKey(binding);
            setFeedback("keyForgotten");
          })}>{t("forgetKey")}</Button>
        )}
        {csrf && !currentDraft && !wantsRemoval && (
          <Button variant="outline" disabled={pending} onClick={() => void work(async () => {
            setDraft({ ...(await generateChatKey()), revision });
          })}>{t(binding ? "replaceKey" : "createKey")}</Button>
        )}
        {csrf && binding && !currentDraft && !wantsRemoval && (
          <Button variant="outline" disabled={pending} onClick={() => setConfirmRemoval(revision)}>
            {t("removePairing")}
          </Button>
        )}
      </div>
      {currentDraft && (
        <div className="stack chat-transfer">
          <p>{t("saveKeyFile")}</p>
          <label>
            {t("newKey")}
            <input value={currentDraft.token} readOnly autoComplete="off" spellCheck={false} />
          </label>
          {rememberControl}
          {binding && <p>{t("replacementEffect")}</p>}
          <div className="actions">
            <Button variant="outline" disabled={pending} onClick={() => void work(async () => {
              await navigator.clipboard.writeText(currentDraft.token);
              setFeedback("keyCopied");
            })}>{t("copyKey")}</Button>
            <Button disabled={pending || !csrf} onClick={() => void work(async () => {
              const saved = await change(currentDraft.revision, currentDraft.keyId);
              if (!saved.binding) throw new ChatInputError("pairingUnavailable");
              await install(saved.binding, currentDraft);
              setDraft(null);
            })}>{t(binding ? "replaceAndClear" : "activateKey")}</Button>
            <Button variant="outline" disabled={pending} onClick={() => { setDraft(null); setFeedback(undefined); }}>
              {t("cancel")}
            </Button>
          </div>
        </div>
      )}
      {wantsRemoval && (
        <div className="stack chat-transfer">
          <p>{t("removalEffect")}</p>
          <div className="actions">
            <Button disabled={pending || !csrf} onClick={() => void work(async () => {
              await change(revision, null);
              setConfirmRemoval(null);
            })}>{t("removeAndClear")}</Button>
            <Button variant="outline" disabled={pending} onClick={() => setConfirmRemoval(null)}>{t("cancel")}</Button>
          </div>
        </div>
      )}
      {feedback && <p role="status">{t(feedback)}</p>}
      {failure && <ChatError error={failure} fallback="operationUnavailable" />}
      {binding && key && (
        <div key={binding}>
          <ChatMessages binding={binding} secret={key} inbox={ready} path={path} filter={filter}
            refresh={() => { void inbox.refetch(); }} />
          <ChatComposer binding={binding} secret={key} scope={scope} csrf={csrf} path={path} character={character} />
        </div>
      )}
    </>
  );
}

function ChatMessages({ binding, secret, inbox, path, refresh, filter }: {
  binding: string; secret: CryptoKey; inbox: Inbox; path: string; refresh: () => void; filter: ChatFilter;
}) {
  const locale = useLocale();
  const t = copyFor(chatCopy, locale);
  const [earlier, setEarlier] = useState<{ messages: Envelope[]; cursor: number | null } | null>(null);
  const [loading, setLoading] = useState(false);
  const [failure, setFailure] = useState<Error>();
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
  const cursor = earlier ? earlier.cursor : inbox.next_before;
  const more = cursor !== null && inbox.oldest_sequence !== null && cursor > inbox.oldest_sequence;
  async function loadMore() {
    setLoading(true);
    setFailure(undefined);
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
      setFailure(error instanceof Error ? error : new Error());
      refresh();
    } finally {
      setLoading(false);
    }
  }
  return (
    <div>
      {visible && visible.invalid > 0 && <p role="status">{t(visible.invalid === 1 ? "oneInvalid" : "manyInvalid", { count: visible.invalid.toLocaleString(locale) })}</p>}
      {!visible && packets.length > 0 ? <p role="status">{t("decrypting")}</p>
        : <ChatTimeline rows={visible?.rows ?? []} filter={filter} />}
      {more && <Button variant="outline" disabled={loading} onClick={() => void loadMore()}>
        {t(loading ? "loading" : "loadEarlier")}
      </Button>}
      {failure && <ChatError error={failure} fallback="earlierUnavailable" />}
    </div>
  );
}
