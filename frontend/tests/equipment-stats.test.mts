import assert from "node:assert/strict";
import test from "node:test";
import { equipmentRange, formattedEquipmentInstance } from "../src/lib/equipment-stats.ts";

test("localizes base ranges and keeps distinct display units", () => {
  assert.equal(equipmentRange("physical_attack", [2616, 3178], "en"), "2,616–3,178");
  assert.equal(equipmentRange("physical_absorption", [0.2, 0.3], "tr"), "0,2–0,3 %");
  assert.equal(equipmentRange("attack_distance", [0.6, 0.6], "de"), "0,6 m");
});

test("shows native values alongside rolls and preserves known rolls without values", () => {
  assert.deepEqual(formattedEquipmentInstance({ physical_attack: 51, critical: 100 }, { physical_attack: [156, 256] }, "en"), [
    { key: "physical_attack", value: "156–256 (+51%)" },
    { key: "critical", value: "100%" },
  ]);
});

test("item card roll percentages use the same five formats as item pictures", () => {
  for (const [locale, zero, full] of [
    ["en", "0%", "100%"], ["tr", "%0", "%100"], ["de", "0\u00a0%", "100\u00a0%"],
    ["es", "0\u00a0%", "100\u00a0%"], ["pt-BR", "0%", "100%"],
  ] as const) {
    assert.deepEqual(formattedEquipmentInstance({ attack_rate: 0, critical: 100 }, { critical: [15, 15] }, locale), [
      { key: "attack_rate", value: zero },
      { key: "critical", value: `15 (+${full})` },
    ]);
  }
});
