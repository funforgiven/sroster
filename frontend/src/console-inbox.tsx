import { useContext, useEffect, useMemo, useRef, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { Button } from "./components/ui/button";
import { ChatError } from "./chat-error";
import { ChatTimeline } from "./chat-timeline";
import { readableQueryData, api } from "./lib/api";
import { useConfirmedChatData } from "./lib/chat-query";
import type { ChatFilter } from "./lib/chat-categories";
import { chatCopy } from "./lib/chat-copy";
import type { ChatKey } from "./lib/chat-crypto";
import { useDecodedChat } from "./lib/chat-decryption";
import { readChatKey, watchChatKeys } from "./lib/chat-keys";
import { appendConsolePage, consoleSourceIdentity, updateConsoleInbox,
  type ChatSource, type ConsoleInbox, type LoadedChat } from "./lib/console-inbox";
import { copyFor, useCopy, useLocale } from "./lib/locale";
import { useSession } from "./lib/session";
import { LiveRosterContext } from "./lib/party";

const path = "/api/console/chat";

type Props = { filter: ChatFilter; onReporter: (reporter: string) => void };

export default function ConsoleInboxView(props: Props) {
  const t = useCopy(chatCopy);
  const session = useSession();
  const access = readableQueryData(session);
  const scope = access?.cache_scope ?? null;
  return <section aria-label={t("encryptedAcrossOwned")} className="game-chat">
    <h3>{t("encryptedChat")}</h3>
    {access?.user?.locked ? <p>{t("unlock")}</p>
      : !window.isSecureContext || !window.crypto?.subtle ? <p>{t("secureConnection")}</p>
      : scope && access?.user ? <OwnerInbox key={scope} scope={scope} {...props} /> : null}
  </section>;
}

function OwnerInbox({ scope, ...props }: Props & { scope: string }) {
  const t = useCopy(chatCopy);
  const live = useContext(LiveRosterContext);
  const inbox = useQuery({
    queryKey: ["chat-inbox", scope, "all"],
    queryFn: ({ signal }) => api<ConsoleInbox>(path, { signal, cacheScope: scope }),
    meta: { characterAccess: true },
    gcTime: 0,
    refetchOnMount: "always",
    refetchInterval: live ? false : 10000,
    refetchOnWindowFocus: !live,
  });
  const data = useConfirmedChatData(inbox);
  if (!data && inbox.isError) return <ChatError error={inbox.error} fallback="operationUnavailable" />;
  if (!data) return <p role="status">{t("openingEncrypted")}</p>;
  if (!data.sources.length) return <div className="stack">
    <p>{t("pickOwned")}</p>
    <Link to="/installations" hash="chat-keys">{t("setupInstructions")}</Link>
  </div>;
  return <InboxHistory latest={data} scope={scope} refresh={() => inbox.refetch()} {...props} />;
}

function useRememberedKeys(sources: ChatSource[]) {
  const identity = JSON.stringify(sources.map(({ binding, key_id }) => [binding, key_id]));
  const [loaded, setLoaded] = useState<{ identity: string; keys: Map<string, ChatKey> } | null>(null);
  useEffect(() => {
    // An advancing retention watermark does not change this browser's keys.
    const bindings = JSON.parse(identity) as [string, string][];
    let current = true;
    let request = 0;
    function load() {
      const started = ++request;
      void Promise.all(bindings.map(async ([binding, keyId]) => {
        const key = await readChatKey(binding, keyId).catch(() => null);
        return key ? [binding, { key, keyId }] as const : null;
      })).then((entries) => {
        if (!current || request !== started) return;
        setLoaded({ identity, keys: new Map(entries.filter((entry) => entry !== null)) });
      });
    }
    const stop = watchChatKeys((binding) => {
      if (!bindings.some(([active]) => active === binding)) return;
      setLoaded((before) => {
        if (!before?.keys.has(binding)) return before;
        const keys = new Map(before.keys);
        keys.delete(binding);
        return { ...before, keys };
      });
      load();
    });
    load();
    return () => { current = false; stop?.(); };
  }, [identity]);

  return useMemo(() => sources.map((source) => {
    const key = loaded?.keys.get(source.binding);
    return { source, key: key && key.keyId === source.key_id ? key.key : null,
      checked: loaded?.identity === identity };
  }), [sources, loaded, identity]);
}

function InboxHistory({ latest, scope, refresh, filter, onReporter }: Props & {
  latest: ConsoleInbox; scope: string; refresh: () => Promise<unknown>;
}) {
  const locale = useLocale();
  const t = copyFor(chatCopy, locale);
  const [loaded, setLoaded] = useState<LoadedChat | null>(null);
  const [pending, setPending] = useState(false);
  const [failure, setFailure] = useState<Error>();
  const request = useRef<AbortController | null>(null);
  const sourceIdentity = consoleSourceIdentity(latest.sources);
  const history = useMemo(() => updateConsoleInbox(latest, loaded), [latest, loaded]);
  const keys = useRememberedKeys(latest.sources);
  const work = useMemo(() => {
    const sources = new Map(keys.map((entry) => [entry.source.binding, entry]));
    return history.messages.flatMap((packet) => {
      const entry = sources.get(packet.binding);
      return entry?.key ? [{ packet, binding: packet.binding, key: entry.key,
        reporter: `${entry.source.server} · ${entry.source.name}` }] : [];
    });
  }, [keys, history.messages]);
  const { rows, opening, invalid } = useDecodedChat(work);

  useEffect(() => {
    setPending(false);
    setFailure(undefined);
    return () => {
      request.current?.abort();
      request.current = null;
    };
  }, [sourceIdentity]);
  useEffect(() => {
    setLoaded((before) => before && updateConsoleInbox(latest, before));
  }, [latest]);

  async function loadEarlier() {
    const before = history.before;
    if (before === null || request.current) return;
    const controller = new AbortController();
    request.current = controller;
    // Hold the current page so intervening live snapshots can extend it while the read is pending.
    setLoaded(history);
    setPending(true);
    setFailure(undefined);
    try {
      const page = await api<ConsoleInbox>(`${path}?before=${before}`, { signal: controller.signal, cacheScope: scope });
      if (controller.signal.aborted) return;
      if (consoleSourceIdentity(page.sources) !== sourceIdentity) {
        await refresh();
        return;
      }
      setLoaded((loaded) => appendConsolePage(loaded, before, page));
    } catch (error) {
      if (!controller.signal.aborted) {
        setFailure(error instanceof Error ? error : new Error());
        void refresh();
      }
    } finally {
      if (request.current === controller) request.current = null;
      if (!controller.signal.aborted) setPending(false);
    }
  }

  const missing = keys.filter(({ key, checked }) => checked && !key);
  const checkingKeys = keys.some(({ checked }) => !checked);
  return <>
    {missing.length > 0 && <div className="stack">
      <p>{t("rememberForInbox")}</p>
      <div className="actions">
        {missing.map(({ source }) => <Button key={source.binding} type="button" variant="outline"
          onClick={() => onReporter(String(source.character))}>{source.server} · {source.name}</Button>)}
      </div>
    </div>}
    {checkingKeys && <p role="status">{t("openingKeys")}</p>}
    {opening > 0 && <p role="status">{t("decrypting")}</p>}
    {invalid > 0 && <p role="status">{t(invalid === 1 ? "oneInvalid" : "manyInvalid", { count: invalid.toLocaleString(locale) })}</p>}
    {(rows.length > 0 || (!checkingKeys && opening === 0)) && <ChatTimeline rows={rows} filter={filter} />}
    {history.before !== null && <Button variant="outline" disabled={pending} onClick={() => void loadEarlier()}>
      {t(pending ? "loading" : "loadEarlier")}
    </Button>}
    {failure && <ChatError error={failure} fallback="earlierUnavailable" />}
  </>;
}
