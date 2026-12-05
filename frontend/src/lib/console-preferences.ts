import { consoleLogCategories, consoleTopicCopy } from "./console-copy.ts";

export type ConsoleTopic = keyof typeof consoleTopicCopy;
export type ConsoleLogCategory = keyof typeof consoleLogCategories;
export type ConsoleSource = "events" | "commands" | "log";
export type ConsolePreferences = {
  revision: number;
  sources: ConsoleSource[];
  topics: ConsoleTopic[];
  log_categories: ConsoleLogCategory[];
};
export const consoleTopics = Object.keys(consoleTopicCopy) as ConsoleTopic[];
export const nativeCategories = Object.keys(consoleLogCategories) as ConsoleLogCategory[];
export const consoleDefaults: ConsolePreferences = {
  revision: 0, sources: ["events", "commands"], topics: consoleTopics, log_categories: nativeCategories,
};
export function criticalConsole(current: ConsolePreferences): ConsolePreferences {
  return { revision: current.revision, sources: ["events", "commands", "log"],
    topics: ["rare_items", "levels", "deaths", "returns"], log_categories: ["experience", "town"] };
}
export function setChoice<T>(selected: T[], value: T, enabled: boolean) {
  return enabled ? [...selected.filter((choice) => choice !== value), value] : selected.filter((choice) => choice !== value);
}
