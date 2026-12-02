import assert from "node:assert/strict";
import { test } from "node:test";
import { profileSwitchChoices } from "../src/lib/profile-switch.ts";

test("the picker keeps the native default and exact profile names", () => {
  const names = ["", "İpek Yolu", "Town", "İpek Yolu", 3];
  assert.deepEqual(profileSwitchChoices("", names), ["", "İpek Yolu", "Town"]);
  assert.deepEqual(profileSwitchChoices("İpek Yolu", names), ["", "İpek Yolu", "Town"]);
  assert.equal(profileSwitchChoices("İpek yolu", names), null);
});

test("a single active profile and an unavailable catalog are distinct", () => {
  assert.deepEqual(profileSwitchChoices("Camp", ["Camp"]), ["Camp"]);
  assert.equal(profileSwitchChoices("Camp", ["Town"]), null);
  assert.equal(profileSwitchChoices("Camp", undefined), null);
});
