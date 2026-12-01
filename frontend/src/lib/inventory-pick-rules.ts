import type { Item, PickRuleSource } from "./api";

export const inventoryRuleFlags = [
  "pick", "pet_pick", "sell", "store", "store_guild", "take_storage", "take_guild", "drop",
] as const;
export type InventoryRuleFlag = (typeof inventoryRuleFlags)[number];
export type InventoryRuleChanges = Partial<Record<InventoryRuleFlag, boolean>>;
export type InventoryRuleRow = { id: number; code: string | null }
  & Partial<Record<InventoryRuleFlag, boolean | null>>;
export type InventoryRuleFrame = {
  status: "unavailable" | "waiting" | "ready";
  fresh: boolean;
  revision: string | null;
  source: PickRuleSource | null;
  edit_profile: string | null;
  rows: InventoryRuleRow[];
};

export function hasInventoryRuleModel(item: Item): item is Item & { model: number } {
  return typeof item.model === "number" && Number.isInteger(item.model) && item.model > 0 && item.model <= 0xFFFFFFFF;
}

export function exactInventoryRule(item: Item, frame?: InventoryRuleFrame): InventoryRuleRow | undefined {
  const row = frame?.rows[0];
  if (frame?.status !== "ready" || frame.rows.length !== 1 || !row || row.id !== item.model) return;
  if (item.code && row.code && row.code !== item.code) return;
  return row;
}

export function inventoryRuleChanges(row: InventoryRuleRow, draft: InventoryRuleChanges): InventoryRuleChanges {
  return Object.fromEntries(inventoryRuleFlags.flatMap((flag) => {
    const desired = draft[flag];
    return typeof row[flag] === "boolean" && typeof desired === "boolean" && desired !== row[flag]
      ? [[flag, desired] as const] : [];
  }));
}
