export const partyMemberActions = [
  { id: "invite-add", list: "Accept and invite list",
    panel: "party", key: "party.InviteList", unit: "invite_rules", operation: "add" },
  { id: "invite-remove", list: "Accept and invite list",
    panel: "party", key: "party.InviteList", unit: "invite_rules", operation: "remove" },
  { id: "resurrect-add", list: "Players to resurrect",
    panel: "attack", key: "revive.ResurrectList", unit: "player_names", operation: "add" },
  { id: "leader-add", list: "Party leader list",
    panel: "party", key: "party.Party Leader Names", unit: "player_names", operation: "add" },
  { id: "protect-add", list: "Party members to protect",
    panel: "attack", key: "skills.ProtectPartyMembersList", unit: "player_names", operation: "add" },
  { id: "protect-remove", list: "Party members to protect",
    panel: "attack", key: "skills.ProtectPartyMembersList", unit: "player_names", operation: "remove" },
  { id: "protect-clear", list: "Party members to protect",
    panel: "attack", key: "skills.ProtectPartyMembersList", unit: "player_names", operation: "clear" },
] as const;

export type PartyMemberAction = typeof partyMemberActions[number];
export type PartyListPermissions = Record<PartyMemberAction["panel"], boolean>;

export function allowedPartyMemberActions(permissions: PartyListPermissions) {
  return partyMemberActions.filter(({ panel }) => permissions[panel]);
}

export function nextMemberList(action: PartyMemberAction, member: string, saved: string[]): string[] | null {
  if (action.operation === "clear") return saved.length ? [] : null;
  if (!/^[A-Za-z0-9_]{1,64}$/.test(member)) return null;
  const entry = action.unit === "invite_rules" ? `^${member}$` : member;
  if (action.operation === "remove") {
    return saved.includes(entry) ? saved.filter((value) => value !== entry) : null;
  }
  return saved.length < 48 && !saved.includes(entry) ? [...saved, entry] : null;
}
