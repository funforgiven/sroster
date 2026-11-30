import { useQuery } from "@tanstack/react-query";
import { api } from "./api";

export type GoldComponents = { picked_up: number | null; other: number | null };

export const todayGoldKey = ["gold-today"];
const signed = new Intl.NumberFormat(undefined, {
  signDisplay: "exceptZero",
  maximumFractionDigits: 0,
});

export function goldAmount(value: number | null | undefined) {
  return value == null ? "—" : signed.format(value);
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
