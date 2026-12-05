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

export type ConfirmedCarriedCounts = { at: number; since?: number; items: Item[]; groups: InventoryCount[] };

function sameCountInputs(items: Item[], previous: Item[]) {
  return items.length === previous.length && items.every((item, index) => {
    const old = previous[index];
    return item.slot === old.slot && item.name === old.name && (item.model ?? null) === (old.model ?? null)
      && (item.code ?? null) === (old.code ?? null) && (item.plus ?? null) === (old.plus ?? null)
      && (item.quantity ?? null) === (old.quantity ?? null) && (item.quantity == null || Number.isSafeInteger(item.quantity));
  });
}

export function carriedCountsDuringHandoff(
  report: Pick<Character, "online" | "reported_at" | "overview_since">, items: Item[], frame?: Counts, previous?: ConfirmedCarriedCounts,
) {
  if (!report.online || report.reported_at == null || frame?.report_at == null || !frame.groups || !previous) return;
  // Full reports normally arrive every 30 seconds; allow one interval plus
  // delivery jitter in either direction, never a backlog of unpaired reports.
  if (Math.abs(report.reported_at - frame.report_at) > 40) return;
  // Either the character or the count projection must still be the one that
  // established these groups. The receiver resets overview_since on a change
  // of login, account, installation or after a reporting gap.
  if (previous.at !== report.reported_at && (previous.at !== frame.report_at || previous.groups !== frame.groups)) return;
  if (previous.since !== report.overview_since || !items.length) return;
  if (sameCountInputs(items, previous.items)) return { items, groups: previous.groups, slotTargets: true };
  // While looting, show the entire last confirmed summary instead of mixing
  // new slot contents with old quantities. A prior slot cannot be acted on.
  if (previous.since != null) return { items: previous.items, groups: previous.groups, slotTargets: false };
}

export function carriedBag(report: Report, sample?: ContainerSnapshot, counts?: Counts) {
  // The socket delivers character and container projections independently.
  // A newer container can already be displayed intact. The server identifies
  // the preceding report only across an uninterrupted, same-account login.
  const anchor = sample?.report_at;
  const current = anchor == null || report.reported_at == null || anchor >= report.reported_at;
  const handingOff = report.online && anchor !== undefined && anchor === report.previous_snapshot_at
    && sample?.contents != null && report.inventory != null
    && sameCountInputs(report.inventory, sample.contents.items);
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
