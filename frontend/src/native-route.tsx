import { useState } from "react";
import { skipToken, useMutation, useQuery } from "@tanstack/react-query";
import { api, ApiError, post } from "./lib/api";
import { useLiveView } from "./lib/live-views";
import { routeReceiptInFlight, slotRetryDelay } from "./lib/route-calculation";
import { routeStatusCopy } from "./lib/route-copy";
import type { RouteItinerary, RoutePoint } from "./lib/route-draft";
import { useSession } from "./lib/session";
import type { RoutePreview } from "./route-preview";

export type RouteMode = "walking" | "allow_teleports" | "job_ferries";

type Calculation = {
  status: string;
  script: string | null;
  preview: RoutePreview | null;
};

export type RouteRequest = {
  request_id: string;
  mode: RouteMode;
  destination: RoutePoint;
  itinerary?: RouteItinerary;
};

export function useRouteCalculation(character: number, active: boolean) {
  const session = useSession(false).data;
  const csrf = session?.csrf_token ?? "";
  const cacheScope = session?.cache_scope;
  const [slotAvailableAt, setSlotAvailableAt] = useState(0);
  const create = useMutation({
    mutationFn: (body: RouteRequest) =>
      post<{ id: string }>(`/api/characters/${character}/routes/calculate`, csrf, body, { cacheScope }),
    onError: (error) => {
      if (error instanceof ApiError && error.status === 429) {
        setSlotAvailableAt(performance.now() + slotRetryDelay);
      }
    },
  });
  const id = create.data?.id;
  const result = useRouteResult(character, id, active);
  const status = result.data?.status;
  const pending = create.isPending || result.awaitingReceipt;
  return { csrf, create, result, status, pending, slotAvailableAt };
}

export function useRouteResult(character: number, id: string | undefined, active: boolean) {
  const scope = useSession(false).data?.cache_scope ?? null;
  const queryKey = ["native-route", scope, character, id];
  const enabled = active && scope !== null && !!id;
  const live = useLiveView({ topic: "route_calculation", character, request: id ?? "" }, queryKey, enabled);
  const query = useQuery({
    queryKey,
    meta: { characterAccess: true },
    enabled,
    queryFn: enabled ? ({ signal }) => api<Calculation>(`/api/characters/${character}/routes/calculations/${id}`, { signal, cacheScope: scope }) : skipToken,
    refetchInterval: ({ state }) => !live && receiptInFlight(state.data?.status, state.error) ? 1500 : false,
    refetchOnWindowFocus: !live,
    retry: false,
  });
  const { data, error, isError } = query;
  return { data, error, isError, awaitingReceipt: enabled && receiptInFlight(data?.status, error) };
}

function receiptInFlight(status: string | undefined, error: Error | null) {
  return routeReceiptInFlight(status, error instanceof ApiError ? error.status : undefined);
}

export function calculationStatus(status: string, local?: "job" | "outdoor"): keyof typeof routeStatusCopy {
  const localStatus = `${local}_${status}`;
  if (local && Object.hasOwn(routeStatusCopy, localStatus)) return localStatus as keyof typeof routeStatusCopy;
  return Object.hasOwn(routeStatusCopy, status) ? status as keyof typeof routeStatusCopy : "unknown";
}
