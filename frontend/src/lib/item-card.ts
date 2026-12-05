import { rejectsCachedData, type BlueAttribute, type ItemFacts } from "./api.ts";
import type { EquipmentRanges, EquipmentRolls } from "./equipment-stats";
import type { ItemCategory } from "./item-categories";
import { inventoryCopy } from "./inventory-copy.ts";
import { copyFor, type Locale } from "./locale.ts";

export type CardItem = {
  name: string;
  name_known?: boolean | null;
  quantity?: number | null;
  plus?: number | null;
  durability?: number | null;
  expires_at?: number | null;
  model?: number | null;
  code?: string | null;
  category?: Exclude<ItemCategory, "all"> | null;
  unit_gold?: number | null;
  total_gold?: string | null;
  rare?: boolean | null;
  blue_options?: number;
  blue_attributes?: BlueAttribute[];
  stat_rolls?: EquipmentRolls;
  stat_values?: EquipmentRanges;
  facts?: ItemFacts;
};

export type CardTarget = { character: number; source: string; index: number };

export type CardDetails = {
  item: CardItem;
  character: string;
  can_share: boolean;
  fingerprint: string;
};

export function itemExpiryLines(expiresAt: number, now: number, locale: Locale) {
  const t = copyFor(inventoryCopy, locale);
  const left = expiresAt - now;
  if (left <= 0) return [t("itemExpired")];
  const [unit, seconds] = left >= 86400 ? ["day", 86400] as const
    : left >= 3600 ? ["hour", 3600] as const
    : left >= 60 ? ["minute", 60] as const : ["second", 1] as const;
  const remaining = new Intl.RelativeTimeFormat(locale).format(Math.ceil(left / seconds), unit);
  const rounded = Math.ceil(expiresAt / 600) * 600;
  const date = new Intl.DateTimeFormat(locale, { dateStyle: "medium", timeStyle: "short" }).format(rounded * 1000);
  return [t("itemExpiresIn", { remaining }), t("itemExpiryApproximate", { date })];
}

export function sameCardModel(visible: CardItem, current: CardItem) {
  if (visible.model != null && current.model != null) {
    return visible.model === current.model && (!visible.code || !current.code || visible.code === current.code);
  }
  if (visible.code && current.code) return visible.code === current.code;
  if (visible.model != null || current.model != null || visible.code || current.code) return false;
  if (visible.name_known === false || current.name_known === false) {
    return visible.name_known === false && current.name_known === false;
  }
  return visible.name === current.name;
}

export function selectedCardDetails(selected: CardItem, query: { data?: CardDetails | null; error: unknown }) {
  if (rejectsCachedData(query.error)) return null;
  const details = query.data;
  return details && !sameCardModel(selected, details.item) ? null : details;
}
