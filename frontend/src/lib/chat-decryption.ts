import { useEffect, useRef, useState } from "react";
import { openReceivedChat, type ReceivedChat } from "./chat-crypto";
import type { SequencedChatPacket } from "./chat-history";

type Read = { packet: SequencedChatPacket; binding: string; key: CryptoKey; reporter?: string };
type Decoded = Read & { message: ReceivedChat | null };

function samePacket(decoded: Decoded | undefined, { binding, key, packet }: Read): decoded is Decoded {
  return decoded !== undefined && decoded.key === key && decoded.binding === binding
    && decoded.packet.id === packet.id && decoded.packet.at === packet.at
    && decoded.packet.nonce === packet.nonce && decoded.packet.ciphertext === packet.ciphertext;
}

export function useDecodedChat(work: Read[]) {
  const cache = useRef(new Map<number, Decoded>());
  const [decoded, setDecoded] = useState(() => new Map<number, Decoded>());
  useEffect(() => {
    let active = true;
    const known = cache.current;
    void Promise.all(work.map(async (item) => {
      const { packet, key, binding } = item;
      const before = known.get(packet.sequence);
      if (samePacket(before, item)) return [packet.sequence, before] as const;
      const message = await openReceivedChat(key, binding, packet).catch(() => null);
      return [packet.sequence, { ...item, message }] as const;
    })).then((entries) => {
      if (!active) return;
      cache.current = new Map(entries);
      setDecoded(cache.current);
    });
    return () => { active = false; };
  }, [work]);

  const rows = [];
  let invalid = 0;
  let opening = 0;
  for (const item of work) {
    const { packet, reporter } = item;
    const result = decoded.get(packet.sequence);
    if (!samePacket(result, item)) opening++;
    else if (result.message) rows.push({ ...result.message, id: String(packet.sequence), at: packet.at, reporter });
    else invalid++;
  }
  return { rows, opening, invalid };
}
