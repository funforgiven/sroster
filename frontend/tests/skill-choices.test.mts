import assert from "node:assert/strict";
import { test } from "node:test";
import { nativeNameMatcher } from "../src/lib/native-labels.ts";
import { allowsSkill, unavailableSkillAdditions, type SkillOption } from "../src/lib/skill-choices.ts";

const options: SkillOption[] = [
  { name: "Normal Attack", level: 0, normal_only: true, groups: ["attack"] },
  { name: "IŞIK ", level: 8, normal_only: false, groups: ["buff", "healing"] },
  { name: "İnci", level: 7, normal_only: false, groups: [] },
  { name: "Revive", level: 9, normal_only: false, groups: ["resurrect"] },
];

test("native skill search preserves exact add values and eligible action groups", () => {
  const matches = nativeNameMatcher("ışık", "tr");
  assert.deepEqual(options.filter((option) => matches(option.name)).map(({ name }) => name), ["IŞIK "]);
  assert.equal(allowsSkill(options[0], "attack"), true);
  assert.equal(allowsSkill(options[0], "healing"), false);
  assert.equal(allowsSkill(options[2], "healing"), true);
  assert.equal(allowsSkill(options[2], "resurrect"), false);
  assert.equal(allowsSkill(options[3], "resurrect"), true);
});

test("an open review reports newly unavailable skills and preserves saved occurrences", () => {
  const saved = ["Legacy ", "Legacy ", "Old"];
  const draft = ["Old", "IŞIK ", "Legacy ", "Legacy "];
  assert.deepEqual(unavailableSkillAdditions(saved, draft, "healing", options), []);
  assert.deepEqual(unavailableSkillAdditions(saved, draft, "healing", []), ["IŞIK "]);
  assert.deepEqual(unavailableSkillAdditions(saved, ["Old", "Legacy "], "healing", []), []);
  assert.deepEqual(unavailableSkillAdditions(saved, ["IŞIK"], "healing", options), ["IŞIK"]);
  assert.deepEqual(unavailableSkillAdditions(saved, ["Legacy ", "Legacy ", "Legacy "], "healing", options), ["Legacy "]);
  assert.deepEqual(unavailableSkillAdditions([], ["Revive", "Revive"], "resurrect", options), ["Revive"]);
  assert.deepEqual(unavailableSkillAdditions([], ["İnci"], "resurrect", options), ["İnci"]);
});
