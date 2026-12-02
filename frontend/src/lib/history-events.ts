import type { ItemCategory } from "./item-categories";
import type { BlueAttribute, ItemFacts } from "./api";
import type { EquipmentRanges, EquipmentRolls } from "./equipment-stats";
import { eventDetailCopy, eventKindCopy } from "./history-copy.ts";
import { copyFor, type Locale } from "./locale.ts";

type EventKind = keyof typeof eventKindCopy;
export const eventKinds = Object.keys(eventKindCopy) as EventKind[];

export function eventKindLabel(kind: string, locale: Locale) {
  return Object.hasOwn(eventKindCopy, kind) ? copyFor(eventKindCopy, locale)(kind as EventKind) : kind;
}

export function describeQueueWait(seconds: number, locale: Locale) {
  return copyFor(eventDetailCopy, locale)("queueWait", { seconds: seconds.toLocaleString(locale) });
}

export type StallSale = {
  slot: number;
  buyer: string;
  listing: { model: number; name: string | null; quantity: number; total_gold: string } | null;
};

export type ConsignmentSale = {
  model: number;
  name: string | null;
  quantity: number | null;
  listed_price: string | null;
};

type PartyLoot = {
  recipient: string;
  quantity: number | null;
  plus: number | null;
  category: Exclude<ItemCategory, "all"> | null;
};

export function describePartyLoot(loot: PartyLoot, locale: Locale) {
  const recipient = copyFor(eventDetailCopy, locale)("distributedTo", { name: loot.recipient });
  if (loot.quantity != null) return `${recipient} · ×${loot.quantity.toLocaleString(locale)}`;
  if (loot.plus) return `${recipient} · +${loot.plus.toLocaleString(locale)}`;
  return recipient;
}

export function describeStallSale({ buyer, slot, listing }: StallSale, locale: Locale) {
  const t = copyFor(eventDetailCopy, locale);
  if (!listing) return `${buyer} · ${t("slot", { number: String(slot) })}`;
  const item = listing.name ?? t("model", { number: String(listing.model) });
  return `${buyer} · ${item} × ${listing.quantity.toLocaleString(locale)} · ${t("gold", {
    number: BigInt(listing.total_gold).toLocaleString(locale),
  })}`;
}

export function describeConsignmentSale({ model, name, quantity, listed_price }: ConsignmentSale, locale: Locale) {
  const t = copyFor(eventDetailCopy, locale);
  const label = name ?? t("model", { number: String(model) });
  const item = quantity == null ? label : `${label} × ${quantity.toLocaleString(locale)}`;
  return listed_price == null ? item : t("consignmentListedFor", {
    item,
    gold: BigInt(listed_price).toLocaleString(locale),
  });
}

export type HistoryEvent = {
  id: number;
  at: number;
  kind: EventKind;
  label: string | null;
  amount: number | null;
  previous: number | null;
  elapsed_seconds: number | null;
  drop_item?: {
    source: string;
    category: Exclude<ItemCategory, "all"> | null;
    facts?: ItemFacts & { blue_options?: number; blue_attributes?: BlueAttribute[]; stat_rolls?: EquipmentRolls; stat_values?: EquipmentRanges };
  } | null;
  character_id: number;
  character: string;
  server: string;
  alchemy_attempt?: {
    slot: number;
    success: boolean;
    model?: number;
    stone?: { kind: "magic" | "attribute"; model: number; name: string | null };
  } | null;
  stall_sale?: StallSale | null;
  consignment_sale?: ConsignmentSale | null;
  has_death_recap?: boolean;
  party_loot?: PartyLoot | null;
};
export function levelDuration(seconds: number | null, locale: Locale = "en"): string | null {
  if (seconds == null) return null;
  const t = copyFor(eventDetailCopy, locale);
  if (seconds < 60) return t("seconds", { number: seconds.toLocaleString(locale) });
  const minutes = Math.floor(seconds / 60);
  return minutes < 60
    ? t("minutes", { number: minutes.toLocaleString(locale) })
    : `${t("hours", { number: Math.floor(minutes / 60).toLocaleString(locale) })} ${t("minutes", { number: String(minutes % 60) })}`;
}
export function describe(e: HistoryEvent, locale: Locale = "en"): string {
  const t = copyFor(eventDetailCopy, locale);
  if (e.stall_sale) return describeStallSale(e.stall_sale, locale);
  if (e.consignment_sale) return describeConsignmentSale(e.consignment_sale, locale);
  if (e.party_loot) {
    const item = e.label ?? (e.amount == null ? null : t("model", { number: String(e.amount) }));
    const receipt = describePartyLoot(e.party_loot, locale);
    return item ? `${item} · ${receipt}` : receipt;
  }
  if (e.kind === "entitlement_ending" && e.amount != null) {
    const threshold = t(e.amount === 1 ? "entitlementOneDay" : "entitlementDays", {
      number: e.amount.toLocaleString(locale),
    });
    return e.label ? `${e.label} · ${threshold}` : threshold;
  }
  if (e.kind === "login_queue" && e.amount != null) return describeQueueWait(e.amount, locale);
  if (e.alchemy_attempt) {
    const attempt = e.alchemy_attempt;
    const item = e.label ?? (attempt.model == null
      ? t("slot", { number: String(attempt.slot) })
      : t("model", { number: String(attempt.model) }));
    const material = attempt.stone
      ? ` · ${attempt.stone.name ?? t("model", { number: String(attempt.stone.model) })}`
      : "";
    return `${item}${material} · ${t(attempt.success ? "succeeded" : "failed")}${e.amount == null ? "" : ` · +${e.amount}`}`;
  }
  if ((e.kind === "storage_deposit" || e.kind === "guild_storage_deposit") && e.amount != null)
    return t("goldDeposited", { number: e.amount.toLocaleString(locale) });
  if ((e.kind === "storage_withdrawal" || e.kind === "guild_storage_withdrawal") && e.amount != null)
    return t("goldWithdrawn", { number: e.amount.toLocaleString(locale) });
  if (e.kind === "exchange_gold" && e.amount != null)
    return t(e.amount < 0 ? "goldSentInExchange" : "goldReceivedInExchange", { number: Math.abs(e.amount).toLocaleString(locale) });
  if (e.kind === "gold" && e.amount != null)
    return t("gold", { number: e.previous == null ? e.amount.toLocaleString(locale)
      : `${e.previous.toLocaleString(locale)} → ${e.amount.toLocaleString(locale)}` });
  if (
    ["level_up", "level_down", "job_level_up", "job_level_down"].includes(
      e.kind,
    )
  ) {
    const level = t(e.kind.startsWith("job_") ? "jobLevel" : "level", {
      number: `${e.previous ?? "—"} → ${e.amount ?? "—"}`,
    });
    const elapsed = levelDuration(e.elapsed_seconds, locale);
    return elapsed == null ? level : `${level} · ${elapsed}`;
  }
  return e.label ?? (e.amount != null ? t("model", { number: String(e.amount) }) : "—");
}
