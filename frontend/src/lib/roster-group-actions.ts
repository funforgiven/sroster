import type { Character } from "./api";
import { available } from "./commands.ts";
import { canPerform } from "./grant-permissions.ts";

export const groupActions = ["return_to_town", "set_profile", "set_training_area", "disconnect", "mark", "share", "pick"] as const;
export type GroupAction = (typeof groupActions)[number];
export type GroupCommand = Exclude<GroupAction, "mark" | "share" | "pick">;

export function groupActionEnabled(action: GroupAction, members: readonly Character[], count: number, writable: boolean) {
  if (action === "pick") return members.length > 0;
  if (!writable || count < 1 || count > 100 || members.length !== count) return false;
  if (action === "mark") return true;
  if (action === "share") return members.every((member) => member.access === "owner");

  const permission = action === "set_training_area" ? "training_area" : "run_bot";
  return members.every((member) => member.online && member.bot_controls === true && canPerform(member, permission)
    && (action === "set_profile" || action === "set_training_area" || available(action, member)));
}

export function groupReviewScope(members: readonly Character[], count: number) {
  return JSON.stringify([count, members.map(({ id, access, permissions }) =>
    [id, access, [...(permissions ?? [])].sort()] as const
  ).sort(([left], [right]) => left - right)]);
}
