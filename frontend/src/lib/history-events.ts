import type { ItemCategory } from "./item-categories";
import type { ItemFacts } from "./api";
export const kinds = {
  all: "All events",
  drops: "All drops",
  gold: "Gold",
  storage_deposit: "Personal storage deposits",
  levels: "All level ups",
  level_up: "Character level ups",
  level_down: "Character level losses",
  job_level_up: "Job level ups",
  job_level_down: "Job level losses",
  job_reset: "Job tracking reset",
  death: "Deaths",
  transport_death: "Transport deaths",
  attack: "Attacks",
  gm: "GMs",
  messages: "Messages",
  gm_message: "GM message received",
  private_message: "Private message received",
  unique: "Uniques",
  alchemy: "Alchemy",
  alchemy_attempt: "Alchemy attempts",
  connection: "Bot and connection",
  first_report: "First reports",
  reconnected: "Publisher reconnects",
  game_disconnect: "Game disconnects",
  back_in_game: "Back in game",
  hunter: "Nearby hunters or traders",
  thief: "Nearby thieves",
  offline: "Character offline",
  observed_bot_stop: "Uncommanded bot stops",
  bot_start: "Bot starts",
  bot_stop: "Bot stops",
  drop: "Item drops",
  rare_drop: "Rare drops",
};
export type HistoryEvent = {
  id: number;
  at: number;
  kind: keyof typeof kinds;
  label: string | null;
  amount: number | null;
  previous: number | null;
  elapsed_seconds: number | null;
  drop_item?: {
    source: string;
    category: Exclude<ItemCategory, "all"> | null;
    facts?: ItemFacts;
  } | null;
  character_id: number;
  character: string;
  server: string;
  alchemy_attempt?: { slot: number; success: boolean; model?: number } | null;
};
export function levelDuration(seconds: number | null): string | null {
  if (seconds == null) return null;
  if (seconds < 60) return `${seconds}s`;
  const minutes = Math.floor(seconds / 60);
  return minutes < 60
    ? `${minutes}m`
    : `${Math.floor(minutes / 60)}h ${minutes % 60}m`;
}
export function describe(e: HistoryEvent): string {
  if (e.alchemy_attempt) {
    const attempt = e.alchemy_attempt;
    const item = e.label ?? (attempt.model == null ? `Slot ${attempt.slot}` : `Model ${attempt.model}`);
    return `${item} · ${attempt.success ? "Succeeded" : "Failed"}${e.amount == null ? "" : ` · +${e.amount}`}`;
  }
  if (e.kind === "storage_deposit" && e.amount != null)
    return e.amount.toLocaleString() + " gold deposited";
  if (e.kind === "gold" && e.amount != null)
    return e.previous == null
      ? `${e.amount.toLocaleString()} gold`
      : `${e.previous.toLocaleString()} → ${e.amount.toLocaleString()} gold`;
  if (
    ["level_up", "level_down", "job_level_up", "job_level_down"].includes(
      e.kind,
    )
  ) {
    const label = e.kind.startsWith("job_") ? "Job level" : "Level";
    const elapsed = levelDuration(e.elapsed_seconds);
    return `${label} ${e.previous} → ${e.amount}${elapsed == null ? "" : " · " + elapsed}`;
  }
  return e.label ?? (e.amount != null ? `Model ${e.amount}` : "—");
}
