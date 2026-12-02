import assert from "node:assert/strict";
import { test } from "node:test";
import { applyAutoNames, learnedBookLevels, masteryBooks, missingAutoNames } from "../src/lib/mastery-tree.ts";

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
