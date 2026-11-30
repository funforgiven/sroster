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
  assert.equal(currentDashboardPage("/news/first-update"), "/news");
  assert.equal(currentDashboardPage("/layouts/preview"), "/layouts");
  assert.equal(currentDashboardPage("/history/"), "/history");
  assert.equal(currentDashboardPage("/account"), "/account");
  assert.equal(currentDashboardPage("/feedback/review/entry"), "feedback");
  assert.equal(isPrimaryPage("character"), true);
  assert.equal(isPrimaryPage("/history"), true);
  assert.equal(isPrimaryPage("/notes"), false);
  assert.equal(isPrimaryPage("/account"), false);
});

test("public profile and OBS routes have no private navigation destination", () => {
  for (const path of ["/shared", "/stream", "/marketplace", "/newsroom", "/accounting"]) {
    assert.equal(currentDashboardPage(path), null);
    assert.equal(isPrimaryPage(currentDashboardPage(path)), false);
  }
});
