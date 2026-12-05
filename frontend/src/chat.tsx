import { useContext, useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { ChatComposer } from "./chat-compose";
import { ChatError } from "./chat-error";
import { ChatFilterControls, useChatDisplay } from "./chat-filters";
import { ChatTimeline } from "./chat-timeline";
import { readableQueryData, api } from "./lib/api";
import { useConfirmedChatData } from "./lib/chat-query";
import type { ChatFilter } from "./lib/chat-categories";
import { chatCopy } from "./lib/chat-copy";
import { copyFor, useCopy, useLocale } from "./lib/locale";
import { useSession } from "./lib/session";
import { LiveRosterContext } from "./lib/party";
import {
  ChatInputError, generateChatKey, importChatKey, type ChatKey,
} from "./lib/chat-crypto";
import { useDecodedChat } from "./lib/chat-decryption";
import {
  appendChatPage, updateCharacterChat, type CharacterChatPage, type ChatHistory, type SequencedChatPacket,
} from "./lib/chat-history";
import { forgetChatKey, readChatKey, rememberChatKey, watchChatKey } from "./lib/chat-keys";

type Pairing = { revision: number; key_id: string | null; binding: string | null };
type Inbox = CharacterChatPage & { pairing: Pairing };
type LocalKey = { binding: string; key: CryptoKey };
type Draft = Awaited<ReturnType<typeof generateChatKey>> & { revision: number };
type KeyFeedback = "keySaved" | "keyStorageUnavailable" | "keyOpened" | "keyForgotten" | "keyCopied";

export default function GameChat({ character, compact = false, filter }: {
  character: string; compact?: boolean; filter?: ChatFilter;
}) {
  const locale = useLocale();
  const t = copyFor(chatCopy, locale);
  const session = useSession();
  const access = readableQueryData(session);
  const scope = access?.cache_scope ?? null;
  const unlocked = Boolean(scope && access?.user && !access.user.locked);
  const section = useRef<HTMLElement>(null);
  useEffect(() => {
    if (!compact && location.hash === "#game-chat") section.current?.scrollIntoView();
  }, [character, compact]);
  return (
    <section ref={section} className={compact ? "game-chat" : "panel game-chat"}
      lang={locale} aria-label={t("gameChat")} id={compact ? undefined : "game-chat"}>
      {!compact && <h2>{t("gameChat")}</h2>}
      {access?.user?.locked ? <p>{t("unlock")}</p>
        : !window.isSecureContext || !window.crypto?.subtle ? <p>{t("secureConnection")}</p>
        : unlocked && scope ? (filter ? (
          <OwnerChat key={scope + ":" + character} scope={scope} character={character}
            verifiedSession={!session.isError} csrf={access?.csrf_token ?? ""} filter={filter} />
        ) : <StandaloneOwnerChat key={scope + ":" + character} scope={scope} character={character}
          verifiedSession={!session.isError} csrf={access?.csrf_token ?? ""} />)
          : access?.user ? <p>{t("updateApi")}</p> : null}
    </section>
  );
}

type OwnerScope = { scope: string; character: string; csrf: string; verifiedSession: boolean };

function StandaloneOwnerChat(props: OwnerScope) {
  const display = useChatDisplay();
  return <>
    <ChatFilterControls display={display} />
    <OwnerChat {...props} filter={display.filter} />
  </>;
}

function OwnerChat({ scope, character, csrf, verifiedSession, filter }: OwnerScope & { filter: ChatFilter }) {
  const t = useCopy(chatCopy);
  const client = useQueryClient();
  const path = `/api/characters/${encodeURIComponent(character)}/chat`;
  const cache = ["chat-inbox", scope, character];
  const live = useContext(LiveRosterContext);
  const inbox = useQuery({
    queryKey: cache,
    queryFn: ({ signal }) => api<Inbox>(path, { signal, cacheScope: scope }),
    meta: { characterAccess: true },
    gcTime: 0,
    staleTime: 0,
    refetchOnMount: "always",
    refetchInterval: live ? false : 10000,
    refetchOnWindowFocus: !live,
  });
  const ready = useConfirmedChatData(inbox);
  const canSubmit = !!csrf && verifiedSession && !inbox.isError;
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
    if (!canSubmit) throw new ChatInputError("pairingUnavailable");
    const response = await api<{ pairing: Pairing }>(path + "/pairing", {
      cacheScope: scope,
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

  if (!ready && inbox.isError) return <ChatError error={inbox.error} fallback="operationUnavailable" />;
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
        <form className="stack form-narrow" onSubmit={importKey}>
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
            <Button disabled={pending || !canSubmit} onClick={() => void work(async () => {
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
            <Button disabled={pending || !canSubmit} onClick={() => void work(async () => {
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
          <ChatMessages binding={binding} secret={key} inbox={ready} path={path} scope={scope} filter={filter}
            refresh={() => { void inbox.refetch(); }} />
          <ChatComposer binding={binding} secret={key} scope={scope} csrf={canSubmit ? csrf : ""} path={path} character={character} />
        </div>
      )}
    </>
  );
}

function ChatMessages({ binding, secret, inbox, path, scope, refresh, filter }: {
  binding: string; secret: CryptoKey; inbox: Inbox; path: string; scope: string; refresh: () => void; filter: ChatFilter;
}) {
  const locale = useLocale();
  const t = copyFor(chatCopy, locale);
  const [loaded, setLoaded] = useState<ChatHistory<SequencedChatPacket> | null>(null);
  const [loading, setLoading] = useState(false);
  const [failure, setFailure] = useState<Error>();
  const request = useRef<{ controller: AbortController; before: number } | null>(null);
  const history = useMemo(() => updateCharacterChat(inbox, loaded), [inbox, loaded]);
  const work = useMemo(() => history.messages.map((packet) => ({ packet, binding, key: secret })),
    [binding, history.messages, secret]);
  const { rows, opening, invalid } = useDecodedChat(work);
  useEffect(() => () => request.current?.controller.abort(), []);
  useEffect(() => {
    setLoaded((before) => before && updateCharacterChat(inbox, before));
  }, [inbox]);
  const cursor = history.before;
  const more = cursor !== null && inbox.oldest_sequence !== null && cursor > inbox.oldest_sequence;
  useEffect(() => {
    const pending = request.current;
    if (pending && (pending.before !== cursor || !more)) {
      pending.controller.abort();
      request.current = null;
      setLoading(false);
    }
  }, [cursor, more]);

  async function loadMore() {
    if (!more || cursor === null || request.current) return;
    const controller = new AbortController();
    request.current = { controller, before: cursor };
    // Keep the current head available for live updates while the older page is in flight.
    setLoaded(history);
    setLoading(true);
    setFailure(undefined);
    try {
      const page = await api<Inbox>(`${path}?before=${cursor}`, { signal: controller.signal, cacheScope: scope });
      if (controller.signal.aborted) return;
      if (page.pairing.binding !== binding || page.pairing.key_id !== inbox.pairing.key_id) {
        refresh();
        return;
      }
      setLoaded((before) => appendChatPage(before, cursor, page));
    } catch (error) {
      if (!controller.signal.aborted) {
        setFailure(error instanceof Error ? error : new Error());
        refresh();
      }
    } finally {
      if (request.current?.controller === controller) request.current = null;
      if (!controller.signal.aborted) setLoading(false);
    }
  }
  return (
    <div>
      {invalid > 0 && <p role="status">{t(invalid === 1 ? "oneInvalid" : "manyInvalid", { count: invalid.toLocaleString(locale) })}</p>}
      {opening > 0 && <p role="status">{t("decrypting")}</p>}
      {(rows.length > 0 || opening === 0) && <ChatTimeline rows={rows} filter={filter} />}
      {more && <Button variant="outline" disabled={loading} onClick={() => void loadMore()}>
        {t(loading ? "loading" : "loadEarlier")}
      </Button>}
      {failure && <ChatError error={failure} fallback="earlierUnavailable" />}
    </div>
  );
}
