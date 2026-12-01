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
  values: ObservedValues | null;
};

export function useOverviewMetrics(character: number, enabled = true) {
  return useQuery({
    queryKey: ["overview-metrics", character],
    queryFn: () => api<OverviewMetrics>(`/api/characters/${character}/overview-metrics`),
    enabled,
    refetchInterval: enabled ? 20000 : false,
    meta: { characterAccess: true },
  });
}

export const { percent: displayPercent } = formatStatistics();
