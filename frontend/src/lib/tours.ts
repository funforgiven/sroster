import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ApiError, api, post } from "./api";
import { useSession } from "./session";

export type TourId = "roster" | "character" | "world_map" | "history" | "schedules" |
  "notes" | "items" | "market" | "overlay" | "layouts" | "alerts" | "notifications" |
  "installations" | "account" | "sharing";

export type TourProgress = { generation: number; completed: TourId[] };
type TourKey = readonly ["guided-tours", string | null];
type TourChange =
  | { operation: "complete"; generation: number; tour: TourId }
  | { operation: "reset"; generation: number };

const path = "/api/preferences/tours";

export function useTours() {
  const session = useSession().data;
  const scope = session?.cache_scope ?? null;
  const csrf = session?.csrf_token ?? "";
  const enabled = !!(scope && csrf && session?.user && !session.user.locked);
  const key: TourKey = ["guided-tours", scope];
  const progress = useQuery({
    queryKey: key,
    queryFn: ({ signal }) => api<TourProgress>(path, { signal }),
    enabled,
    staleTime: 0,
    refetchOnMount: "always",
    refetchInterval: 30000,
  });
  return { progress, enabled, key, csrf };
}

export function useTourChange(key: TourKey, csrf: string, beforeUpdate?: () => void) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: ({ operation, ...body }: TourChange) => post<TourProgress>(`${path}/${operation}`, csrf, body),
    onSuccess: async (next) => {
      await client.cancelQueries({ queryKey: key, exact: true });
      beforeUpdate?.();
      client.setQueryData<TourProgress>(key, (current) => {
        if (!current || current.generation < next.generation) return next;
        if (current.generation > next.generation) return current;
        return { generation: next.generation, completed: [...new Set([...current.completed, ...next.completed])] };
      });
    },
    onError: (error) => {
      if (error instanceof ApiError && error.status === 409) {
        void client.invalidateQueries({ queryKey: key, exact: true });
      }
    },
  });
}
