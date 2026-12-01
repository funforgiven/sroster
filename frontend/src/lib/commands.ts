import type { Character } from "./api";
import { copyFor, type Locale } from "./locale";
import { travelCopy } from "./roster-table-copy";
export const botActions = {
  start_bot: "Start bot",
  stop_bot: "Stop bot",
  return_to_town: "Return to town",
  disconnect: "Disconnect",
} as const;
export type BotAction = keyof typeof botActions;
export const tradeActions = { start_trade: "Start auto trade", stop_trade: "Stop auto trade" } as const;
export type TradeAction = keyof typeof tradeActions;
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
