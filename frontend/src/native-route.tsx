import { useMutation, useQuery } from "@tanstack/react-query";
import { api, post } from "./lib/api";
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

export function useRouteCalculation(character: number) {
  const csrf = useSession().data?.csrf_token ?? "";
  const create = useMutation({
    mutationFn: (body: RouteRequest) =>
      post<{ id: string }>(`/api/characters/${character}/routes/calculate`, csrf, body)
        .then(({ id }) => ({ id, request: body })),
  });
  const id = create.data?.id;
  const result = useRouteResult(character, id);
  const status = result.data?.status;
  const pending = create.isPending || (!!id && (result.isPending || status === "queued" || status === "running"));
  return { csrf, create, result, status, pending };
}

export function useRouteResult(character: number, id: string | undefined) {
  return useQuery({
    queryKey: ["native-route", character, id],
    meta: { characterAccess: true },
    enabled: !!id,
    queryFn: () => api<Calculation>(`/api/characters/${character}/routes/calculations/${id}`),
    refetchInterval: (query) => {
      const status = query.state.data?.status;
      return status === "queued" || status === "running" ? 1500 : false;
    },
    retry: false,
  });
}

export function calculationStatus(status: string, local?: "job" | "outdoor"): keyof typeof routeStatusCopy {
  const localStatus = `${local}_${status}`;
  if (local && Object.hasOwn(routeStatusCopy, localStatus)) return localStatus as keyof typeof routeStatusCopy;
  return Object.hasOwn(routeStatusCopy, status) ? status as keyof typeof routeStatusCopy : "unknown";
}
