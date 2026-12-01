import type { Character } from "./api";
import { copyFor, type Locale } from "./locale.ts";
import { travelCopy } from "./roster-table-copy.ts";
export const botActions = ["start_bot", "stop_bot", "return_to_town", "disconnect"] as const;
export type BotAction = (typeof botActions)[number];
export type TradeAction = "start_trade" | "stop_trade";
export type AlchemyAction = "add_alchemy_plus" | "start_alchemy" | "stop_alchemy" | "clear_alchemy_queue";
export function available(action: BotAction, member: Character) {
  if (member.bot_controls !== true) return false;
  if (action === "return_to_town") return member.return_controls === true;
  if (action === "disconnect") return member.disconnect_controls === true;
  return true;
}
export function travelDescription(action: BotAction, count: number, locale: Locale = "en") {
  const t = copyFor(travelCopy, locale);
  const values = { count: count.toLocaleString(locale) };
  if (action === "return_to_town") return t(count === 1 ? "returnOne" : "returnMany", values);
  if (action === "disconnect") return t(count === 1 ? "disconnectOne" : "disconnectMany", values);
}
