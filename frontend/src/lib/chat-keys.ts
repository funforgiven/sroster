import type { ChatKey } from "./chat-crypto";

const database = "sroster-chat";
const storeName = "keys";
const notification = "sroster-chat-keys";

async function access<T>(
  mode: IDBTransactionMode,
  operation: (store: IDBObjectStore) => IDBRequest<T>,
): Promise<T> {
  const db = await new Promise<IDBDatabase>((resolve, reject) => {
    const open = indexedDB.open(database, 1);
    open.onupgradeneeded = () => open.result.createObjectStore(storeName);
    open.onsuccess = () => resolve(open.result);
    open.onerror = () => reject(open.error);
    open.onblocked = () => reject(new Error("Chat key storage is blocked."));
  });
  try {
    return await new Promise<T>((resolve, reject) => {
      const transaction = db.transaction(storeName, mode);
      const request = operation(transaction.objectStore(storeName));
      transaction.oncomplete = () => resolve(request.result);
      transaction.onabort = () => reject(transaction.error);
    });
  } finally {
    db.close();
  }
}

export async function readChatKey(binding: string, keyId: string): Promise<CryptoKey | null> {
  const record: ChatKey | undefined = await access("readonly", (store) => store.get(binding));
  if (record?.keyId !== keyId || !record.key ||
      record.key.extractable || record.key.type !== "secret" ||
      record.key.algorithm.name !== "AES-GCM" ||
      (record.key.algorithm as AesKeyAlgorithm).length !== 256 || !record.key.usages.includes("decrypt")) {
    return null;
  }
  return record.key;
}

function notify(binding: string) {
  if (typeof BroadcastChannel !== "undefined") {
    const channel = new BroadcastChannel(notification);
    channel.postMessage(binding);
    channel.close();
  }
}

export async function rememberChatKey(binding: string, record: ChatKey) {
  await access("readwrite", (store) => store.put(record, binding));
  notify(binding);
}

export async function forgetChatKey(binding: string) {
  await access("readwrite", (store) => store.delete(binding));
  notify(binding);
}

export function watchChatKey(binding: string, changed: () => void) {
  return watchChatKeys((updated) => { if (updated === binding) changed(); });
}

export function watchChatKeys(changed: (binding: string) => void) {
  if (typeof BroadcastChannel === "undefined") return;
  const channel = new BroadcastChannel(notification);
  channel.onmessage = (event) => { if (typeof event.data === "string") changed(event.data); };
  return () => channel.close();
}
