const keyPrefix = "sroster-chat-v1.";
const encoder = new TextEncoder();
const decoder = new TextDecoder("utf-8", { fatal: true });

export type ChatPacket = {
  id: string;
  at: number;
  nonce: string;
  ciphertext: string;
};

export type ReceivedChat = {
  type: number;
  sender: string | null;
  text: string;
};

export type ChatKey = { key: CryptoKey; keyId: string };
export const chatSendChannels = ["all", "private", "party", "guild", "union", "stall", "note", "global"] as const;
export type ChatSendChannel = (typeof chatSendChannels)[number];

const inputMessages = {
  invalidChannel: "Choose an enabled chat channel.",
  invalidRecipient: "Enter a recipient name of up to 64 characters.",
  unexpectedRecipient: "This channel sends to its group without a recipient name.",
  invalidMessage: "Enter one line of chat text, up to 512 UTF-8 bytes.",
  messageTooLarge: "This message is too large to send.",
  invalidKey: "Enter a valid Sroster chat key.",
  keyMismatch: "This key does not match the character’s current pairing.",
  pairingUnavailable: "Chat pairing unavailable.",
} as const;

export class ChatInputError extends Error {
  readonly code: keyof typeof inputMessages;

  constructor(code: keyof typeof inputMessages) {
    super(inputMessages[code]);
    this.code = code;
  }
}

export type SealedChatSend = {
  id: string; binding: string; session: string; nonce: string; ciphertext: string;
};

export function isChatSendChannel(value: string): value is ChatSendChannel {
  return chatSendChannels.some((channel) => channel === value);
}

export function needsChatTarget(channel: ChatSendChannel) {
  return channel === "private" || channel === "note";
}

function safeChatText(value: string) {
  return !/[\u0000-\u001f\u007f-\u009f]/u.test(value) &&
    !Array.from(value).some((char) => {
      const code = char.charCodeAt(0);
      return char.length === 1 && code >= 0xd800 && code <= 0xdfff;
    });
}

export async function sealChatSend(
  key: CryptoKey,
  binding: string,
  session: string,
  channel: ChatSendChannel,
  target: string | null,
  text: string,
): Promise<SealedChatSend> {
  if (!isChatSendChannel(channel)) throw new ChatInputError("invalidChannel");
  if (needsChatTarget(channel)) {
    if (!target || target.trim() !== target || Array.from(target).length > 64 || !safeChatText(target)) {
      throw new ChatInputError("invalidRecipient");
    }
  } else if (target !== null) {
    throw new ChatInputError("unexpectedRecipient");
  }
  if (!text.trim() || !safeChatText(text) || encoder.encode(text).length > 512) {
    throw new ChatInputError("invalidMessage");
  }
  const payload = encoder.encode(JSON.stringify({ channel, target, text }));
  if (payload.length + 16 > 1024) throw new ChatInputError("messageTooLarge");
  const id = crypto.randomUUID();
  const nonce = crypto.getRandomValues(new Uint8Array(12));
  const additionalData = encoder.encode(`sroster-chat-v1\nsend\n${binding}\n${id}\n${session}`);
  try {
    const ciphertext = await crypto.subtle.encrypt({ name: "AES-GCM", iv: nonce, additionalData, tagLength: 128 }, key, payload);
    return { id, binding, session, nonce: encode(nonce), ciphertext: encode(new Uint8Array(ciphertext)) };
  } finally {
    payload.fill(0);
  }
}

function encode(bytes: Uint8Array) {
  return btoa(String.fromCharCode(...bytes))
    .replaceAll("+", "-").replaceAll("/", "_").replace(/=+$/, "");
}

function decode(text: string) {
  if (!/^[A-Za-z0-9_-]+$/.test(text) || text.length % 4 === 1) {
    throw new Error("Malformed base64url.");
  }
  const padded = text.replaceAll("-", "+").replaceAll("_", "/").padEnd(Math.ceil(text.length / 4) * 4, "=");
  const bytes = Uint8Array.from(atob(padded), (ch) => ch.charCodeAt(0));
  if (encode(bytes) !== text) throw new Error("Malformed base64url.");
  return bytes;
}

async function importBytes(raw: Uint8Array<ArrayBuffer>): Promise<ChatKey> {
  try {
    const [hash, key] = await Promise.all([
      crypto.subtle.digest("SHA-256", raw),
      crypto.subtle.importKey("raw", raw, "AES-GCM", false, ["encrypt", "decrypt"]),
    ]);
    const keyId = Array.from(new Uint8Array(hash), (n) => n.toString(16).padStart(2, "0")).join("");
    return { key, keyId };
  } finally {
    raw.fill(0);
  }
}

export async function importChatKey(token: string) {
  const value = token.trim();
  if (!value.startsWith(keyPrefix) || value.length !== keyPrefix.length + 43) {
    throw new ChatInputError("invalidKey");
  }
  let raw: Uint8Array<ArrayBuffer>;
  try {
    raw = decode(value.slice(keyPrefix.length));
  } catch {
    throw new ChatInputError("invalidKey");
  }
  if (raw.length !== 32) throw new ChatInputError("invalidKey");
  return importBytes(raw);
}

export async function generateChatKey() {
  const raw = crypto.getRandomValues(new Uint8Array(32));
  const token = keyPrefix + encode(raw);
  return { token, ...(await importBytes(raw)) };
}

export async function openReceivedChat(key: CryptoKey, binding: string, packet: ChatPacket): Promise<ReceivedChat> {
  const nonce = decode(packet.nonce);
  if (nonce.length !== 12 || packet.ciphertext.length > 4096) throw new Error("Invalid chat packet.");
  const ciphertext = decode(packet.ciphertext);
  if (ciphertext.length < 17 || ciphertext.length > 3072) throw new Error("Invalid chat packet.");
  const additionalData = encoder.encode(`sroster-chat-v1\nreceived\n${binding}\n${packet.id}\n${packet.at}`);
  const raw = await crypto.subtle.decrypt({ name: "AES-GCM", iv: nonce, additionalData, tagLength: 128 }, key, ciphertext);
  const value: Partial<ReceivedChat> | null = JSON.parse(decoder.decode(raw));
  if (!value || typeof value.type !== "number" || !Number.isInteger(value.type)
    || value.type < 0 || value.type > 65535 || typeof value.text !== "string"
    || !value.text.trim() || (value.sender !== null && typeof value.sender !== "string")) {
    throw new Error("Invalid chat message.");
  }
  return { type: value.type, sender: value.sender, text: value.text };
}
