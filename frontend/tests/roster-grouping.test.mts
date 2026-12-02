import assert from "node:assert/strict";
import test from "node:test";
import { characterSections, organizeCharacters, type Organization } from "../src/lib/roster-grouping.ts";

const characters = [
  { id: 1, name: "Cleric" },
  { id: 2, name: "Blade" },
  { id: 3, name: "Cleric" },
  { id: 4, name: "Bard" },
  { id: 5, name: "Warrior" },
];
const personal: Organization = {
  revision: 1,
  order: [5, 4, 99, 2],
  groups: [
    { id: "second", name: "Second", members: [3, 2], collapsed: true },
    { id: "first", name: "First", members: [4, 5], collapsed: false },
    { id: "hidden", name: "Hidden", members: [99], collapsed: false },
  ],
};

test("all character views use the roster's group order and saved character order", () => {
  const organized = organizeCharacters(characters, personal);
  assert.deepEqual(organized.ordered.map(({ id }) => id), [5, 4, 2, 1, 3]);
  assert.deepEqual(organized.groups.map(({ group, members }) => [group.id, members.map(({ id }) => id)]), [
    ["second", [2, 3]], ["first", [5, 4]], ["hidden", []],
  ]);
  assert.deepEqual(organized.ungrouped, [characters[0]]);
});

test("groups use each view's eligible characters and retain choices from collapsed roster groups", () => {
  const sections = characterSections([characters[0], characters[2]], personal);
  assert.deepEqual(sections.map(({ group, members }) => [group?.id, members.map(({ id }) => id)]), [
    ["second", [3]], [undefined, [1]],
  ]);
  assert.deepEqual(characterSections([], personal), []);
});

test("a viewer with no saved groups receives the original list without another viewer's groups", () => {
  assert.deepEqual(characterSections(characters), [{ group: null, members: characters }]);
  const other = { revision: 1, order: [], groups: [{ id: "mine", name: "Mine", members: [3], collapsed: false }] };
  assert.deepEqual(characterSections(characters, other).map(({ group }) => group?.name), ["Mine", undefined]);
  assert.deepEqual(characterSections(characters, personal).map(({ group }) => group?.name), ["Second", "First", undefined]);
});
