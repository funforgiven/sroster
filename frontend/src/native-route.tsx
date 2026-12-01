import { useState, type FormEvent } from "react";
import { useMutation, useQuery } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api, post } from "./lib/api";
import { useCopy, useLocale } from "./lib/locale";
import { outdoorRegion, walkingDestinationRegion, type RegionPosition } from "./lib/map-coordinates";
import { routeCopy, routeStatusCopy } from "./lib/route-copy";
import type { RouteItinerary, RoutePoint } from "./lib/route-draft";
import { useSession } from "./lib/session";
import type { RoutePreview } from "./route-preview";

export type RouteMode = "walking" | "allow_teleports" | "job_ferries";
export type DestinationDraft = { region: string; x: string; y: string };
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
export function NativeRoute({
  character,
  origin,
  walking,
  worldWalking,
  teleports,
  jobFerries,
  destination,
  setDestination,
  previewBusy,
  onUse,
}: {
  character: number;
  origin: RegionPosition;
  walking: boolean;
  worldWalking: boolean;
  teleports: boolean;
  jobFerries: boolean;
  destination: DestinationDraft;
  setDestination: (destination: DestinationDraft) => void;
  previewBusy: boolean;
  onUse: (script: string, preview: RoutePreview) => void;
}) {
  const locale = useLocale();
  const t = useCopy(routeCopy);
  const statusText = useCopy(routeStatusCopy);
  const { csrf, create, result, status, pending } = useRouteCalculation(character);
  const [preferredMode, setPreferredMode] = useState<RouteMode | null>(null);
  const available = { walking, allow_teleports: teleports, job_ferries: jobFerries };
  const mode = preferredMode && available[preferredMode] ? preferredMode
    : walking ? "walking" : teleports ? "allow_teleports" : "job_ferries";
  const job = mode === "job_ferries";
  const [attempt, setAttempt] = useState<RouteRequest | null>(null);
  const [height, setHeight] = useState("0");
  const [jobHeight, setJobHeight] = useState("");
  const x = Number(destination.x);
  const y = Number(destination.y);
  const region = job ? outdoorRegion(x, y)
    : mode === "walking" ? walkingDestinationRegion(origin, x, y, worldWalking) : Number(destination.region);
  const currentPoint = { region, x, y, z: job ? jobHeight.trim() ? Number(jobHeight) : null : Number(height) };
  function samePoint(previous: RouteRequest | null | undefined) {
    return previous != null && previous.mode === mode && (["region", "x", "y", "z"] as const).every(
      (key) => currentPoint[key] === previous.destination[key],
    );
  }
  const coordinatesPresent = destination.x.trim() && destination.y.trim() && (job || height.trim())
    && (mode !== "allow_teleports" || destination.region.trim());
  const ready = coordinatesPresent && region !== null && samePoint(create.data?.request)
    && result.isSuccess && result.data.status === "ready" && result.data;
  function changeCoordinate(axis: "x" | "y", value: string) {
    const next = { ...destination, [axis]: value };
    if ((job || mode === "walking") && next.x.trim() && next.y.trim()) {
      const x = Number(next.x), y = Number(next.y);
      const section = job ? outdoorRegion(x, y) : walkingDestinationRegion(origin, x, y, worldWalking);
      if (section !== null) next.region = String(section);
    }
    setDestination(next);
  }
  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!coordinatesPresent || region === null || !available[mode]) return;
    const body = attempt && samePoint(attempt)
      ? attempt : { request_id: crypto.randomUUID(), mode, destination: { ...currentPoint, region } };
    setAttempt(body);
    create.mutate(body, { onSuccess: () => setAttempt(null) });
  }
  return (
    <form className="stack" onSubmit={submit} lang={locale}>
      <h3>{t("calculateFromHere")}</h3>
      <fieldset disabled={pending}>
        <label>
          {t("mode")}
          <select
            value={mode}
            onChange={(event) => setPreferredMode(event.target.value as RouteMode)}
          >
            {walking && <option value="walking">{t("walking")}</option>}
            {teleports && <option value="allow_teleports">{t("allowTeleports")}</option>}
            {jobFerries && <option value="job_ferries">{t("jobFerries")}</option>}
          </select>
        </label>
        {mode === "allow_teleports" && (
          <label>
            {t("destinationRegion")}
            <input
              type="number"
              min="0"
              max="65535"
              value={destination.region}
              onChange={(e) => setDestination({ ...destination, region: e.target.value })}
              required
            />
          </label>
        )}
        {(["x", "y"] as const).map((axis) => (
          <label key={axis}>
            {t("destinationAxis", { axis: axis.toUpperCase() })}
            <input
              type="number"
              min="-1000000"
              max="1000000"
              step="any"
              value={destination[axis]}
              onChange={(e) => changeCoordinate(axis, e.target.value)}
              required
            />
          </label>
        ))}
        <label>{t(mode === "walking" ? "waypointHeight" : "destinationHeight")} <input type="number" name="z" min="-1000000" max="1000000" step="any"
          value={job ? jobHeight : height} onChange={(event) => (job ? setJobHeight : setHeight)(event.target.value)}
          placeholder={job ? t("automaticHeight") : undefined} required={!job} /></label>
        <Button type="submit" disabled={!csrf || pending || region === null}>{t("calculate")}</Button>
      </fieldset>
      {coordinatesPresent && region === null && <p role="status">{t("outsideGrid")}</p>}
      {create.error && <p role="alert" lang="en">{create.error.message}</p>}
      {result.error && <p role="alert" lang="en">{result.error.message}</p>}
      {status && !result.error && <p role="status">{status === "ready" && !ready
        ? t("changedDestination")
        : statusText(calculationStatus(status, create.data?.request.mode === "job_ferries" ? "job" : undefined))}</p>}
      {ready && !pending && <Button type="button" variant="outline" disabled={previewBusy} onClick={() => {
        if (ready.script && ready.preview) onUse(ready.script,ready.preview);
      }}>{t("useCalculation")}</Button>}
    </form>
  );
}

export function calculationStatus(status: string, local?: "job" | "outdoor"): keyof typeof routeStatusCopy {
  const localStatus = `${local}_${status}`;
  if (local && Object.hasOwn(routeStatusCopy, localStatus)) return localStatus as keyof typeof routeStatusCopy;
  return Object.hasOwn(routeStatusCopy, status) ? status as keyof typeof routeStatusCopy : "unknown";
}
