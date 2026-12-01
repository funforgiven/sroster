import assert from "node:assert/strict";
import test from "node:test";
import { equipmentRange, formattedEquipmentInstance, sameEquipmentStats } from "../src/lib/equipment-stats.ts";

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

test("shows native values alongside rolls and preserves known rolls without values", () => {
  assert.deepEqual(formattedEquipmentInstance({ physical_attack: 51, critical: 100 }, { physical_attack: [156, 256] }, "en"), [
    { key: "physical_attack", value: "156–256 (+51%)" },
    { key: "critical", value: "100%" },
  ]);
});
