import { useQuery } from "@tanstack/react-query";
import { api } from "./api";

export type ExpiryStyle = "color" | "pulsing";
export type ExpirySettings = { revision: number; days: number; style: ExpiryStyle };
export type ExpiryOptions = { settings: ExpirySettings; days: number[]; styles: ExpiryStyle[] };

export const expiryWarningsPath = "/api/preferences/expiry-warnings";

export function useExpiryWarnings(scope: string | null | undefined, enabled: boolean) {
  const key = ["expiry-warning-preferences", scope];
  const query = useQuery({
    queryKey: key,
    queryFn: ({ signal }) => api<ExpiryOptions>(expiryWarningsPath, { signal }),
    enabled,
    staleTime: 60_000,
  });
  return { key, query };
}
