import type { ChatPacket } from "./chat-crypto";

export type SequencedChatPacket = ChatPacket & { sequence: number };
type ChatPage<Packet> = { messages: Packet[]; next_before: number | null };
export type CharacterChatPage = ChatPage<SequencedChatPacket> & { oldest_sequence: number | null };
export type ChatHistory<Packet> = { head: number; messages: Packet[]; before: number | null };

export function updateChatHistory<Packet extends SequencedChatPacket>(
  page: ChatPage<Packet>, loaded: ChatHistory<Packet> | null, retained: (packet: Packet) => boolean,
): ChatHistory<Packet> {
  // A burst can replace the newest page. Page backward from the new head to fill the gap.
  const overlaps = loaded && page.next_before !== null && page.next_before <= loaded.head;
  const messages = new Map<number, Packet>();
  for (const packet of [...(overlaps ? loaded.messages : []), ...page.messages]) {
    if (retained(packet)) messages.set(packet.sequence, packet);
  }
  return {
    head: page.messages[0]?.sequence ?? 0,
    messages: [...messages.values()].sort((a, b) => b.sequence - a.sequence),
    before: overlaps ? loaded.before : page.next_before,
  };
}

export function updateCharacterChat(page: CharacterChatPage, loaded: ChatHistory<SequencedChatPacket> | null) {
  return updateChatHistory(page, loaded, ({ sequence }) =>
    page.oldest_sequence !== null && sequence >= page.oldest_sequence);
}

export function appendChatPage<Packet>(
  loaded: ChatHistory<Packet> | null, requestedBefore: number, page: ChatPage<Packet>,
): ChatHistory<Packet> | null {
  if (!loaded || loaded.before !== requestedBefore) return loaded;
  return { ...loaded, messages: [...loaded.messages, ...page.messages], before: page.next_before };
}
