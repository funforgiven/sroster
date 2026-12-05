import assert from "node:assert/strict";
import { test } from "node:test";
import { levelEtaMinutes, rosterCampPoint } from "../src/lib/roster-summary.ts";

test("next-level estimates round up to a minute and hide stale or missing rates", () => {
  assert.equal(levelEtaMinutes({ online: true, level_eta_seconds: 61 }), 2);
  assert.equal(levelEtaMinutes({ online: true, level_eta_seconds: 0 }), 0);
  assert.equal(levelEtaMinutes({ online: false, level_eta_seconds: 61 }), undefined);
  assert.equal(levelEtaMinutes({ online: true, level_eta_seconds: Infinity }), undefined);
  assert.equal(levelEtaMinutes({ online: true }), undefined);
});

test("a summary keeps the real signed training coordinates and optional cave height", () => {
  assert.deepEqual(rosterCampPoint(-24321.2, 0, -3), { x: -24321.2, y: 0, z: -3 });
  assert.deepEqual(rosterCampPoint(0, 19, null), { x: 0, y: 19, z: undefined });
  assert.equal(rosterCampPoint(-24321.2, undefined, 0), undefined);
});

import { activityLabel, defaultMetrics, dropChoices, dropKey, returnReason, returnReasons, rosterSummaryCopy, summaryMetrics } from "../src/lib/roster-summary.ts";
import type { Character } from "../src/lib/api.ts";

test("drop choices retain saved items outside the window and match native server, locale and model", () => {
  const members = [
    { id: 1, server: "S", game_locale: 22, inventory: [{ model: 3, name: "Carried" }] },
    { id: 2, server: "S", game_locale: 1, inventory: [{ model: 3, name: "Another locale" }] },
  ] as Character[];
  const saved = { server: "Other", locale: null, model: 3, label: "Last week" };
  const fromCatalog = { server: "S", locale: 22, model: 9, label: "Native catalog" };
  const choices = dropChoices(members, {
    "1": [{ locale: 22, model: 3, label: "Current drop", count: 7 }],
    "99": [{ locale: 22, model: 9, label: "Unshared", count: 8 }],
  }, [saved], [fromCatalog]);
  assert.deepEqual(choices.map((item) => item.label), ["Last week", "Current drop", "Another locale", "Native catalog"]);
  assert.equal(new Set(choices.map(dropKey)).size, 4);
});

test("all summary metrics, return reasons and preferences have five complete translations", () => {
  for (const key of [...summaryMetrics, ...returnReasons]) {
    assert.equal(rosterSummaryCopy[key].length, 5);
    assert.ok(rosterSummaryCopy[key].every((value) => value.trim().length > 0));
  }
  assert.equal(returnReason("party_repair"), "party_repair");
  assert.equal(returnReason("configure"), "unknownReason");
  assert.equal(returnReason("unrecognized native value"), "unknownReason");
  assert.ok(defaultMetrics.every((metric) => summaryMetrics.includes(metric)));
});

test("recognized native manager activities translate while unfamiliar statuses stay verbatim", () => {
  for (const [status, key] of [
    ["Botting (Attack)", "attack"], ["botting(pick)", "pick"], ["Botting ( buffs )", "buffs"],
    ["Botting", "running"], ["STOPPED", "stopped"],
  ] as const) {
    assert.equal(activityLabel(status), key);
    assert.ok(rosterSummaryCopy[key].every((value) => value.length > 0));
  }
  assert.equal(activityLabel("Native status from a later build"), undefined);
  assert.equal(activityLabel("constructor"), undefined);
});
