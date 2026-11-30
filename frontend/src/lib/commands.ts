import type { Character } from "./api";
export const botActions = {
  start_bot: "Start bot",
  stop_bot: "Stop bot",
  return_to_town: "Return to town",
  disconnect: "Disconnect",
} as const;
export type BotAction = keyof typeof botActions;
export const tradeActions = { start_trade: "Start auto trade", stop_trade: "Stop auto trade" } as const;
export type TradeAction = keyof typeof tradeActions;
export const alchemyActions = {
  add_alchemy_plus: "Add Plus job",
  start_alchemy: "Start alchemy",
  stop_alchemy: "Stop alchemy",
  clear_alchemy_queue: "Clear alchemy queue",
} as const;
export type AlchemyAction = keyof typeof alchemyActions;
export function available(action: BotAction, member: Character) {
  if (member.bot_controls !== true) return false;
  if (action === "return_to_town") return member.return_controls === true;
  if (action === "disconnect") return member.disconnect_controls === true;
  return true;
}
export function travelDescription(action: BotAction, count: number) {
  if (action === "return_to_town")
    return count === 1
      ? "Use one return scroll?"
      : "Use one return scroll on each of the " + count + " characters?";
  if (action === "disconnect")
    return count === 1
      ? "Disconnect this character from the game?"
      : "Disconnect all " + count + " characters from the game?";
}
