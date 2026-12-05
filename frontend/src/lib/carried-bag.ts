import type { Character, InventoryCount, Item } from "./api";

// Native slots 0–12 are worn; carried capacity starts at slot 13.
export const FIRST_CARRIED_SLOT = 13;

export interface ContainerSnapshot {
  at: number;
  report_at?: number;
  changed_at?: number;
  contents: { size: number; items: Item[] } | null;
}

type Report = Pick<Character, "inventory" | "free_slots" | "reported_at" | "previous_snapshot_at" | "received_at" | "online">;
type Counts = { report_at: number | null; groups: InventoryCount[] | null };

export function carriedBag(report: Report, sample?: ContainerSnapshot, counts?: Counts) {
  // The socket delivers character and container projections independently.
  // A newer container can already be displayed intact. The server identifies
  // the preceding report only across an uninterrupted, same-account login.
  const anchor = sample?.report_at;
  const current = anchor == null || report.reported_at == null || anchor >= report.reported_at;
  const handingOff = report.online && anchor !== undefined && anchor === report.previous_snapshot_at
    && sample?.contents != null && report.inventory != null
    && (report.inventory.length > 0 || sample.contents.items.length === 0);
  if (sample && (current || handingOff)) {
    return {
      items: sample.contents?.items,
      capacity: sample.contents ? sample.contents.size - FIRST_CARRIED_SLOT : null,
      at: sample.at,
      groups: counts?.groups,
    };
  }

  const items = report.inventory;
  const lastSlot = items?.reduce((size, item) => Math.max(size, item.slot - FIRST_CARRIED_SLOT + 1), 0) ?? 0;
  // Occupied and free slots must come from the same full report. Legacy reports
  // without a free-slot reading establish only the occupied positions.
  const capacity = items && typeof report.free_slots === "number"
    ? Math.max(lastSlot, items.length + report.free_slots) : null;
  return {
    items,
    capacity,
    at: report.received_at,
    groups: !sample && counts?.report_at === report.reported_at ? counts?.groups
      : items?.length === 0 ? [] : undefined,
  };
}
