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
