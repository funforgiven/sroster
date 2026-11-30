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
import { nextMemberList, partyMemberActions, type PartyMemberAction } from "../src/lib/party-member-lists.ts";
import { taxiObservationAge, taxiTimeLabel } from "../src/lib/taxi-time.ts";

test("taxi time keeps native expiry distinct from an elapsed browser estimate", () => {
  assert.equal(taxiObservationAge(90, 100, 1.9), 11);
  assert.equal(taxiObservationAge(100, 99, -1), 0);
  assert.equal(taxiObservationAge(null, 100, 0), null);
  assert.equal(taxiTimeLabel(null, 18), "—");
  assert.equal(taxiTimeLabel(-1, 2), "Elapsed at observation");
  assert.equal(taxiTimeLabel(0, null), "Elapsed at observation");
  assert.equal(taxiTimeLabel(8, 8), "Time elapsed (estimate)");
  assert.equal(taxiTimeLabel(62, 1), "1m 1s");
  assert.equal(taxiTimeLabel(3601, null), "1h 0m 1s");
});

test("party member shortcuts preserve existing rules and operate on one named list", () => {
  const action = (id: PartyMemberAction["id"]) => partyMemberActions.find((entry) => entry.id === id)!;
  const rules = ["^(Bard|Cleric)$", "^Visitor$"];
  assert.deepEqual(nextMemberList(action("invite-add"), "Bard", rules), [...rules, "^Bard$"]);
  assert.equal(nextMemberList(action("invite-add"), "Bard.*", rules), null);
  assert.equal(nextMemberList(action("invite-add"), "Visitor", rules), null);
  assert.equal(nextMemberList(action("invite-remove"), "Bard", rules), null);
  assert.deepEqual(nextMemberList(action("invite-remove"), "Visitor", rules), [rules[0]]);
  assert.deepEqual(nextMemberList(action("resurrect-add"), "Bard", ["Cleric"]), ["Cleric", "Bard"]);
  assert.deepEqual(nextMemberList(action("leader-add"), "Bard", []), ["Bard"]);
  assert.deepEqual(nextMemberList(action("protect-remove"), "Bard", ["Bard", "Other", "Bard"]), ["Other"]);
  assert.deepEqual(nextMemberList(action("protect-clear"), "Bard", ["Bard", "Other"]), []);
  assert.equal(nextMemberList(action("protect-clear"), "Bard", []), null);
  assert.equal(nextMemberList(action("protect-add"), "Bard", Array.from({ length: 48 }, (_, i) => `Player${i}`)), null);
  assert.deepEqual(rules, ["^(Bard|Cleric)$", "^Visitor$"]);
});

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
  for (const panel of ["map", "attack", "protection", "town", "auto-configure", "union-party", "guild-storage", "stall", "trade", "quest", "pet"]) {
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
