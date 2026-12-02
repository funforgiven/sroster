import assert from "node:assert/strict";
import { test } from "node:test";
import { characterRemovalRequest } from "../src/lib/character-removal.ts";

const blade = { id: 7, server: "Legion", name: "Blade", received_at: 123 };
const otherBlade = { ...blade, id: 9, server: "Different server" };

test("character removal requires an explicit mode and the exact confirmation word", () => {
  assert.equal(characterRemovalRequest([blade], null, "DELETE"), null);
  assert.equal(characterRemovalRequest([blade], "delete", "delete"), null);
  assert.equal(characterRemovalRequest([blade], "delete_and_ignore", "DELETE "), null);
  assert.equal(characterRemovalRequest([], "delete", "DELETE"), null);
});

test("character removal sends the reviewed IDs even for identical names on distinct servers", () => {
  assert.deepEqual(characterRemovalRequest([blade], "delete", "DELETE"), {
    characters: [7], mode: "delete", confirmation: "DELETE",
  });
  assert.deepEqual(characterRemovalRequest([otherBlade], "delete_and_ignore", "DELETE"), {
    characters: [9], mode: "delete_and_ignore", confirmation: "DELETE",
  });
  assert.deepEqual(characterRemovalRequest([blade, otherBlade], "delete_and_ignore", "DELETE"), {
    characters: [7, 9], mode: "delete_and_ignore", confirmation: "DELETE",
  });
});
