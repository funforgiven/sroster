import assert from "node:assert/strict";
import test from "node:test";
import { matchReversePlaces, sharedReverseChoices } from "../src/lib/reverse-destinations.ts";

test("a Reverse target must match the exact name in every reporter's choices", () => {
  assert.deepEqual(sharedReverseChoices([
    ["West Gate", "East Gate", "West Gate", "Old Town", null, ""],
    ["East Gate", "West Gate", "OLD TOWN"],
    ["West Gate", "East Gate"],
  ]), ["West Gate", "East Gate"]);
  assert.deepEqual(sharedReverseChoices([["Izmir"], ["izmir"]]), []);
});

test("missing catalog reports stay distinct from a known empty set of shared places", () => {
  assert.equal(sharedReverseChoices([]), undefined);
  assert.equal(sharedReverseChoices([["West Gate"], undefined]), undefined);
  assert.equal(sharedReverseChoices([[], null]), undefined);
  assert.deepEqual(sharedReverseChoices([["West Gate"], []]), []);
  assert.deepEqual(sharedReverseChoices([["West Gate"], ["East Gate"]]), []);
});

test("place search folds case and returns the original names for command targets", () => {
  const places = ["Alexandria (South)", "Alexandria (North)", "Étang"];
  assert.deepEqual(matchReversePlaces(places, " aLEXAndria  "), places.slice(0, 2));
  assert.deepEqual(matchReversePlaces(places, " ÉTANG "), [places[2]]);
  assert.deepEqual(matchReversePlaces(places, "wrong"), []);
  assert.deepEqual(matchReversePlaces(places, " "), places);
});
