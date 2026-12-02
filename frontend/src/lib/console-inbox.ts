import type { ChatPacket } from "./chat-crypto";

export type ChatSource = {
  character: number;
  server: string;
  name: string;
  binding: string;
  key_id: string;
  oldest_sequence: number | null;
};

export type ConsolePacket = ChatPacket & {
  sequence: number;
  character: number;
  binding: string;
  received: number;
};

export type ConsoleInbox = {
  sources: ChatSource[];
  messages: ConsolePacket[];
  next_before: number | null;
  retained_after: number;
};

export type LoadedChat = {
  head: number;
  messages: ConsolePacket[];
  before: number | null;
};

export function consoleSourceIdentity(sources: readonly ChatSource[]) {
  return JSON.stringify(sources.map(({ character, binding, key_id }) => [character, binding, key_id]));
}

function retained(inbox: ConsoleInbox, previous: ConsolePacket[]) {
  const sources = new Map(inbox.sources.map((source) => [source.character, source]));
  const messages = new Map<number, ConsolePacket>();
  for (const packet of [...previous, ...inbox.messages]) {
    const source = sources.get(packet.character);
    if (source && packet.binding === source.binding && source.oldest_sequence !== null &&
        packet.sequence >= source.oldest_sequence && packet.received > inbox.retained_after) {
      messages.set(packet.sequence, packet);
    }
  }
  return [...messages.values()].sort((a, b) => b.sequence - a.sequence);
}

export function updateConsoleInbox(inbox: ConsoleInbox, loaded: LoadedChat | null): LoadedChat {
  // A burst can replace the entire newest page. Resume paging from its cursor to include the gap.
  const continues = loaded && inbox.next_before !== null && inbox.next_before <= loaded.head;
  return {
    head: inbox.messages[0]?.sequence ?? 0,
    messages: retained(inbox, continues ? loaded.messages : []),
    before: continues ? loaded.before : inbox.next_before,
  };
}

export function appendConsolePage(loaded: LoadedChat | null, requestedBefore: number, page: ConsoleInbox): LoadedChat | null {
  if (!loaded || loaded.before !== requestedBefore) return loaded;
  return { ...loaded, messages: [...loaded.messages, ...page.messages], before: page.next_before };
}
