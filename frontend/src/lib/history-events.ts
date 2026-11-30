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
  unique: "Uniques",
  alchemy: "Alchemy",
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
  character_id: number;
  character: string;
  server: string;
};
export function describe(e: HistoryEvent): string {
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
    const elapsed = e.elapsed_seconds;
    const duration =
      elapsed == null
        ? ""
        : elapsed < 60
          ? ` · ${elapsed}s`
          : ` · ${Math.floor(elapsed / 3600)}h ${Math.floor((elapsed % 3600) / 60)}m`;
    return `${label} ${e.previous} → ${e.amount}${duration}`;
  }
  return e.label ?? (e.amount != null ? `Model ${e.amount}` : "—");
}
