import { useState, type FormEvent } from "react";
import { useMutation, useQuery } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api, post } from "./lib/api";
import { useCopy, useLocale } from "./lib/locale";
import { walkingDestinationRegion, type RegionPosition } from "./lib/map-coordinates";
import { routeCopy, routeStatusCopy } from "./lib/route-copy";
import { useSession } from "./lib/session";
import type { RoutePreview } from "./route-preview";

type Mode = "walking" | "allow_teleports";
export type DestinationDraft = { region: string; x: string; y: string };
type Calculation = {
  status: string;
  script: string | null;
  preview: RoutePreview | null;
};
type Request = {
  request_id: string;
  mode: Mode;
  destination: { region: number; x: number; y: number; z: number };
};
export function NativeRoute({
  character,
  origin,
  walking,
  worldWalking,
  teleports,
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
  destination: DestinationDraft;
  setDestination: (destination: DestinationDraft) => void;
  previewBusy: boolean;
  onUse: (script: string, preview: RoutePreview) => void;
}) {
  const locale = useLocale();
  const t = useCopy(routeCopy);
  const statusText = useCopy(routeStatusCopy);
  const session = useSession();
  const csrf = session.data?.csrf_token ?? "";
  const [mode, setMode] = useState<Mode>(walking ? "walking" : "allow_teleports");
  const [attempt, setAttempt] = useState<Request | null>(null);
  const [height, setHeight] = useState("0");
  const create = useMutation({
    mutationFn: (body: Request) =>
      post<{ id: string }>(`/api/characters/${character}/routes/calculate`, csrf, body)
        .then(({ id }) => ({ id, request: body })),
    onSuccess: () => setAttempt(null),
  });
  const id = create.data?.id;
  const result = useQuery({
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
  const status = result.data?.status;
  const pending = create.isPending || (!!id && (result.isPending || status === "queued" || status === "running"));
  const x = Number(destination.x);
  const y = Number(destination.y);
  const region = mode === "walking" ? walkingDestinationRegion(origin, x, y, worldWalking) : Number(destination.region);
  const currentPoint = { region, x, y, z: Number(height) };
  function samePoint(previous: Request | null | undefined) {
    return previous != null && previous.mode === mode && (["region", "x", "y", "z"] as const).every(
      (key) => currentPoint[key] === previous.destination[key],
    );
  }
  const coordinatesPresent = destination.x.trim() && destination.y.trim() && height.trim()
    && (mode === "walking" || destination.region.trim());
  const ready = coordinatesPresent && region !== null && samePoint(create.data?.request)
    && result.isSuccess && result.data.status === "ready" && result.data;
  function changeCoordinate(axis: "x" | "y", value: string) {
    const next = { ...destination, [axis]: value };
    if (mode === "walking" && next.x.trim() && next.y.trim()) {
      const section = walkingDestinationRegion(origin, Number(next.x), Number(next.y), worldWalking);
      if (section !== null) next.region = String(section);
    }
    setDestination(next);
  }
  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!coordinatesPresent || region === null) return;
    const body = attempt && samePoint(attempt)
      ? attempt : { request_id: crypto.randomUUID(), mode, destination: { ...currentPoint, region } };
    setAttempt(body);
    create.mutate(body);
  }
  return (
    <form className="stack" onSubmit={submit} lang={locale}>
      <h3>{t("calculateFromHere")}</h3>
      <fieldset disabled={pending}>
        <label>
          {t("mode")}
          <select
            value={mode}
            onChange={(event) => setMode(event.target.value as Mode)}
          >
            {walking && <option value="walking">{t("walking")}</option>}
            {teleports && <option value="allow_teleports">{t("allowTeleports")}</option>}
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
          value={height} onChange={(event) => setHeight(event.target.value)} required /></label>
        <Button type="submit" disabled={!csrf || pending || region === null}>{t("calculate")}</Button>
      </fieldset>
      {coordinatesPresent && region === null && <p role="status">{t("outsideGrid")}</p>}
      {create.error && <p role="alert" lang="en">{create.error.message}</p>}
      {result.error && <p role="alert" lang="en">{result.error.message}</p>}
      {status && !result.error && <p role="status">{status === "ready" && !ready
        ? t("changedDestination")
        : statusText(Object.hasOwn(routeStatusCopy, status) ? status as keyof typeof routeStatusCopy : "unknown")}</p>}
      {ready && !pending && <Button type="button" variant="outline" disabled={previewBusy} onClick={() => {
        if (ready.script && ready.preview) onUse(ready.script,ready.preview);
      }}>{t("useCalculation")}</Button>}
    </form>
  );
}
