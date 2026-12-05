import { commandActionCopy, commandStatusCopy, consoleCopy, consoleLogCategories, nativeLogCopy } from "./console-copy.ts";
import { returnReason, rosterSummaryCopy } from "./roster-summary.ts";
import { describe, eventKindLabel, type HistoryEvent } from "./history-events.ts";
import { copyFor, type Locale } from "./locale.ts";

type NativeLog = {
  source: "log";
  kind: string;
  category: string;
  amount: number | null;
  x: number | null;
  y: number | null;
  label: string | null;
  sp?: number;
  version?: string;
  python_version?: string;
};

type Command = { source: "command"; kind: string; status: string; arrival_observed?: boolean };

export type ConsoleEntry = { id: number; at: number; character: string } & (
  | (HistoryEvent & { source: "event" })
  | NativeLog
  | Command
);

function nativeMessage(entry: NativeLog, locale: Locale): string {
  const t = copyFor(nativeLogCopy, locale);
  const number = (value: number | null | undefined) => value?.toLocaleString(locale) ?? "—";
  switch (entry.kind) {
    case "walk": return t("walk", { x: number(entry.x), y: number(entry.y) });
    case "movement_obstacle": return t("movementObstacle");
    case "script_teleport": return t("scriptTeleport");
    case "gold_pickup": return t("goldPickup", { amount: number(entry.amount) });
    case "gold_deposit": return t("goldDeposit", { amount: number(entry.amount) });
    case "experience_gain": return t("experience", { xp: number(entry.amount), sp: number(entry.sp) });
    case "character_level_up": return t("levelUp");
    case "mastery_level_up": return t("masteryUp", { name: entry.label ?? t("mastery"), level: number(entry.amount) });
    case "skill_level_up": return t("skillUp", { name: entry.label ?? t("skill") });
    case "return_to_town_plugin":
      return entry.label ? copyFor(rosterSummaryCopy, locale)(returnReason(entry.label)) : t("townReturn");
    case "return_to_town_native":
      return copyFor(rosterSummaryCopy, locale)("native");
    case "town_loaded": return t("townLoaded");
    case "blacksmith_enter": return t("blacksmithEnter");
    case "repair_item": return entry.label ? t("repairItem", { name: entry.label }) : t("repairEquipment");
    case "storage_enter": return t("storageEnter");
    case "store_item": return entry.label ? t("storeItem", { name: entry.label }) : t("storeUnknownItem");
    case "plugin_loaded": return t("pluginLoaded", {
      name: entry.label ?? t("plugin"), version: entry.version ?? "—", python: entry.python_version ?? "—",
    });
    case "plugin_connected": return t("pluginConnected", { name: entry.label ?? t("plugin") });
    default: return Object.hasOwn(consoleLogCategories, entry.category)
      ? copyFor(consoleLogCategories, locale)(entry.category as keyof typeof consoleLogCategories)
      : copyFor(consoleCopy, locale)("sourceLog");
  }
}

export function commandReceiptStatus(action: string, status: string, locale: Locale, arrived?: boolean): string {
  const state = (action === "reverse_return" || action === "return_to_town") && status === "done"
    ? (arrived ? "arrivalObserved" : "requestedInPhBot")
    : status;
  return Object.hasOwn(commandStatusCopy, state)
    ? copyFor(commandStatusCopy, locale)(state as keyof typeof commandStatusCopy) : state;
}

export function commandActionLabel(action: string, locale: Locale): string {
  return Object.hasOwn(commandActionCopy, action)
    ? copyFor(commandActionCopy, locale)(action as keyof typeof commandActionCopy) : action;
}

function commandMessage(entry: Command, locale: Locale): string {
  const action = commandActionLabel(entry.kind, locale);
  return `${action} · ${commandReceiptStatus(entry.kind, entry.status, locale, entry.arrival_observed)}`;
}

export function consoleMessage(entry: ConsoleEntry, locale: Locale): string {
  if (entry.source === "log") return nativeMessage(entry, locale);
  if (entry.source === "command") return commandMessage(entry, locale);
  const detail = describe(entry, locale);
  return eventKindLabel(entry.kind, locale) + (detail === "—" ? "" : " · " + detail);
}
