import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";
import { runInNewContext } from "node:vm";
import { notificationSignInHref } from "../src/lib/notification-target.ts";

const origin = "https://sroster.example.test";
const workerSource = await readFile(new URL("../public/push-worker.js", import.meta.url), "utf8");

function worker() {
  type WorkerEvent = {
    waitUntil: (pending: Promise<void>) => void;
    notification?: { close: () => void; data: { path: unknown } };
    data?: { json: () => unknown };
  };
  type Client = { url: string; focus: () => Promise<object>; navigate: () => Promise<never> };
  const listeners = new Map<string, (event: WorkerEvent) => void>();
  const windows: Client[] = [];
  const opened: string[] = [];
  const shown: { title: string; options: { lang: string; data: { path: string } } }[] = [];
  let closed = 0;
  const self = {
    location: { origin },
    navigator: { languages: ["tr-TR"] },
    clients: { matchAll: async () => windows, openWindow: async (url: string) => { opened.push(url); } },
    registration: {
      showNotification: async (title: string, options: typeof shown[number]["options"]) => { shown.push({ title, options }); },
    },
    addEventListener: (type: string, listener: (event: WorkerEvent) => void) => { listeners.set(type, listener); },
  };
  runInNewContext(workerSource, { self, URL });
  async function dispatch(type: string, effect: Omit<WorkerEvent, "waitUntil">) {
    const done = Promise.withResolvers<void>();
    listeners.get(type)!({ ...effect, waitUntil: (pending) => { void pending.then(done.resolve, done.reject); } });
    await done.promise;
  }
  return {
    windows, opened, shown,
    closed: () => closed,
    click: (path: unknown) => dispatch("notificationclick", { notification: { close: () => { closed += 1; }, data: { path } } }),
    push: (payload: unknown) => dispatch("push", { data: { json: () => payload } }),
  };
}

test("notification taps focus the exact destination or open it without navigating a draft tab", async () => {
  const active = worker();
  const focus = () => assert.fail("A tab editing different content must not receive focus");
  const navigate = () => assert.fail("A notification must not replace a draft tab");
  active.windows.push({ url: `${origin}/notes`, focus, navigate });
  let matched = 0;
  active.windows.push({ url: `${origin}/alerts`, focus: async () => { matched += 1; return {}; }, navigate });
  await active.click("/alerts");
  assert.equal(matched, 1);
  assert.deepEqual(active.opened, []);
  await active.click("/characters/10");
  assert.deepEqual(active.opened, [`${origin}/characters/10`]);
  assert.equal(active.closed(), 2);
});

test("notification paths and the sign-in link accept only exact destinations", async () => {
  const active = worker();
  active.windows.push({ url: `${origin}/notifications`, focus: async () => { throw Error("Closed"); },
    navigate: () => assert.fail("A closed window must not be navigated") });
  for (const path of ["/alerts", "/notifications", "/characters/1", "/characters/9223372036854775807"]) {
    await active.push({ lang: "pt-BR", path });
    assert.equal(active.shown.at(-1)!.options.data.path, path);
    assert.equal(active.shown.at(-1)!.options.lang, "pt-BR");
    assert.equal(new URL(notificationSignInHref(path), origin).searchParams.get("notification_target"), path);
  }
  for (const invalid of ["//example.test", "/notes", "/alerts?tab=1", "/characters/10\n",
    "/characters/01", "/characters/9223372036854775808", "/characters/10/3d", "/characters/%31"]) {
    await active.push({ path: invalid });
    assert.equal(active.shown.at(-1)!.options.data.path, "/alerts");
    assert.equal(active.shown.at(-1)!.options.lang, "tr");
    assert.equal(notificationSignInHref(invalid), "/auth/login");
  }
  await active.click("/notifications");
  await active.click("//example.test");
  assert.deepEqual(active.opened, [`${origin}/notifications`, `${origin}/alerts`]);
});
