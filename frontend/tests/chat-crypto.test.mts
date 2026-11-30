import assert from "node:assert/strict";
import { createCipheriv, createDecipheriv, createHash } from "node:crypto";
import { test } from "node:test";
import { generateChatKey, importChatKey, openReceivedChat, sealChatSend } from "../src/lib/chat-crypto.ts";
import { allChatCategories, chatCategory, matchesChatSearch } from "../src/lib/chat-categories.ts";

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

test("imports the publisher format into a non-extractable key", async () => {
  const imported = await importChatKey(token);
  assert.equal(imported.keyId, createHash("sha256").update(raw).digest("hex"));
  assert.equal(imported.key.extractable, false);
  await assert.rejects(crypto.subtle.exportKey("raw", imported.key));
  const generated = await generateChatKey();
  assert.equal((await importChatKey(generated.token)).keyId, generated.keyId);
  await assert.rejects(importChatKey(token + "="));
  await assert.rejects(importChatKey(token.slice(0, -1) + "B"));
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
  await assert.rejects(sealChatSend(key, binding, session, "private", null, body.text));
  await assert.rejects(sealChatSend(key, binding, session, "party", body.target, body.text));
  await assert.rejects(sealChatSend(key, binding, session, "party", null, "a\nb"));
  await assert.rejects(sealChatSend(key, binding, session, "party", null, "😀".repeat(129)));
});
