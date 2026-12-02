import assert from "node:assert/strict";
import { test } from "node:test";
import { applyAutoNames, autoMasteryChanges, learnedBookLevels, learnedSkillsOutsideBooks, masteryBooks, missingAutoNames } from "../src/lib/mastery-tree.ts";
import { nativeNameMatcher } from "../src/lib/native-labels.ts";

test("books stay scoped to a mastery and series zero uses unlock order", () => {
  const books = masteryBooks([
    { mastery: 3, id: 20, name: "Second book", series: 0, required_level: 20 },
    { mastery: 4, id: 20, name: "Other discipline", series: 0, required_level: 9 },
    { mastery: 3, id: 25, name: "First book", series: 0, required_level: 10 },
    { mastery: 3, id: 26, name: "Unassigned", series: null, required_level: 30 },
  ]);
  assert.deepEqual(books.get(3)?.get(0)?.map(({ name }) => name), ["First book", "Second book"]);
  assert.equal(books.get(4)?.get(0)?.[0].name, "Other discipline");
  assert.equal(books.get(3)?.get(null)?.[0].name, "Unassigned");
});

test("levels link by native book and mastery, and automation keeps exact ordered names", () => {
  const base = { id: 99, name: "Aura ", mastery: 3, book: 20, level: 18, active: false, can_cast: true };
  const levels = learnedBookLevels([base, { ...base, id: 100, level: 22 },
    { ...base, id: 101, mastery: 4, level: 11 }, { ...base, id: 102, book: undefined, level: 55 }]);
  assert.deepEqual([...levels], [["3:20", 22], ["4:20", 11]]);
  const saved = ["Legacy", "Aura "];
  const selected = ["Aura ", "Aura", "Later", "Later"];
  assert.deepEqual(applyAutoNames(saved, selected, true), ["Legacy", "Aura ", "Aura", "Later"]);
  assert.deepEqual(applyAutoNames(saved, selected, false), ["Legacy"]);
  assert.equal(applyAutoNames(saved, ["Aura "], true), saved);
});

test("a mastery review retains saved native names and flags newly unavailable choices", () => {
  const saved = ["Legacy"];
  const draft = ["Legacy", "Aura ", "New book"];
  assert.deepEqual(missingAutoNames(saved, draft, ["Aura ", "New book"]), []);
  assert.deepEqual(missingAutoNames(saved, draft, ["Aura"]), ["Aura ", "New book"]);
  assert.deepEqual(missingAutoNames(saved, ["Legacy"], []), []);
});

test("untouched auto-leveling settings follow the latest native save", () => {
  const before = { gap: 0, masteries: ["Fire"], skills: ["Aura ", "Shield"] };
  const edited = { ...before, skills: ["Shield", "Aura "] };
  const draft = autoMasteryChanges(before, edited);
  const latest = { ...before, gap: 3, masteries: ["Fire", "Cold"] };
  assert.deepEqual(draft, { skills: ["Shield", "Aura "] });
  assert.deepEqual({ ...latest, ...draft }, { gap: 3, masteries: ["Fire", "Cold"], skills: ["Shield", "Aura "] });
  assert.deepEqual(autoMasteryChanges(latest, { ...latest, skills: [] }), { skills: [] });
  assert.deepEqual(autoMasteryChanges(latest, { ...latest, skills: [...latest.skills] }), {});
});

test("partial book catalogs retain observed skill names and match book identity within each mastery", () => {
  const base = { id: 10, name: "İnci", mastery: 3, book: 20, level: 18, active: false, can_cast: true };
  const skills = [
    base,
    { ...base, id: 11, mastery: 4 },
    { ...base, id: 12, name: "IŞIK " },
    { ...base, id: 13, name: "İnci", book: undefined },
    { ...base, id: 14, mastery: null, book: undefined },
  ];
  const catalog = [{ mastery: 3, id: 20, name: "İnci", series: 0, required_level: 12 }];
  const byMastery = learnedSkillsOutsideBooks(skills, catalog);
  assert.deepEqual(byMastery.get(3)?.map(({ id }) => id), [12, 13]);
  assert.deepEqual(byMastery.get(4)?.map(({ id }) => id), [11]);
  assert.equal(byMastery.size, 2);
  assert.deepEqual(learnedSkillsOutsideBooks(skills, null).get(3)?.map(({ id }) => id), [10, 12, 13]);
  const matches = nativeNameMatcher("ışık", "tr");
  const matched = byMastery.get(3)?.filter(({ name }) => matches(name)) ?? [];
  assert.deepEqual(applyAutoNames(["Legacy"], matched.map(({ name }) => name), true), ["Legacy", "IŞIK "]);
});

test("skill search distinguishes Turkish native names independently of browser locale", () => {
  const names = ["IŞIK", "İŞİK", "I\u0307ŞİK", "Other"];
  assert.deepEqual(names.filter(nativeNameMatcher("  ışık ", "tr")), ["IŞIK"]);
  assert.deepEqual(names.filter(nativeNameMatcher("işik", "tr")), ["İŞİK", "I\u0307ŞİK"]);
  assert.deepEqual(names.filter(nativeNameMatcher("işik", null)), ["IŞIK"]);
  assert.deepEqual(names.filter(nativeNameMatcher(" ")), names);
});
