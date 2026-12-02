import { useQuery } from "@tanstack/react-query";
import { api } from "./api";
import { useLiveView } from "./live-views";
import type { Locale } from "./locale";
import { useSession } from "./session";

export const goldComponents = ["picked_up", "stall_sales", "exchange", "town_sales", "town_spend", "other"] as const;

export type GoldComponent = (typeof goldComponents)[number];
export type GoldComponents = Record<Exclude<GoldComponent, "exchange">, number | null> & { exchange?: number | null };
export type GoldSelection = Record<Exclude<GoldComponent, "exchange">, boolean> & { exchange?: boolean };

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
  const scope = useSession(false).data?.cache_scope ?? null;
  const timezone = Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
  const params = new URLSearchParams({ timezone });
  if (character !== undefined) params.set("character", String(character));
  const queryKey = [...todayGoldKey, scope, timezone, character ?? null];
  const live = useLiveView({ topic: "gold_today", character: character ?? null, timezone }, queryKey, scope !== null);
  return useQuery({
    meta: { characterAccess: true },
    queryKey,
    enabled: scope !== null,
    queryFn: ({ signal }) => api<{ change: number | null; components: GoldComponents | null }>(
      "/api/history/gold/today?" + params, { signal },
    ),
    refetchInterval: live ? false : 15000,
    refetchOnWindowFocus: !live,
  });
}
