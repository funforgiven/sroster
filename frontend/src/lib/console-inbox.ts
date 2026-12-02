import type { ChatPacket } from "./chat-crypto";
import { appendChatPage, updateChatHistory, type ChatHistory } from "./chat-history.ts";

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

export type LoadedChat = ChatHistory<ConsolePacket>;

export function consoleSourceIdentity(sources: readonly ChatSource[]) {
  return JSON.stringify(sources.map(({ character, binding, key_id }) => [character, binding, key_id]));
}

export function updateConsoleInbox(inbox: ConsoleInbox, loaded: LoadedChat | null): LoadedChat {
  const sources = new Map(inbox.sources.map((source) => [source.character, source]));
  return updateChatHistory(inbox, loaded, (packet) => {
    const source = sources.get(packet.character);
    return !!source && packet.binding === source.binding && source.oldest_sequence !== null
      && packet.sequence >= source.oldest_sequence && packet.received > inbox.retained_after;
  });
}

export function appendConsolePage(loaded: LoadedChat | null, requestedBefore: number, page: ConsoleInbox): LoadedChat | null {
  return appendChatPage(loaded, requestedBefore, page);
}
