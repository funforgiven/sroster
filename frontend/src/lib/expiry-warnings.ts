import { useQuery } from "@tanstack/react-query";
import { api } from "./api";
import { latestExpiryWarningOptions, type ExpiryOptions } from "./expiry-warning-options";
import { useLiveView } from "./live-views";

export const expiryWarningsPath = "/api/preferences/expiry-warnings";

export function useExpiryWarnings(scope: string | null | undefined, enabled: boolean) {
  const key = ["expiry-warning-preferences", scope ?? null];
  const active = enabled && scope != null;
  const live = useLiveView({ topic: "expiry_warning_preferences" }, key, active);
  const query = useQuery({
    queryKey: key,
    queryFn: ({ signal }) => api<ExpiryOptions>(expiryWarningsPath, { signal }),
    enabled: active,
    staleTime: 60_000,
    refetchInterval: active && !live ? 30_000 : false,
    refetchOnWindowFocus: !live,
    structuralSharing: (previous, incoming) =>
      latestExpiryWarningOptions(previous as ExpiryOptions | undefined, incoming as ExpiryOptions),
  });
  return { key, query };
}
