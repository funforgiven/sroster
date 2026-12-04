import assert from "node:assert/strict";
import { test } from "node:test";
import { QueryClient } from "@tanstack/react-query";
import {
  currentDashboardPage,
  dashboardCharacterId,
  desktopGroups,
  isPrimaryPage,
  navigationRoster,
  otherDashboardPages,
  primaryPages,
} from "../src/lib/dashboard-navigation.ts";
import { galleryOrigin } from "../src/lib/layout-gallery-origin.ts";
import { copyFor, localeNames, type Locale } from "../src/lib/locale.ts";
import { watchRosterAccess, watchRosterSocket } from "../src/lib/roster-connection.ts";
import { shellCopy } from "../src/lib/shell-copy.ts";

test("desktop and phone offer the same navigation destinations", () => {
  const desktop = desktopGroups.flat();
  const mobile = [...primaryPages, ...otherDashboardPages];
  assert.deepEqual([...desktop].sort(), [...mobile].sort());
  assert.equal(new Set(desktop).size, desktop.length);
  assert.deepEqual(primaryPages, ["/", "/map", "/history"]);
  for (const path of desktop) assert.equal(currentDashboardPage(path), path);
});

test("nested pages highlight their destination and isolate the selected reporter", () => {
  assert.equal(currentDashboardPage("/characters/42"), "character");
  assert.equal(dashboardCharacterId("/characters/42/"), "42");
  assert.equal(dashboardCharacterId("/characters/420"), "420");
  assert.equal(dashboardCharacterId("/characters/42/chat"), undefined);
  assert.equal(dashboardCharacterId("/characters/invalid"), undefined);
  assert.equal(currentDashboardPage("/layouts/preview"), "/layouts");
  assert.equal(currentDashboardPage("/history/"), "/history");
  assert.equal(currentDashboardPage("/account"), "/account");
  assert.equal(currentDashboardPage("/feedback/review/entry"), "feedback");
  assert.equal(isPrimaryPage("character"), true);
  assert.equal(isPrimaryPage("/history"), true);
  assert.equal(isPrimaryPage("/notes"), false);
  assert.equal(isPrimaryPage("/account"), false);
});

test("public profile, OBS and retired routes have no private navigation destination", () => {
  for (const path of ["/shared", "/stream", "/marketplace", "/news", "/news/first-update", "/changelog", "/accounting"]) {
    assert.equal(currentDashboardPage(path), null);
    assert.equal(isPrimaryPage(currentDashboardPage(path)), false);
  }
});

test("layout gallery restores each supported source for the same session", () => {
  const scope = "signed-in-session";
  for (const source of [
    { page: "roster", scope },
    { page: "overview", characterId: 42, scope },
    { page: "preferences", surface: "roster", scope },
    { page: "preferences", surface: "overview", scope },
  ]) {
    assert.deepEqual(galleryOrigin(source, scope), source);
    assert.equal(galleryOrigin(source, "different-session"), undefined);
    assert.equal(galleryOrigin(source, null), undefined);
  }
  assert.equal(galleryOrigin(undefined, scope), undefined);
});

test("layout gallery only accepts typed local destinations and valid character IDs", () => {
  const scope = "signed-in-session";
  for (const characterId of [0, -1, 0.5, Infinity, Number.MAX_SAFE_INTEGER + 1, "42", "/characters/42"]) {
    assert.equal(galleryOrigin({ page: "overview", characterId, scope }, scope), undefined);
  }
  assert.equal(galleryOrigin({ page: "preferences", surface: "advanced", scope }, scope), undefined);
  assert.equal(galleryOrigin({ page: "https://example.test", scope }, scope), undefined);
  assert.deepEqual(galleryOrigin({ page: "roster", scope, path: "https://example.test" }, scope), { page: "roster", scope });
});

test("a roster connection needs a snapshot even if another message arrived", ({ mock }) => {
  mock.timers.enable({ apis: ["setTimeout", "setInterval"] });
  const expired = mock.fn();
  const heartbeat = mock.fn();
  const watch = watchRosterSocket(expired, heartbeat);
  mock.timers.tick(14_999);
  watch.received();
  assert.equal(expired.mock.callCount(), 0);
  mock.timers.tick(1);
  assert.equal(expired.mock.callCount(), 1);
  watch.confirmRoster(true);
  mock.timers.tick(60_000);
  assert.equal(expired.mock.callCount(), 1);
  assert.equal(heartbeat.mock.callCount(), 0);
});

test("acknowledged heartbeats reset silence and a retired socket has no pending timer", ({ mock }) => {
  mock.timers.enable({ apis: ["setTimeout", "setInterval"] });
  const expired = mock.fn();
  const heartbeat = mock.fn();
  const watch = watchRosterSocket(expired, heartbeat);
  watch.confirmRoster(true);
  mock.timers.tick(15_000);
  assert.equal(heartbeat.mock.callCount(), 1);
  watch.received();
  mock.timers.tick(39_999);
  assert.equal(expired.mock.callCount(), 0);
  mock.timers.tick(1);
  assert.equal(expired.mock.callCount(), 1);
  const probes = heartbeat.mock.callCount();

  const replacement = watchRosterSocket(expired, heartbeat);
  replacement.confirmRoster(true);
  replacement.stop();
  replacement.received();
  mock.timers.tick(60_000);
  assert.equal(expired.mock.callCount(), 1);
  assert.equal(heartbeat.mock.callCount(), probes);
});

test("legacy roster connections work without heartbeat support", ({ mock }) => {
  mock.timers.enable({ apis: ["setTimeout", "setInterval"] });
  const expired = mock.fn();
  const heartbeat = mock.fn();
  const watch = watchRosterSocket(expired, heartbeat);
  watch.confirmRoster(false);
  mock.timers.tick(60_000);
  assert.equal(expired.mock.callCount(), 0);
  assert.equal(heartbeat.mock.callCount(), 0);
  watch.stop();
});

test("the dashboard distinguishes periodic refresh and live status in every language", () => {
  for (const locale of Object.keys(localeNames) as Locale[]) {
    const t = copyFor(shellCopy, locale);
    assert.equal(new Set([t("connecting"), t("live"), t("refreshing")]).size, 3);
    assert.equal(new Set([t("connectingDetail"), t("liveDetail"), t("refreshingDetail")]).size, 3);
    assert.ok(t("refreshing").trim());
    assert.ok(t("refreshingDetail").trim());
  }
});

test("a fallback roster read clears cached character data even when the visible roster is unchanged", async () => {
  const client = new QueryClient();
  const key = ["party", "viewer"] as const;
  const inventory = ["older-inventory", 41];
  const noteDraft = ["note-draft", "viewer"];
  client.setQueryDefaults(inventory, { meta: { characterAccess: true } });
  client.setQueryData(inventory, { rows: ["fixture item"] });
  client.setQueryData(noteDraft, "Unsaved text");
  client.setQueryData(key, { access_revision: "before", members: [] });
  let resets = 0;
  const watch = watchRosterAccess(client, key, () => {
    resets += 1;
    void client.resetQueries({ predicate: (query) => query.meta?.characterAccess === true });
  });

  client.setQueryData(["party", "another-viewer"], { access_revision: "unrelated", members: [] });
  client.setQueryData([...key, "another-projection"], { access_revision: "different-key", members: [] });
  await client.fetchQuery({ queryKey: key, queryFn: async () => ({ access_revision: "before", members: [] }) });
  assert.equal(resets, 0);

  await client.fetchQuery({ queryKey: key, queryFn: async () => ({ access_revision: "after", members: [] }) });
  assert.equal(resets, 1);
  assert.equal(client.getQueryData(inventory), undefined);
  assert.equal(client.getQueryData(noteDraft), "Unsaved text");
  watch.stop();
  client.setQueryData(key, { access_revision: "stopped" });
  assert.equal(resets, 1);
  client.clear();
});

test("a revision handled by the socket does not trigger a second fallback reset", () => {
  const client = new QueryClient();
  const key = ["party", "viewer"] as const;
  let fallbackChanges = 0;
  const watch = watchRosterAccess(client, key, () => { fallbackChanges += 1; });
  client.setQueryData(key, { access_revision: "initial" });
  assert.equal(watch.changed(undefined), false);
  assert.equal(watch.changed("socket-update"), true);
  client.setQueryData(key, { access_revision: "socket-update" });
  assert.equal(watch.changed("socket-update", true), false);
  assert.equal(watch.changed(undefined, true), true);
  assert.equal(fallbackChanges, 0);
  client.setQueryData(key, { access_revision: "initial" });
  assert.equal(fallbackChanges, 1);
  watch.stop();
  client.clear();
});

test("navigation only observes changes to character identities and connection status", () => {
  const member = { id: 1, name: "Blade", server: "Legion", online: true, level: 22, hp: 93, received_at: 100 };
  const party = { online: 1, now: 100, mean_rate: null, members: [member] };
  const nav = navigationRoster(party);
  assert.deepEqual(navigationRoster({ ...party, now: 105, members: [{ ...member, hp: 7, received_at: 105 }] }), nav);
  assert.notDeepEqual(navigationRoster({ ...party, members: [{ ...member, online: false }] }), nav);
  assert.notDeepEqual(navigationRoster({ ...party, members: [] }), nav);
});
