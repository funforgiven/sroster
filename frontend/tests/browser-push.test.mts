import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { test } from "node:test";
import { resetBrowserPush } from "../src/lib/browser-push.ts";

test("browser reset uses the exact subscription digest and waits for authorization", async () => {
  const endpoint = "https://fcm.googleapis.com/wp/local-fixture";
  const digest = createHash("sha256").update(endpoint).digest("hex");
  const calls: string[] = [];
  const subscription = { endpoint, unsubscribe: async () => { calls.push("unsubscribe"); return true; } };
  const manager = { getSubscription: async () => subscription };
  const authorize = async (observed: string | null) => {
    calls.push("authorize");
    assert.equal(observed, digest);
    assert.equal(calls.includes("unsubscribe"), false);
  };
  assert.equal(await resetBrowserPush(manager, authorize, () => true), true);
  assert.deepEqual(calls, ["authorize", "unsubscribe"]);
});

test("browser reset leaves foreign, replaced and stale-session subscriptions alone", async () => {
  let unsubscribed = 0;
  const unsubscribe = async () => { unsubscribed += 1; return true; };
  const original = { endpoint: "https://fcm.googleapis.com/wp/original", unsubscribe };
  const replacement = { endpoint: "https://fcm.googleapis.com/wp/replacement", unsubscribe };
  let local = original;
  let current = true;
  const manager = { getSubscription: async () => local };
  const denied = new Error("Enrolled to a different account");
  await assert.rejects(resetBrowserPush(manager, async () => { throw denied; }, () => current), denied);
  assert.equal(await resetBrowserPush(manager, async () => { local = replacement; }, () => current), false);
  assert.equal(await resetBrowserPush(manager, async () => { current = false; }, () => current), false);
  assert.equal(await resetBrowserPush(manager, async () => assert.fail("Stale request"), () => current), false);
  assert.equal(unsubscribed, 0);
});

test("a missing local subscription clears the server association without a native call", async () => {
  assert.equal(await resetBrowserPush({ getSubscription: async () => null }, async (digest) => {
    assert.equal(digest, null);
  }, () => true), true);
});
