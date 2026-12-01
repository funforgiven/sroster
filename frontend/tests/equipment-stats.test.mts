import assert from "node:assert/strict";
import test from "node:test";
import { equipmentRange, sameEquipmentStats } from "../src/lib/equipment-stats.ts";

test("localizes base ranges and keeps distinct display units", () => {
  assert.equal(equipmentRange("physical_attack", [2616, 3178], "en"), "2,616–3,178");
  assert.equal(equipmentRange("physical_absorption", [0.2, 0.3], "tr"), "0,2–0,3 %");
  assert.equal(equipmentRange("attack_distance", [0.6, 0.6], "de"), "0,6 m");
});

test("picture identity compares base-stat contents and distinguishes missing bounds", () => {
  assert.equal(sameEquipmentStats({ physical_attack: [15, 18] }, { physical_attack: [15, 18] }), true);
  assert.equal(sameEquipmentStats({ physical_attack: [15, 18] }, { physical_attack: [15, 19] }), false);
  assert.equal(sameEquipmentStats({ physical_attack: [15, 18] }, {}), false);
});
