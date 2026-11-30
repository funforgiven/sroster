import assert from "node:assert/strict";
import { test } from "node:test";
import {
  canOpenPanel,
  characterGroups,
  characterPanels,
  parseCharacterPanel,
  selectedCharacterPanel,
  simpleCharacterPanels,
  simplePanels,
} from "../src/lib/character-panels.ts";

test("the Simple direct panels and More preserve every eligible Full destination", () => {
  const full = characterGroups.flatMap((group) => group.panels);
  assert.equal(new Set(full).size, full.length);
  assert.deepEqual([...full].sort(), Object.keys(characterPanels).sort());
  assert.deepEqual(simplePanels, ["overview", "statistics", "map", "inventory", "training"]);
  for (const owner of [true, false]) {
    const allowed = full.filter((panel) => canOpenPanel(panel, owner));
    for (const panel of allowed) {
      const direct = simpleCharacterPanels(panel, owner);
      const more = allowed.filter((extra) => !direct.includes(extra));
      assert.deepEqual([...direct, ...more].sort(), [...allowed].sort());
      if (simplePanels.includes(panel)) assert.deepEqual(direct, simplePanels);
      else assert.deepEqual(direct, [...simplePanels, panel]);
    }
  }
});

test("a deep link selects the same panel in either layout and private panels require ownership", () => {
  for (const invalid of [undefined, ["map"], "unknown", "__proto__", "constructor"]) {
    assert.equal(parseCharacterPanel(invalid), undefined);
  }
  for (const panel of ["map", "attack", "protection", "town", "guild-storage", "stall", "trade", "quest", "pet"]) {
    assert.equal(selectedCharacterPanel(parseCharacterPanel(panel), false), panel);
  }
  for (const panel of ["chat", "sharing"]) {
    assert.equal(selectedCharacterPanel(parseCharacterPanel(panel), false), "overview");
    assert.equal(selectedCharacterPanel(parseCharacterPanel(panel), true), panel);
  }
  assert.deepEqual(simpleCharacterPanels("chat", false), simplePanels);
  assert.deepEqual(simpleCharacterPanels("sharing", false), simplePanels);
});

test("Trade, Alchemy, Quest and Pet belong to Economy and are reachable through Simple More", () => {
  const economy = characterGroups.find((group) => group.label === "Economy");
  for (const panel of ["trade", "alchemy", "quest", "pet"] as const) {
    assert.ok(economy?.panels.includes(panel));
    assert.ok(!simplePanels.includes(panel));
  }
});
