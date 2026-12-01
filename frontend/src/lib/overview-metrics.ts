import { useQuery } from "@tanstack/react-query";
import { api } from "./api";
import type { Metric } from "./overview-layouts";
import { formatStatistics } from "./statistics-format";

export type ObservedMetric = Exclude<Metric, "sp_per_hour">;
type ObservedValues = Record<ObservedMetric, number | null> & {
  rare_drops: number;
  xp_percent_gained: number | null;
  job_xp_percent_gained: number | null;
  job_xp_percent_per_hour: number | null;
  gold_gained: number | null;
};

export type OverviewMetrics = {
  start: number | null;
  at: number;
  fresh: boolean;
  observed_at?: number;
  values: ObservedValues | null;
};

export function useOverviewMetrics(character: number, enabled: boolean, live: boolean) {
  return useQuery({
    queryKey: ["overview-metrics", character, live],
    queryFn: ({ signal }) => api<OverviewMetrics>(`/api/characters/${character}/overview-metrics${live ? "?live=true" : ""}`, { signal }),
    enabled,
    refetchInterval: enabled ? (live ? 2000 : 20000) : false,
    meta: { characterAccess: true },
  });
}

export const { percent: displayPercent } = formatStatistics();
