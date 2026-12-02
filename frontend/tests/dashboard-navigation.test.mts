import assert from "node:assert/strict";
import { test } from "node:test";
import {
  currentDashboardPage,
  dashboardCharacterId,
  desktopGroups,
  isPrimaryPage,
  otherDashboardPages,
  primaryPages,
} from "../src/lib/dashboard-navigation.ts";
import { galleryOrigin } from "../src/lib/layout-gallery-origin.ts";
import { copyFor, localeNames, type Locale } from "../src/lib/locale.ts";
import { watchRosterSocket } from "../src/lib/roster-connection.ts";
import { shellCopy } from "../src/lib/shell-copy.ts";

test("desktop and phone offer the same navigation destinations", () => {
  const desktop = desktopGroups.flat();
  const mobile = [...primaryPages, ...otherDashboardPages];
  assert.deepEqual([...desktop].sort(), [...mobile].sort());
  assert.equal(new Set(desktop).size, desktop.length);
  assert.deepEqual(primaryPages, ["/", "/map", "/history", "/alerts"]);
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
