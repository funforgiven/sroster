import assert from "node:assert/strict";
import { test } from "node:test";
import { activeQuestMatcher, questNpcLabel } from "../src/lib/quest-labels.ts";

const quest = {
  id: 17,
  name: "Işık Seferi",
  code: "Q_ISIK_17",
  npcs: [{ model: 253, name: "I\u0307zci" }, { model: 254, name: null }],
};
const definition = {
  npcs: [{ name: "Kayıt Görevlisi", code: "NPC_OFFICER" }],
  monsters: [{ name: "Kırkurdu", code: "MOB_WOLF" }],
};

test("active quest search separates native labels from case-insensitive codes and IDs", () => {
  for (const term of [" ışık ", "izci", "kırkurdu", "q_isik_17", "mob_wolf", "254", "17", ""]) {
    assert.equal(activeQuestMatcher(term, "tr")(quest, definition), true, term);
  }
  for (const term of ["işık", "ızci", "kirkurdu", "q_ısık_17"]) {
    assert.equal(activeQuestMatcher(term, "tr")(quest, definition), false, term);
  }
  assert.equal(activeQuestMatcher("işık")(quest), true);
  assert.equal(activeQuestMatcher("ışık")(quest), false);
  assert.equal(activeQuestMatcher("q_isik_17", "tr")({ ...quest, name: quest.code }), true);
});

test("search and display use active NPC models before catalog NPCs", () => {
  assert.equal(activeQuestMatcher("npc_officer", "tr")(quest, definition), false);
  assert.equal(activeQuestMatcher("görevlisi", "tr")(quest, definition), false);
  assert.equal(activeQuestMatcher("modelo", "tr")(quest, definition), false);
  assert.equal(questNpcLabel(quest.npcs, definition.npcs, (model) => `Modelo ${model}`), "I\u0307zci, Modelo 254");

  const withoutLiveNpcs = { ...quest, npcs: [] };
  assert.equal(activeQuestMatcher("npc_officer", "tr")(withoutLiveNpcs, definition), true);
  assert.equal(activeQuestMatcher("görevlisi", "tr")(withoutLiveNpcs, definition), true);
  assert.equal(activeQuestMatcher("npc_officer", "tr")(withoutLiveNpcs), false);
  assert.equal(questNpcLabel(withoutLiveNpcs.npcs, definition.npcs, String), "Kayıt Görevlisi");
});
