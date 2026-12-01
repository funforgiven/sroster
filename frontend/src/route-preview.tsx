import { useEffect, useState, type ComponentProps } from "react";
import { useMutation } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api, post } from "./lib/api";
import { useSession } from "./lib/session";
import { useCopy, useLocale } from "./lib/locale";
import { mapPointFormatter } from "./lib/map-copy";
import { RouteLibrary, type FareSource } from "./route-library";
import { calculationStatus, NativeRoute, useRouteResult } from "./native-route";
import { WaypointRoute } from "./waypoint-route";
import type { WaypointPlan } from "./lib/route-draft";
import { routeCopy, routeStatusCopy } from "./lib/route-copy";

type Waypoint = { line: number; x: number; y: number; z: number; region?: number };
type TeleportStep = {
  line: number;
  source: string;
  destination: string;
  fare: { gold: number; source_name?: string; destination_name?: string } | null;
  walk_on_trigger?: Waypoint;
};
export type RoutePreview = {
  legs: Waypoint[][];
  distance: number;
  estimated_seconds: number;
  wait_ms: number;
  teleports: number;
  teleport_steps?: TeleportStep[];
  estimated_gold?: number | null;
  fare_estimate?: { at: number; source: FareSource };
  skipped_lines: number[];
  training?: { x: number; y: number; radius: number | null };
  preview_only?: boolean;
  terrain_source?: { request: string; expires_at: number };
};
type ScriptPreview = { script: string; preview: RoutePreview };

export function RouteScript({
  character,
  script,
  setScript,
  route,
  onPreview,
  onFit,
  native,
  waypoints,
  fromWaypoints,
}: {
  character: number;
  script: string;
  setScript: (value: string) => void;
  route: RoutePreview | null;
  onPreview: (route: RoutePreview | null, source?: WaypointPlan) => void;
  onFit: () => void;
  fromWaypoints: boolean;
  waypoints?: Omit<ComponentProps<typeof WaypointRoute>, "character" | "busy" | "onUse">;
  native?: Omit<ComponentProps<typeof NativeRoute>, "character" | "previewBusy" | "onUse">;
}) {
  const session = useSession();
  const locale = useLocale();
  const t = useCopy(routeCopy);
  const statusText = useCopy(routeStatusCopy);
  const [copyStatus, setCopyStatus] = useState<"copied" | "copyUnavailable" | null>(null);
  const [beforeReverse, setBeforeReverse] = useState<ScriptPreview | null>(null);
  const [queuedReverse, setQueuedReverse] = useState<{ id: string; original: ScriptPreview } | null>(null);
  const url = `/api/characters/${character}/routes`;
  const preview = useMutation({
    mutationFn: async (source: string | number) => {
      let text: string;
      if (typeof source === "number") {
        const saved = await api<{ script: string; preview?: RoutePreview }>(`${url}/${source}`);
        if (saved.preview) return { text: saved.script, route: saved.preview };
        text = saved.script;
      } else {
        text = source;
      }
      const route = await post<RoutePreview>(
        `${url}/preview`,
        session.data?.csrf_token ?? "",
        { script: text },
      );
      return { text, route };
    },
  });
  const reverse = useMutation({
    mutationFn: (input: { script: string; fare_source?: FareSource; request_id?: string }) =>
      post<ScriptPreview | { id: string }>(`${url}/reverse`, session.data?.csrf_token ?? "", input),
  });
  const returnRoute = useRouteResult(character, queuedReverse?.id);
  const returnStatus = returnRoute.data?.status;
  const waitingForReturn = !!queuedReverse && !returnRoute.isError
    && (returnRoute.isPending || returnStatus === "queued" || returnStatus === "running");
  const busy = preview.isPending || reverse.isPending || waitingForReturn;
  const exportable = !!route && route.preview_only !== true && !!script.trim();
  useEffect(() => {
    const result = returnRoute.data;
    if (!queuedReverse || result?.status !== "ready" || !result.preview) return;
    setQueuedReverse(null);
    const { original } = queuedReverse;
    if (original.script !== script || original.preview !== route) return;
    setBeforeReverse(original);
    if (result.script !== null) setScript(result.script);
    onPreview(result.preview);
  }, [queuedReverse, returnRoute.data, script, route, setScript, onPreview]);

  function publishPreview(text: string | null, next: RoutePreview, source?: WaypointPlan) {
    if (text !== null) setScript(text);
    onPreview(next, source);
  }
  function show(source: string | number) {
    onPreview(null);
    setCopyStatus(null);
    setBeforeReverse(null);
    setQueuedReverse(null);
    reverse.reset();
    preview.mutate(source, {
      onSuccess: ({ text, route }) => publishPreview(text, route),
    });
  }
  function edit(value: string) {
    setScript(value);
    preview.reset();
    reverse.reset();
    onPreview(null);
    setCopyStatus(null);
    setBeforeReverse(null);
    setQueuedReverse(null);
  }
  function download() {
    const url = URL.createObjectURL(
      new Blob([script], { type: "text/plain;charset=utf-8" }),
    );
    const anchor = document.createElement("a");
    anchor.href = url;
    anchor.download = "route.txt";
    anchor.click();
    window.setTimeout(() => URL.revokeObjectURL(url), 1000);
  }
  function useGenerated(text: string | null, next: RoutePreview, source?: WaypointPlan) {
    preview.reset();
    reverse.reset();
    setCopyStatus(null);
    setBeforeReverse(null);
    setQueuedReverse(null);
    publishPreview(text, next, source);
  }
  function reverseRoute() {
    if (!route || !exportable) return;
    setQueuedReverse(null);
    const recorded = route.teleport_steps?.some((step) => step.walk_on_trigger);
    reverse.mutate({
      script,
      fare_source: route.fare_estimate?.source,
      request_id: recorded ? crypto.randomUUID() : undefined,
    }, {
      onSuccess: (next) => {
        setCopyStatus(null);
        const original = { script, preview: route };
        if ("id" in next) {
          setQueuedReverse({ id: next.id, original });
          return;
        }
        setBeforeReverse(original);
        publishPreview(next.script, next.preview);
      },
    });
  }
  function undoReverse() {
    if (beforeReverse) useGenerated(beforeReverse.script, beforeReverse.preview);
  }
  return (
    <details className="route-script" open={waypoints ? true : undefined} lang={locale}>
      <summary>{t("script")}</summary>
      {waypoints && <WaypointRoute {...waypoints} character={character} busy={busy}
        onUse={(text, next) => useGenerated(text, next, waypoints.editor.current)} />}
      {native && (
        <NativeRoute
          key={`${character}/${native.origin.region}`}
          {...native}
          character={character}
          previewBusy={busy}
          onUse={useGenerated}
        />
      )}
      <form
        onSubmit={(e) => {
          e.preventDefault();
          show(script);
        }}
      >
        <label>
          {t("botScript")}
          <textarea
            value={script}
            rows={5}
            maxLength={65536}
            disabled={busy}
            onChange={(e) => edit(e.target.value)}
            placeholder={
              "walk,6434,1096,-32\nwait,1000\nwalk,168,97,988,1195,-32"
            }
          />
        </label>
        <div className="actions">
          <Button
            type="submit"
            disabled={
              !script.trim() || busy || !session.data?.csrf_token
            }
          >
            {t("showOnMap")}
          </Button>
          {script && (
            <Button
              type="button"
              variant="outline"
              disabled={busy}
              onClick={() => edit("")}
            >
              {t("clearScript")}
            </Button>
          )}
        </div>
      </form>
      {(reverse.error || preview.error) && <p role="alert" lang="en">{(reverse.error ?? preview.error)?.message}</p>}
      {queuedReverse && (returnRoute.error
        ? <p role="alert" lang="en">{returnRoute.error.message}</p>
        : returnStatus && <p role="status">{statusText(calculationStatus(returnStatus, "outdoor"))}</p>)}
      {route && (
        <>
          {route.preview_only && <p role="status">{t("walkOnPreview")}</p>}
          <p role="status">
            {t("distance", { number: Math.round(route.distance).toLocaleString(locale) })}
            {" · "}{t("duration", { number: Math.round(route.estimated_seconds).toLocaleString(locale) })}
            {" · "}{t(route.teleports === 1 ? "teleport" : "teleports", { number: route.teleports.toLocaleString(locale) })}
            {(!route.preview_only || route.wait_ms > 0) && ` · ${t("waiting", { number: (route.wait_ms / 1000).toLocaleString(locale) })}`}
            {" · "}{route.estimated_gold != null || route.teleports === 0
              ? t("estimate", { amount: (route.estimated_gold ?? 0).toLocaleString(locale) })
              : t("unknownTotal")}
          </p>
          {!!route.teleport_steps?.length && (
            <details>
              <summary>{t("fares")}</summary>
              {route.fare_estimate && <p>{t("observed", {
                date: new Date(route.fare_estimate.at * 1000).toLocaleString(locale),
              })}</p>}
              <ol>{route.teleport_steps.map(({ line, source, destination, fare, walk_on_trigger }, index) => {
                const arrival = walk_on_trigger ? route.legs[index + 1]?.[0] : undefined;
                return <li key={line}>
                  {fare?.source_name ?? source} → {fare?.destination_name ?? destination}
                  {" · "}{fare ? t("gold", { amount: fare.gold.toLocaleString(locale) }) : t("unknown")}
                  {walk_on_trigger && ` · ${t("walkOnPortal")}`}
                  {arrival && <div>{t("portalArrival", {
                    area: arrival.region == null ? t("outdoors") : t("caveRegion", { number: String(arrival.region) }),
                    point: `${mapPointFormatter(locale)(arrival)} · Z ${arrival.z.toLocaleString(locale, { maximumFractionDigits: 1 })}`,
                  })}</div>}
                </li>;
              })}</ol>
            </details>
          )}
          {route.training && <p>{route.training.radius == null ? t("radiusUnknown")
            : `${t("trainingRadius")} · ${t("distance", { number: route.training.radius.toLocaleString(locale) })}`}
          {" · "}{t("destination")} · {mapPointFormatter(locale)(route.training)}</p>}
          {route.skipped_lines.length > 0 && (
            <p>
              {t("skipped", { lines: new Intl.ListFormat(locale, { style: "short" }).format(
                route.skipped_lines.map((line) => line.toLocaleString(locale)),
              ) })}
            </p>
          )}
          <div className="actions">
            <Button variant="outline" onClick={onFit}>
              {t("fit")}
            </Button>
            {exportable && !fromWaypoints
              && route.skipped_lines.length === 0 && route.legs.flat().length >= 2 && (
              <Button variant="outline" onClick={reverseRoute} disabled={busy || !session.data?.csrf_token}>
                {t("reverse")}
              </Button>
            )}
            {beforeReverse && <Button variant="outline" onClick={undoReverse} disabled={busy}>
              {t("undoReverse")}
            </Button>}
            {exportable && <>
              <Button
                variant="outline"
                onClick={async () => {
                  try {
                    await navigator.clipboard.writeText(script);
                    setCopyStatus("copied");
                  } catch {
                    setCopyStatus("copyUnavailable");
                  }
                }}
              >
                {t("copyScript")}
              </Button>
              <Button variant="outline" onClick={download}>
                {t("downloadScript")}
              </Button>
            </>}
          </div>
          {copyStatus && <p role="status">{t(copyStatus)}</p>}
        </>
      )}
      <RouteLibrary
        character={character}
        script={script}
        fareSource={route?.fare_estimate?.source}
        canSave={exportable}
        busy={busy}
        onLoad={show}
      />
    </details>
  );
}
