import { useQuery } from "@tanstack/react-query";
import { api } from "./api";
import type { Locale } from "./locale";

export const goldComponents = [
  ["picked_up", "Picked up", "Amounts from phBot’s pickup log."],
  ["town_sales", "Sales in town (estimate)", "Net gains between reports near the same merchant."],
  ["town_spend", "Spent in town (estimate)", "Net losses between reports near the same merchant. Simultaneous sales and purchases contribute only their difference."],
  ["other", "Other", "Remaining balance change, including older and unattributed amounts."],
] as const;

type GoldComponent = (typeof goldComponents)[number][0];
export type GoldComponents = Record<GoldComponent, number | null>;
export type GoldSelection = Record<GoldComponent, boolean>;

export const todayGoldKey = ["gold-today"];
const signedOptions = {
  signDisplay: "exceptZero",
  maximumFractionDigits: 0,
} as const;
const signed = new Intl.NumberFormat(undefined, signedOptions);

export function goldAmount(value: number | null | undefined, locale?: Locale) {
  if (value == null) return "—";
  return locale ? value.toLocaleString(locale, signedOptions) : signed.format(value);
}

export function useTodayGold(character?: number) {
  const timezone = Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
  const params = new URLSearchParams({ timezone });
  if (character !== undefined) params.set("character", String(character));
  return useQuery({
    meta: { characterAccess: true },
    queryKey: [...todayGoldKey, timezone, character],
    queryFn: () => api<{ change: number | null; components: GoldComponents | null }>(
      "/api/history/gold/today?" + params,
    ),
    refetchInterval: 15000,
  });
}
