import assert from "node:assert/strict";
import { test } from "node:test";
import { allowedPartyMemberActions, nextMemberList, partyMemberActions } from "../src/lib/party-member-lists.ts";

test("Party and Attack member shortcuts follow their independent write grants", () => {
  assert.deepEqual(allowedPartyMemberActions({ party: false, attack: false }), []);
  assert.deepEqual(allowedPartyMemberActions({ party: true, attack: false }).map(({ id }) => id),
    ["invite-add", "invite-remove", "leader-add"]);
  assert.deepEqual(allowedPartyMemberActions({ party: false, attack: true }).map(({ id }) => id),
    ["resurrect-add", "protect-add", "protect-remove", "protect-clear"]);
  assert.deepEqual(allowedPartyMemberActions({ party: true, attack: true }), partyMemberActions);
});

test("shortcuts retain unrelated saved rules and keep exact native member names", () => {
  const action = (id: (typeof partyMemberActions)[number]["id"]) => partyMemberActions.find((entry) => entry.id === id)!;
  const invite = ["^Scout$", "^Healer[0-9]$"];
  assert.deepEqual(nextMemberList(action("invite-remove"), "Scout", invite), [invite[1]]);
  assert.equal(nextMemberList(action("invite-remove"), "Healer1", invite), null);
  assert.deepEqual(nextMemberList(action("invite-add"), "Guard_2", invite), [...invite, "^Guard_2$"]);
  assert.equal(nextMemberList(action("invite-add"), "Guard.*", invite), null);
  assert.deepEqual(nextMemberList(action("protect-add"), "Guard_2", ["Scout"]), ["Scout", "Guard_2"]);
});
