import assert from "node:assert/strict";
import { createCipheriv, createDecipheriv, createHash } from "node:crypto";
import { test } from "node:test";
import { generateChatKey, importChatKey, openReceivedChat, sealChatSend } from "../src/lib/chat-crypto.ts";
import { allChatCategories, chatCategory, latestChatDisplay, matchesChatSearch, type ChatDisplayOptions } from "../src/lib/chat-categories.ts";
import { appendChatPage, updateCharacterChat, type CharacterChatPage } from "../src/lib/chat-history.ts";
import { appendConsolePage, consoleSourceIdentity, updateConsoleInbox,
  type ChatSource, type ConsoleInbox, type ConsolePacket } from "../src/lib/console-inbox.ts";

const raw = Buffer.from(Array.from({ length: 32 }, (_, i) => i));
const token = `sroster-chat-v1.${raw.toString("base64url")}`;
const binding = "b1b55555-1111-4111-a111-111111111111";
const id = "c2c55555-2222-4222-b222-222222222222";
const at = 1796000000;
const message = { type: 2, sender: "Fixture 송", text: "A synthetic message." };

test("chat categories keep unsupported channel numbers in Other and preserve separate category choices", () => {
  assert.equal(allChatCategories.length, 14);
  assert.equal(chatCategory(2), "private");
  assert.equal(chatCategory(3), "gm");
  assert.equal(chatCategory(11), "union");
  assert.equal(chatCategory(65535), "other");
  assert.ok(allChatCategories.includes("party_union"));
  assert.ok(allChatCategories.includes("note"));
});

test("chat search matches all words across text and sender with Unicode normalization", () => {
  assert.ok(matchesChatSearch("BOW ÉBÈNE", "E\u0301bène", "A bow appeared"));
  assert.ok(matchesChatSearch("appeared BOW", null, "A bow appeared"));
  assert.ok(!matchesChatSearch("unknown BOW", null, "A bow appeared"));
  assert.ok(matchesChatSearch("  ", null, "A bow appeared"));
});

test("a delayed chat preferences response preserves the newest selection, including empty", () => {
  const available = [...allChatCategories];
  const earlier: ChatDisplayOptions = { available, settings: { revision: 2, categories: ["guild", "unique"] } };
  const latest: ChatDisplayOptions = { available, settings: { revision: 3, categories: [] } };
  assert.strictEqual(latestChatDisplay(undefined, earlier), earlier);
  assert.strictEqual(latestChatDisplay(earlier, latest), latest);
  assert.strictEqual(latestChatDisplay(latest, earlier), latest);
  const sameRevision = { ...latest, available: latest.available.filter((category) => category !== "other") };
  assert.strictEqual(latestChatDisplay(latest, sameRevision), sameRevision);
});

const blade: ChatSource = { character: 1, server: "Legion", name: "Blade", binding,
  key_id: "a".repeat(64), oldest_sequence: 3 };
const bard: ChatSource = { character: 2, server: "Legion", name: "Bard", binding: "bard-binding",
  key_id: "b".repeat(64), oldest_sequence: 1 };

function observedPacket(sequence: number, source: ChatSource, received = 100): ConsolePacket {
  return { sequence, id, at, nonce: "fixture", ciphertext: "fixture", received,
    character: source.character, binding: source.binding };
}

test("Console history merges global sequences and drops revoked, replaced and expired packets", () => {
  const current = observedPacket(9, blade);
  const earlier = observedPacket(4, blade);
  const expired = observedPacket(5, blade, 50);
  const pruned = observedPacket(2, blade);
  const rotated = observedPacket(7, { ...blade, binding: "superseded" });
  const revoked = observedPacket(6, bard);
  const previous = { head: 9, messages: [current, earlier, expired, pruned, rotated, revoked], before: 3 };
  const latest = { sources: [blade], messages: [observedPacket(10, blade), current], next_before: 9, retained_after: 50 };
  const visible = updateConsoleInbox(latest, previous);
  assert.deepEqual(visible.messages.map((row) => row.sequence), [10, 9, 4]);
  assert.equal(visible.before, 3);
});

test("Console history pages from the newest cursor after a burst replaces the entire head", () => {
  const previous = { head: 10, messages: [observedPacket(10, blade), observedPacket(9, bard)], before: 8 };
  const inbox = { sources: [blade, bard], messages: [observedPacket(200, blade), observedPacket(199, bard)],
    next_before: 199, retained_after: 50 };
  const reloaded = updateConsoleInbox(inbox, previous);
  assert.deepEqual(reloaded.messages.map((row) => row.sequence), [200, 199]);
  assert.equal(reloaded.before, 199);
});

test("a delayed older Console page extends the live history accumulated since the request", () => {
  const inbox = (sequences: number[], next_before: number): ConsoleInbox => ({
    sources: [blade, bard],
    messages: sequences.map((sequence) => observedPacket(sequence, sequence % 2 === 0 ? blade : bard)),
    next_before,
    retained_after: 50,
  });
  const before = 8;
  const requested = updateConsoleInbox(inbox([10, 9, 8], before), null);
  const firstUpdate = updateConsoleInbox(inbox([12, 11, 10], 10), requested);
  const newest = inbox([14, 13, 12], 12);
  const current = updateConsoleInbox(newest, firstUpdate);
  const page = inbox([7, 6, 5], 5);
  const combined = updateConsoleInbox(newest, appendConsolePage(current, before, page));
  assert.deepEqual(combined.messages.map(({ sequence }) => sequence), [14, 13, 12, 11, 10, 9, 8, 7, 6, 5]);
  assert.equal(combined.head, 14);
  assert.equal(combined.before, 5);

  const replacement = updateConsoleInbox(inbox([30, 29, 28], 28), firstUpdate);
  assert.strictEqual(appendConsolePage(replacement, before, page), replacement);
});

test("older Console reads follow current pairing identity independently from retention", () => {
  const before = consoleSourceIdentity([blade, bard]);
  assert.equal(consoleSourceIdentity([{ ...blade, oldest_sequence: 8 }, bard]), before);
  assert.notEqual(consoleSourceIdentity([{ ...blade, key_id: "d".repeat(64) }, bard]), before);
  assert.notEqual(consoleSourceIdentity([blade]), before);
  assert.notEqual(consoleSourceIdentity([blade, { ...bard, binding: "new-pairing" }]), before);
});

function characterPage(sequences: number[], next_before: number | null, oldest_sequence: number | null = 8): CharacterChatPage {
  return { messages: sequences.map((sequence) => ({ sequence, id: `${id}-${sequence}`, at,
    nonce: "fixture", ciphertext: "fixture" })), next_before, oldest_sequence };
}

test("an earlier character chat response follows overlapping live pages and the latest retention", () => {
  const requested = updateCharacterChat(characterPage([120, 102, 84], 84), null);
  const firstUpdate = updateCharacterChat(characterPage([145, 129, 120], 120), requested);
  const newest = characterPage([210, 176, 145], 145, 63);
  const current = updateCharacterChat(newest, firstUpdate);
  const older = characterPage([78, 63, 50], 50);
  const merged = updateCharacterChat(newest, appendChatPage(current, 84, older));
  assert.deepEqual(merged.messages.map(({ sequence }) => sequence), [210, 176, 145, 129, 120, 102, 84, 78, 63]);
  assert.equal(merged.before, 50);
  assert.equal(merged.head, 210);
});

test("a character chat burst discards an in-flight cursor and Load earlier begins at the new page", () => {
  const previous = updateCharacterChat(characterPage([120, 102, 84], 84), null);
  const latest = characterPage([450, 435, 420], 420);
  const current = updateCharacterChat(latest, previous);
  const obsolete = characterPage([78, 63, 50], 50);
  assert.strictEqual(appendChatPage(current, 84, obsolete), current);
  assert.deepEqual(current.messages.map(({ sequence }) => sequence), [450, 435, 420]);
  assert.equal(current.before, 420);
  const next = characterPage([415, 405, 391], 391);
  const extended = updateCharacterChat(latest, appendChatPage(current, 420, next));
  assert.deepEqual(extended.messages.map(({ sequence }) => sequence), [450, 435, 420, 415, 405, 391]);
  assert.equal(extended.before, 391);
  assert.deepEqual(updateCharacterChat(characterPage([], null, null), extended), { head: 0, messages: [], before: null });
});

test("imports the publisher format into a non-extractable key", async () => {
  const imported = await importChatKey(token);
  assert.equal(imported.keyId, createHash("sha256").update(raw).digest("hex"));
  assert.equal(imported.key.extractable, false);
  await assert.rejects(crypto.subtle.exportKey("raw", imported.key));
  const generated = await generateChatKey();
  assert.equal((await importChatKey(generated.token)).keyId, generated.keyId);
  await assert.rejects(importChatKey(token + "="), { code: "invalidKey" });
  await assert.rejects(importChatKey(token.slice(0, -1) + "B"), { code: "invalidKey" });
});

test("authenticates the publisher's binding, packet ID, time and ciphertext", async () => {
  const nonce = Buffer.from("9bf43e1df7e98f8ea14cfddf", "hex");
  const cipher = createCipheriv("aes-256-gcm", raw, nonce);
  cipher.setAAD(Buffer.from(`sroster-chat-v1\nreceived\n${binding}\n${id}\n${at}`));
  const sealed = Buffer.concat([cipher.update(JSON.stringify(message)), cipher.final(), cipher.getAuthTag()]);
  const packet = { id, at, nonce: nonce.toString("base64url"), ciphertext: sealed.toString("base64url") };
  const { key } = await importChatKey(token);
  assert.deepEqual(await openReceivedChat(key, binding, packet), message);
  const wrong = await generateChatKey();
  await assert.rejects(openReceivedChat(wrong.key, binding, packet));
  await assert.rejects(openReceivedChat(key, id, packet));
  await assert.rejects(openReceivedChat(key, binding, { ...packet, at: at + 1 }));
  await assert.rejects(openReceivedChat(key, binding, { ...packet, id: binding }));
  sealed[0] ^= 1;
  await assert.rejects(openReceivedChat(key, binding, { ...packet, ciphertext: sealed.toString("base64url") }));
});

test("seals outgoing content for one game login without exposing destination or text", async () => {
  const { key } = await importChatKey(token);
  const session = "d".repeat(32);
  const body = { channel: "private", target: "FixtureRecipient", text: "Synthetic outgoing chat" };
  const packet = await sealChatSend(key, binding, session, "private", body.target, body.text);
  assert.deepEqual(Object.keys(packet).sort(), ["binding", "ciphertext", "id", "nonce", "session"]);
  assert.ok(!JSON.stringify(packet).includes(body.target));
  assert.ok(!JSON.stringify(packet).includes(body.text));
  const sealed = Buffer.from(packet.ciphertext, "base64url");
  const decipher = createDecipheriv("aes-256-gcm", raw, Buffer.from(packet.nonce, "base64url"));
  decipher.setAAD(Buffer.from(`sroster-chat-v1\nsend\n${binding}\n${packet.id}\n${session}`));
  decipher.setAuthTag(sealed.subarray(-16));
  assert.deepEqual(JSON.parse(Buffer.concat([decipher.update(sealed.subarray(0, -16)), decipher.final()]).toString("utf-8")), body);
  await assert.rejects(sealChatSend(key, binding, session, "private", null, body.text), { code: "invalidRecipient" });
  await assert.rejects(sealChatSend(key, binding, session, "party", body.target, body.text), { code: "unexpectedRecipient" });
  await assert.rejects(sealChatSend(key, binding, session, "party", null, "a\nb"), { code: "invalidMessage" });
  await assert.rejects(sealChatSend(key, binding, session, "party", null, "😀".repeat(129)), { code: "invalidMessage" });
});
