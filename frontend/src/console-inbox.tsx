import { useEffect, useMemo, useRef, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { ChatTimeline, type TimelineRow } from "./chat-timeline";
import { api } from "./lib/api";
import type { ChatFilter } from "./lib/chat-categories";
import { openReceivedChat, type ChatKey, type ReceivedChat } from "./lib/chat-crypto";
import { readChatKey, watchChatKeys } from "./lib/chat-keys";
import { updateConsoleInbox, type ChatSource, type ConsoleInbox, type ConsolePacket, type LoadedChat } from "./lib/console-inbox";
import { useSession } from "./lib/session";

const path = "/api/console/chat";

type Props = { filter: ChatFilter; onReporter: (reporter: string) => void };

export default function ConsoleInboxView(props: Props) {
  const session = useSession();
  const scope = session.isSuccess ? session.data.cache_scope : null;
  return <section aria-label="Encrypted chat across owned characters" className="game-chat">
    <h3>Encrypted game chat</h3>
    {session.data?.user?.locked ? <p>Unlock the dashboard to open chat.</p>
      : !window.isSecureContext || !window.crypto?.subtle ? <p>Game chat needs a secure browser connection.</p>
      : scope && session.data?.user ? <OwnerInbox key={scope} scope={scope} {...props} /> : null}
  </section>;
}

function OwnerInbox({ scope, ...props }: Props & { scope: string }) {
  const inbox = useQuery({
    queryKey: ["chat-inbox", scope, "all"],
    queryFn: ({ signal }) => api<ConsoleInbox>(path, { signal }),
    meta: { characterAccess: true },
    gcTime: 0,
    refetchOnMount: "always",
    refetchInterval: 10000,
  });
  if (inbox.isError) return <p role="alert">{inbox.error.message}</p>;
  if (!inbox.isSuccess || !inbox.isFetchedAfterMount) return <p role="status">Opening encrypted chat…</p>;
  if (!inbox.data.sources.length) return <p>Select an owned character to pair its encrypted chat.</p>;
  return <InboxHistory latest={inbox.data} refresh={() => inbox.refetch()} {...props} />;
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

type Work = { packet: ConsolePacket; key: CryptoKey; source: ChatSource };
type Decoded = Pick<Work, "packet" | "key"> & { message: ReceivedChat | null };

function samePacket(decoded: Decoded | undefined, { key, packet }: Work): decoded is Decoded {
  return decoded !== undefined && decoded.key === key && decoded.packet.binding === packet.binding &&
    decoded.packet.id === packet.id && decoded.packet.at === packet.at &&
    decoded.packet.nonce === packet.nonce && decoded.packet.ciphertext === packet.ciphertext;
}

function useDecodedChat(packets: ConsolePacket[], keys: ReturnType<typeof useRememberedKeys>) {
  const work = useMemo(() => {
    const sources = new Map(keys.map((entry) => [entry.source.binding, entry]));
    return packets.flatMap((packet) => {
      const entry = sources.get(packet.binding);
      return entry?.key ? [{ packet, key: entry.key, source: entry.source }] : [];
    });
  }, [keys, packets]);
  const cache = useRef(new Map<number, Decoded>());
  const [decoded, setDecoded] = useState(() => new Map<number, Decoded>());
  useEffect(() => {
    let active = true;
    const known = cache.current;
    void Promise.all(work.map(async (item) => {
      const { key, packet } = item;
      const before = known.get(packet.sequence);
      if (samePacket(before, item)) return [packet.sequence, before] as const;
      const message = await openReceivedChat(key, packet.binding, packet).catch(() => null);
      return [packet.sequence, { key, packet, message }] as const;
    })).then((entries) => {
      if (!active) return;
      cache.current = new Map(entries);
      setDecoded(cache.current);
    });
    return () => { active = false; };
  }, [work]);

  const rows: TimelineRow[] = [];
  let invalid = 0;
  let opening = 0;
  for (const item of work) {
    const { packet, source } = item;
    const result = decoded.get(packet.sequence);
    if (!samePacket(result, item)) {
      opening++;
    } else if (result.message) {
      rows.push({ ...result.message, id: String(packet.sequence), at: packet.at,
        reporter: `${source.server} · ${source.name}` });
    } else {
      invalid++;
    }
  }
  return { rows, opening, invalid };
}

function InboxHistory({ latest, refresh, filter, onReporter }: Props & {
  latest: ConsoleInbox; refresh: () => Promise<unknown>;
}) {
  const [loaded, setLoaded] = useState<LoadedChat | null>(null);
  const [pending, setPending] = useState(false);
  const [failure, setFailure] = useState("");
  const request = useRef<AbortController | null>(null);
  const history = useMemo(() => updateConsoleInbox(latest, loaded), [latest, loaded]);
  const keys = useRememberedKeys(latest.sources);
  const { rows, opening, invalid } = useDecodedChat(history.messages, keys);

  useEffect(() => () => request.current?.abort(), []);
  useEffect(() => {
    setLoaded((before) => before && updateConsoleInbox(latest, before));
  }, [latest]);

  async function loadEarlier() {
    if (history.before === null || request.current) return;
    const controller = new AbortController();
    request.current = controller;
    setPending(true);
    setFailure("");
    try {
      const page = await api<ConsoleInbox>(`${path}?before=${history.before}`, { signal: controller.signal });
      if (controller.signal.aborted) return;
      const sameSources = page.sources.length === latest.sources.length && page.sources.every((source, index) =>
        source.binding === latest.sources[index].binding);
      if (!sameSources) {
        await refresh();
        return;
      }
      setLoaded({ ...history, messages: [...history.messages, ...page.messages], before: page.next_before });
    } catch (error) {
      if (!controller.signal.aborted) {
        setFailure(error instanceof Error ? error.message : "Earlier messages are unavailable.");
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
      <p>Remember a character’s key in this browser to include its messages here.</p>
      <div className="actions">
        {missing.map(({ source }) => <Button key={source.binding} type="button" variant="outline"
          onClick={() => onReporter(String(source.character))}>{source.server} · {source.name}</Button>)}
      </div>
    </div>}
    {checkingKeys && <p role="status">Opening browser chat keys…</p>}
    {opening > 0 && <p role="status">Decrypting messages…</p>}
    {invalid > 0 && <p role="status">{invalid} messages could not be authenticated.</p>}
    {(rows.length > 0 || (!checkingKeys && opening === 0)) && <ChatTimeline rows={rows} filter={filter} />}
    {history.before !== null && <Button variant="outline" disabled={pending} onClick={() => void loadEarlier()}>
      {pending ? "Loading…" : "Load earlier messages"}
    </Button>}
    {failure && <p role="alert">{failure}</p>}
  </>;
}
