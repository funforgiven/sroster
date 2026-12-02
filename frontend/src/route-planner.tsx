import { useEffect, useRef, useState } from "react";
import { useMutation } from "@tanstack/react-query";
import {
  ArrowDown, ArrowLeftRight, ArrowUp, Check, ClipboardPaste, Copy, Download,
  FolderOpen, Maximize2, Pencil, RotateCcw, Save, Trash2, Undo2, X,
} from "lucide-react";
import { Button } from "./components/ui/button";
import { api, ApiError, post } from "./lib/api";
import { useCopy, useLocale, type Locale } from "./lib/locale";
import { mapCopy, mapPointFormatter, mapWaypointLabel } from "./lib/map-copy";
import { itineraryArea, routeArrivalLeg, routePointArea } from "./lib/map-coordinates";
import { nextRouteDispatch, type NativeRouteAttempt } from "./lib/route-calculation";
import { routeCopy, routeStatusCopy } from "./lib/route-copy";
import {
  draftRequest, maxStops, orderedPoints, routedDraft,
  type CaveChoice, type Coordinates, type DraftRequest, type MapScriptDraft, type Placement,
  type WaypointDraft, type WaypointEditor, type WaypointPlan, type WaypointStyle,
} from "./lib/route-draft";
import { useSession } from "./lib/session";
import { calculationStatus, useRouteCalculation, useRouteResult } from "./native-route";
import { LoadRouteDialog, PasteRouteDialog, SaveRouteDialog, type FareSource } from "./route-library";
import type { RoutePreview } from "./route-preview";
import { RequestErrorText } from "./request-error-text";

type ScriptPreview = { script: string; preview: RoutePreview };

function formatDuration(seconds: number, locale: Locale) {
  const total = Math.max(0, Math.round(seconds));
  if (total < 60) return `${total.toLocaleString(locale)}s`;
  if (total < 3600) {
    const mins = Math.floor(total / 60);
    const secs = total % 60;
    return `${mins}m ${String(secs).padStart(2, "0")}s`;
  }
  const hours = Math.floor(total / 3600);
  const mins = Math.floor((total % 3600) / 60);
  return `${hours}h ${String(mins).padStart(2, "0")}m`;
}

function pointSummary(point: WaypointDraft, locale: Locale) {
  const x = Number(point.x);
  const y = Number(point.y);
  if (point.x.trim() && point.y.trim() && Number.isFinite(x) && Number.isFinite(y)) {
    const fmt = new Intl.NumberFormat(locale, { maximumFractionDigits: 1 });
    return `${fmt.format(x)}, ${fmt.format(y)}`;
  }
  return "—";
}

export function RoutePlanner({
  character,
  reporter,
  region,
  origin,
  editor,
  style,
  setStyle,
  walking,
  allowTeleports,
  caveChoices,
  jobFerries,
  clickTarget,
  setClickTarget,
  draft,
  onDraft,
  route,
  fromWaypoints,
  onPreview,
  onViewArrival,
  onFit,
  onFitWaypoints,
  onClear,
  onClose,
}: {
  character: number;
  reporter: string;
  region: number;
  origin: Coordinates;
  editor: WaypointEditor;
  style: WaypointStyle;
  setStyle: (style: WaypointStyle) => void;
  walking: boolean;
  allowTeleports: boolean;
  caveChoices: CaveChoice[] | null;
  jobFerries: boolean;
  clickTarget: Placement;
  setClickTarget: (target: Placement) => void;
  draft: MapScriptDraft;
  onDraft: (change: Partial<MapScriptDraft>) => void;
  route: RoutePreview | null;
  fromWaypoints: boolean;
  onPreview: (route: RoutePreview | null, source?: WaypointPlan) => void;
  onViewArrival: (leg: number) => void;
  onFit: () => void;
  onFitWaypoints: () => void;
  onClear: () => void;
  onClose: () => void;
}) {
  const session = useSession();
  const locale = useLocale();
  const t = useCopy(routeCopy);
  const mapText = useCopy(mapCopy);
  const statusText = useCopy(routeStatusCopy);
  const portalCoordinates = mapPointFormatter(locale, true);
  const url = `/api/characters/${character}/routes`;

  const [editingId, setEditingId] = useState<string | null>(null);
  const [saveOpen, setSaveOpen] = useState(false);
  const [loadOpen, setLoadOpen] = useState(false);
  const [pasteOpen, setPasteOpen] = useState(false);
  const [copyStatus, setCopyStatus] = useState<"copied" | "copyUnavailable" | null>(null);
  const [beforeReverse, setBeforeReverse] = useState<ScriptPreview | null>(null);
  const [queuedReverse, setQueuedReverse] = useState<{ id: string; original: ScriptPreview; key: string | null } | null>(null);
  const activeImport = useRef<AbortController | null>(null);
  useEffect(() => () => activeImport.current?.abort(), []);

  const script = draft.applied;
  const pasteText = draft.pasted ?? script;

  const calculation = useRouteCalculation(character);
  const { csrf } = calculation;
  const { current } = editor;
  const areas = style === "allow_teleports" ? caveChoices : null;
  const focusArea = itineraryArea(region);
  const waypoints = orderedPoints(current);
  const mixedAreas = waypoints.some((point) => itineraryArea(region, point.area) !== focusArea);
  const manualBody = draftRequest(region, current);
  const routedBody = style !== "manual" ? routedDraft(current, region, areas) : null;

  const compile = useMutation({
    mutationFn: ({ body }: { key: string; body: DraftRequest }) =>
      post<ScriptPreview>(`${url}/draft`, csrf, body),
  });

  const importScript = useMutation({
    mutationFn: async ({ source, signal }: { source: string | number; signal: AbortSignal }): Promise<ScriptPreview> => {
      let script: string;
      if (typeof source === "number") {
        const saved = await api<{ script: string; preview?: RoutePreview }>(`${url}/${source}`, { signal });
        if (saved.preview) return { script: saved.script, preview: saved.preview };
        script = saved.script;
      } else {
        script = source;
      }
      const preview = await post<RoutePreview>(`${url}/preview`, csrf, { script }, signal);
      return { script, preview };
    },
  });

  const reverse = useMutation({
    mutationFn: (input: { script: string; fare_source?: FareSource; request_id?: string }) =>
      post<ScriptPreview | { id: string }>(`${url}/reverse`, csrf, input),
  });
  const returnRoute = useRouteResult(character, queuedReverse?.id);
  const returnStatus = returnRoute.data?.status;
  const waitingForReturn = !!queuedReverse && !returnRoute.isError
    && (returnRoute.isPending || returnStatus === "queued" || returnStatus === "running");

  const activeAttempt = useRef<NativeRouteAttempt | null>(null);
  const appliedCalculation = useRef<{ result: object; plan: WaypointPlan } | null>(null);
  const lastDispatched = useRef<string | null>(null);

  const payload = style === "manual" ? manualBody : routedBody;
  const planKey = current.destination && payload
    ? JSON.stringify([session.data?.cache_scope, character, style, payload]) : null;
  const displayedRoute = useRef({ script, route, key: planKey });
  displayedRoute.current = { script, route, key: planKey };
  const native = style !== "manual";
  const canCalculate = Boolean(csrf && session.data?.user && !session.data.user.locked);
  const blocked = importScript.isPending || reverse.isPending || waitingForReturn
    || (native ? calculation.pending : compile.isPending);
  const dispatchableKey = useRef<string | null>(null);
  dispatchableKey.current = canCalculate && !blocked ? planKey : null;
  const sameAttempt = planKey !== null && activeAttempt.current?.key === planKey;
  const sameCompile = planKey !== null && compile.variables?.key === planKey;
  const rateLimited = calculation.create.error instanceof ApiError && calculation.create.error.status === 429;
  const now = performance.now();
  const dispatch = nextRouteDispatch({
    key: canCalculate ? planKey : null, lastDispatched: lastDispatched.current, native, blocked,
    rateLimited, attempt: activeAttempt.current, slotAvailableAt: calculation.slotAvailableAt, now,
  });
  const delay = dispatch?.delay;
  const retry = dispatch?.retry;

  function runCalculation(retryAttempt?: NativeRouteAttempt) {
    if (!planKey || planKey !== dispatchableKey.current) return;
    dispatchableKey.current = null;
    lastDispatched.current = planKey;
    setCopyStatus(null);
    setBeforeReverse(null);
    setQueuedReverse(null);
    if (style === "manual" && manualBody) {
      compile.mutate({ key: planKey, body: manualBody });
    } else if (style !== "manual" && routedBody) {
      const attempt = retryAttempt ?? { id: crypto.randomUUID(), key: planKey, startedAt: performance.now() };
      activeAttempt.current = attempt;
      calculation.create.mutate({ request_id: attempt.id, mode: style, ...routedBody });
    }
  }

  // Auto-calculate smoothly whenever waypoints, mode, or training options change.
  useEffect(() => {
    if (delay === undefined) return;
    const timer = window.setTimeout(() => runCalculation(retry), delay);
    return () => window.clearTimeout(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [planKey, delay, retry, csrf, calculation.create.submittedAt]);

  const nativeResult = calculation.result.data;
  const ownNativeResult = sameAttempt && calculation.create.data?.id === activeAttempt.current?.id
    && nativeResult?.status === "ready" ? nativeResult : undefined;
  const calculated = native ? ownNativeResult : sameCompile ? compile.data : undefined;
  useEffect(() => {
    if (!calculated?.preview) return;
    if (appliedCalculation.current?.result === calculated && appliedCalculation.current.plan === current) return;
    appliedCalculation.current = { result: calculated, plan: current };
    if (calculated.script !== null) onDraft({ applied: calculated.script });
    onPreview(calculated.preview, current);
  }, [calculated, current, onDraft, onPreview]);

  // Apply async reverse route result.
  useEffect(() => {
    const result = returnRoute.data;
    if (!queuedReverse || result?.status !== "ready" || !result.preview) return;
    setQueuedReverse(null);
    const { original } = queuedReverse;
    if (queuedReverse.key !== planKey || original.script !== script || original.preview !== route) return;
    setBeforeReverse(original);
    if (result.script !== null) onDraft({ applied: result.script });
    onPreview(result.preview);
  }, [queuedReverse, returnRoute.data, script, route, planKey, onDraft, onPreview]);

  const waitingForSlot = canCalculate && native && !!planKey
    && (retry !== undefined || (lastDispatched.current !== planKey
      && (calculation.pending || calculation.slotAvailableAt > now)));
  const calculating = waitingForSlot || (native ? sameAttempt && calculation.pending : sameCompile && compile.isPending);
  const busy = calculating || importScript.isPending || reverse.isPending || waitingForReturn;
  const exportable = !!route && route.preview_only !== true && !!script.trim();

  function cancelImport() {
    activeImport.current?.abort();
    activeImport.current = null;
    importScript.reset();
  }

  function loadOrPreview(source: string | number) {
    if (busy || activeImport.current || (typeof source === "string" && (!csrf || !source.trim()))) return;
    const request = new AbortController();
    activeImport.current = request;
    importScript.mutate({ source, signal: request.signal }, {
      onSuccess: (result) => {
        if (request.signal.aborted) return;
        // A successful import supersedes calculations from the current waypoint plan.
        activeAttempt.current = null;
        lastDispatched.current = planKey;
        compile.reset();
        reverse.reset();
        setCopyStatus(null);
        setBeforeReverse(null);
        setQueuedReverse(null);
        if (typeof source === "number") {
          onDraft({ applied: result.script });
          setLoadOpen(false);
        } else {
          onDraft({ applied: result.script, pasted: undefined });
          setPasteOpen(false);
        }
        onPreview(result.preview);
      },
      onSettled: () => {
        if (activeImport.current === request) activeImport.current = null;
      },
    });
  }

  function download() {
    const blobUrl = URL.createObjectURL(new Blob([script], { type: "text/plain;charset=utf-8" }));
    const anchor = document.createElement("a");
    anchor.href = blobUrl;
    anchor.download = "route.txt";
    anchor.click();
    window.setTimeout(() => URL.revokeObjectURL(blobUrl), 1000);
  }

  async function copyScript() {
    if (!exportable) return;
    try {
      await navigator.clipboard.writeText(script);
      setCopyStatus("copied");
      window.setTimeout(() => setCopyStatus((prev) => (prev === "copied" ? null : prev)), 2500);
    } catch {
      setCopyStatus("copyUnavailable");
    }
  }

  function reverseExternalRoute() {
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
          setQueuedReverse({ id: next.id, original, key: planKey });
          return;
        }
        const current = displayedRoute.current;
        if (current.key !== planKey || current.script !== original.script || current.route !== original.preview) return;
        setBeforeReverse(original);
        onDraft({ applied: next.script });
        onPreview(next.preview);
      },
    });
  }

  function areaBadge(point: WaypointDraft) {
    const area = itineraryArea(region, point.area);
    if (area === 0) return null;
    const choice = caveChoices?.find((c) => c.region === area);
    return choice?.name ?? t("caveRegion", { number: String(area) });
  }

  function renderPointRow(point: WaypointDraft, index: number, kind: Placement) {
    const label = kind === "start" ? `${mapText("start")} · ${reporter}` : mapWaypointLabel(point.id, index, locale);
    const isEditing = editingId === point.id;
    const areaName = areaBadge(point);
    const number = index.toLocaleString(locale);
    return (
      <li key={point.id} className="planner-stop-item">
        <div className="planner-stop-row">
          <span className={`planner-dot planner-dot-${kind}`} aria-hidden="true" />
          <div className="planner-stop-meta">
            <span className="planner-stop-title">{label}</span>
            <span className="planner-stop-coords">
              {pointSummary(point, locale)}
              {areaName && ` · ${areaName}`}
            </span>
          </div>
          <div className="planner-stop-actions">
            {kind === "stop" && (
              <>
                <Button
                  type="button"
                  size="icon-xs"
                  variant="ghost"
                  disabled={index === 1}
                  aria-label={t("stopUp", { number })}
                  title={t("stopUp", { number })}
                  onClick={() => editor.moveStop(point.id, -1)}
                >
                  <ArrowUp aria-hidden="true" />
                </Button>
                <Button
                  type="button"
                  size="icon-xs"
                  variant="ghost"
                  disabled={index === current.stops.length}
                  aria-label={t("stopDown", { number })}
                  title={t("stopDown", { number })}
                  onClick={() => editor.moveStop(point.id, 1)}
                >
                  <ArrowDown aria-hidden="true" />
                </Button>
              </>
            )}
            <Button
              type="button"
              size="icon-xs"
              variant={isEditing ? "secondary" : "ghost"}
              aria-expanded={isEditing}
              aria-label={`${t("editCoordinates")}: ${label}`}
              title={t("editCoordinates")}
              onClick={() => setEditingId(isEditing ? null : point.id)}
            >
              <Pencil aria-hidden="true" />
            </Button>
            {kind !== "start" && (
              <Button
                type="button"
                size="icon-xs"
                variant="ghost"
                aria-label={kind === "destination" ? t("removeDestination") : t("removeStop", { number })}
                title={kind === "destination" ? t("removeDestination") : t("removeStop", { number })}
                onClick={() => {
                  if (editingId === point.id) setEditingId(null);
                  editor.remove(point.id);
                }}
              >
                <X aria-hidden="true" />
              </Button>
            )}
          </div>
        </div>
        {isEditing && (
          <div className="planner-stop-editor">
            {areas && (
              <label className="planner-field-full">
                <span>{t("waypointArea")}</span>
                <select
                  value={itineraryArea(region, point.area)}
                  onChange={(event) => editor.update({ ...point, area: Number(event.target.value) })}
                >
                  <option value="0">{t("outdoors")}</option>
                  {focusArea !== 0 && !areas.some((choice) => choice.region === focusArea) && (
                    <option value={focusArea}>{t("caveRegion", { number: String(focusArea) })}</option>
                  )}
                  {areas.map((choice) => (
                    <option key={choice.region} value={choice.region}>
                      {choice.name ? `${choice.name} (${choice.region})` : t("caveRegion", { number: String(choice.region) })}
                    </option>
                  ))}
                </select>
              </label>
            )}
            <div className="planner-xyz-grid">
              {(["x", "y", "z"] as const).map((axis) => (
                <label key={axis}>
                  <span>{axis.toUpperCase()}</span>
                  <input
                    type="number"
                    min={-1000000}
                    max={1000000}
                    step="any"
                    value={point[axis]}
                    aria-label={t("waypointAxis", { point: label, axis: axis.toUpperCase() })}
                    placeholder={axis === "z" && style !== "manual" ? t("automaticHeight") : undefined}
                    onChange={(event) => editor.update({ ...point, [axis]: event.target.value })}
                  />
                </label>
              ))}
            </div>
          </div>
        )}
      </li>
    );
  }

  const calcFailed = sameAttempt && (
    calculation.create.isError
    || calculation.result.isError
    || (calculation.status != null && !["queued", "running", "ready"].includes(calculation.status))
  );
  const calculationError = (sameCompile && compile.error) || (sameAttempt && !waitingForSlot
    && (calculation.create.error || calculation.result.error));
  const canRetry = canCalculate && !!planKey && !blocked && !calculating && (calcFailed || !!calculationError);
  const destHeadline = current.destination ? pointSummary(current.destination, locale) : t("clickMap");

  return (
    <aside className="panel route-planner" aria-label={t("routePlanner")} lang={locale}>
      <div className="planner-head">
        <div className="planner-head-title">
          <span className="card-label">{t("routePlanner")}</span>
          <h3>{reporter} → {destHeadline}</h3>
        </div>
        <Button
          type="button"
          size="icon-sm"
          variant="ghost"
          aria-label={t("close")}
          title={t("close")}
          onClick={onClose}
        >
          <X aria-hidden="true" />
        </Button>
      </div>

      <div className="planner-kpis" aria-live="polite">
        <div className="planner-kpi">
          <span>{t("distanceLabel")}</span>
          <strong>{route ? Math.round(route.distance).toLocaleString(locale) : "—"}</strong>
        </div>
        <div className="planner-kpi">
          <span>{t("timeLabel")}</span>
          <strong>{route ? formatDuration(route.estimated_seconds, locale) : "—"}</strong>
        </div>
        <div className="planner-kpi">
          <span>{t("teleportsLabel")}</span>
          <strong>{route ? route.teleports.toLocaleString(locale) : "—"}</strong>
        </div>
      </div>

      {route && !route.teleport_steps?.length && (route.estimated_gold != null || route.teleports > 0 || route.wait_ms > 0) && (
        <div className="planner-fare-line">
          {(route.estimated_gold != null || route.teleports > 0) && (
            <span>
              {route.estimated_gold != null
                ? t("estimate", { amount: route.estimated_gold.toLocaleString(locale) })
                : t("unknownTotal")}
            </span>
          )}
          {route.wait_ms > 0 && (
            <span>{t("waiting", { number: (route.wait_ms / 1000).toLocaleString(locale) })}</span>
          )}
        </div>
      )}

      {!!route?.teleport_steps?.length && (
        <details className="planner-fares">
          <summary>
            <span>{t("fares")} ({route.teleport_steps.length})</span>
            <span className="planner-fares-summary-meta">
              {route.estimated_gold != null
                ? t("estimate", { amount: route.estimated_gold.toLocaleString(locale) })
                : t("unknownTotal")}
            </span>
          </summary>
          {route.fare_estimate && (
            <small className="muted">
              {t("observed", { date: new Date(route.fare_estimate.at * 1000).toLocaleString(locale) })}
            </small>
          )}
          <ol>
            {route.teleport_steps.map(({ line, source, destination, fare, walk_on_trigger, walk_on_arrival: arrival }) => {
              const arrivalArea = arrival ? routePointArea(arrival) : null;
              const cave = arrivalArea === 0 ? null : arrivalArea;
              const area = cave === null ? t("outdoors")
                : caveChoices?.find(({ region }) => region === cave)?.name ?? t("caveRegion", { number: String(cave) });
              const point = arrival ? portalCoordinates(arrival) : null;
              const leg = arrival && cave !== null ? routeArrivalLeg(route.legs, arrival) : null;
              return (
                <li key={line}>
                  <span>{fare?.source_name ?? source} → {fare?.destination_name ?? destination}</span>
                  {" · "}
                  <strong>{fare ? t("gold", { amount: fare.gold.toLocaleString(locale) }) : t("unknown")}</strong>
                  {walk_on_trigger && ` · ${t("walkOnPortal")}`}
                  {point && (
                    <div className="muted">
                      {t("portalArrival", { area, point })}
                    </div>
                  )}
                  {leg !== null && (
                    <Button type="button" size="sm" variant="outline" onClick={() => onViewArrival(leg)}
                      aria-label={`${t("viewPortalArrival")} · ${area} · ${point}`}>
                      {t("viewPortalArrival")}
                    </Button>
                  )}
                </li>
              );
            })}
          </ol>
        </details>
      )}

      {calculating && (
        <p className="planner-status" role="status">
          {waitingForSlot ? statusText("waiting_for_slot") : style === "manual"
            ? t("building")
            : calculation.status
              ? statusText(calculationStatus(calculation.status, style === "job_ferries" ? "job" : "outdoor"))
              : statusText(calculationStatus("running", style === "job_ferries" ? "job" : "outdoor"))}
        </p>
      )}
      {!calculating && sameAttempt && calculation.status && calculation.status !== "ready" && !calculation.result.error && (
        <p className="planner-status" role="status">
          {statusText(calculationStatus(calculation.status, style === "job_ferries" ? "job" : "outdoor"))}
        </p>
      )}
      {(calculationError || reverse.error) && (
        <p className="planner-error" role="alert">
          <RequestErrorText error={calculationError || reverse.error} />
        </p>
      )}
      {queuedReverse && queuedReverse.key === planKey && (returnRoute.error
        ? <p className="planner-error" role="alert"><RequestErrorText error={returnRoute.error} /></p>
        : returnStatus && <p className="planner-status" role="status">{statusText(calculationStatus(returnStatus, "outdoor"))}</p>)}
      {route?.preview_only && <p className="planner-status" role="status">{t("walkOnPreview")}</p>}
      {route && route.skipped_lines.length > 0 && (
        <p className="planner-status">
          {t("skipped", {
            lines: new Intl.ListFormat(locale, { style: "short" }).format(
              route.skipped_lines.map((line) => line.toLocaleString(locale)),
            ),
          })}
        </p>
      )}
      {canRetry && (
        <Button type="button" size="sm" variant="outline" onClick={() => runCalculation()}>
          <RotateCcw aria-hidden="true" />
          {t("calculate")}
        </Button>
      )}

      <ol className="planner-stops" aria-label={t("editWaypoints")}>
        {renderPointRow(current.start, 0, "start")}
        {current.stops.map((stop, idx) => renderPointRow(stop, idx + 1, "stop"))}
        {current.destination ? (
          renderPointRow(current.destination, current.stops.length + 1, "destination")
        ) : (
          <li className="planner-stop-item">
            <div className="planner-stop-row">
              <span className="planner-dot planner-dot-destination" aria-hidden="true" />
              <button
                type="button"
                className="planner-stop-placeholder"
                onClick={() => setClickTarget("destination")}
              >
                <span className="planner-stop-title">{mapText("destination")}</span>
                <span className="planner-stop-coords">{t("clickMap")}</span>
              </button>
              <Button
                type="button"
                size="icon-xs"
                variant="ghost"
                aria-label={t("enterDestination")}
                title={t("enterDestination")}
                onClick={() => {
                  editor.place("destination", origin, undefined, style !== "manual");
                  setEditingId("destination");
                }}
              >
                <Pencil aria-hidden="true" />
              </Button>
            </div>
          </li>
        )}
      </ol>

      {(current.destination || current.stops.length > 0 || editor.canUndo || route) && (
        <div className="planner-mini-actions">
          <Button type="button" size="xs" variant="ghost" onClick={route ? onFit : onFitWaypoints}>
            <Maximize2 aria-hidden="true" />
            {t("fit")}
          </Button>
          {current.destination && (
            <Button type="button" size="xs" variant="ghost" onClick={editor.reverse}>
              <ArrowLeftRight aria-hidden="true" />
              {t("reverseWaypoints")}
            </Button>
          )}
          {editor.canUndo && (
            <Button type="button" size="xs" variant="ghost" onClick={editor.undo}>
              <Undo2 aria-hidden="true" />
              {t("undo")}
            </Button>
          )}
          {(current.destination || current.stops.length > 0 || route) && (
            <Button
              type="button"
              size="xs"
              variant="ghost"
              aria-label={t("clearWaypoints")}
              title={t("clearWaypoints")}
              onClick={() => {
                setEditingId(null);
                setBeforeReverse(null);
                setQueuedReverse(null);
                lastDispatched.current = null;
                onClear();
              }}
            >
              <Trash2 aria-hidden="true" />
              {t("clear")}
            </Button>
          )}
        </div>
      )}

      <div className="segmented planner-destination-mode" role="group" aria-label={t("scriptDestination")}>
        <Button
          type="button"
          size="sm"
          variant="ghost"
          aria-pressed={current.training}
          onClick={() => editor.change((plan) => plan.training ? plan : { ...plan, training: true })}
        >
          {t("train")}
        </Button>
        <Button
          type="button"
          size="sm"
          variant="ghost"
          aria-pressed={!current.training}
          onClick={() => editor.change((plan) => plan.training ? { ...plan, training: false } : plan)}
        >
          {t("walk")}
        </Button>
      </div>

      {current.training && (
        <div className="planner-training-box">
          <label className="planner-field-inline">
            <span>{t("trainingRadius")}</span>
            <input
              type="number"
              min={0}
              max={1000}
              step={1}
              placeholder={t("profileRadius")}
              value={current.radius}
              onChange={(event) => {
                const radius = event.target.value;
                editor.change((plan) => ({ ...plan, radius }));
              }}
            />
          </label>
          <small className="muted">{t("trainingHelp")}</small>
        </div>
      )}

      <div className="planner-export">
        <Button
          type="button"
          className="planner-copy-btn"
          disabled={!exportable || busy}
          onClick={copyScript}
        >
          {copyStatus === "copied" ? <Check aria-hidden="true" /> : <Copy aria-hidden="true" />}
          {copyStatus === "copied" ? t("copied") : t("copy")}
        </Button>
        <div className="planner-action-row">
          <Button
            type="button"
            size="sm"
            variant="outline"
            disabled={!exportable || busy || !session.data?.csrf_token || !!session.data?.user?.locked}
            onClick={() => setSaveOpen(true)}
          >
            <Save aria-hidden="true" />
            {t("saveScript")}
          </Button>
          <Button
            type="button"
            size="sm"
            variant="outline"
            disabled={busy}
            onClick={() => setLoadOpen(true)}
          >
            <FolderOpen aria-hidden="true" />
            {t("load")}
          </Button>
          <Button
            type="button"
            size="sm"
            variant="outline"
            disabled={!exportable || busy}
            onClick={download}
          >
            <Download aria-hidden="true" />
            {t("download")}
          </Button>
        </div>
        {copyStatus === "copyUnavailable" && <p className="planner-status" role="status">{t("copyUnavailable")}</p>}
        {exportable && !fromWaypoints && route && route.skipped_lines.length === 0 && route.legs.flat().length >= 2 && (
          <div className="actions">
            <Button type="button" size="sm" variant="outline" disabled={busy || !csrf} onClick={reverseExternalRoute}>
              <ArrowLeftRight aria-hidden="true" />
              {t("reverse")}
            </Button>
            {beforeReverse && (
              <Button
                type="button"
                size="sm"
                variant="outline"
                disabled={busy}
                onClick={() => {
                  onDraft({ applied: beforeReverse.script });
                  onPreview(beforeReverse.preview);
                  setBeforeReverse(null);
                }}
              >
                {t("undoReverse")}
              </Button>
            )}
          </div>
        )}
      </div>

      <div className="planner-section">
        <div className="planner-click-group">
          <span className="planner-section-label">{t("clickSets")}</span>
          <div className="planner-click-radios" role="radiogroup" aria-label={t("clickSets")}>
            {(
              [
                ["destination", mapText("destination")],
                ["stop", t("stopLabel")],
                ["start", mapText("start")],
              ] as const
            ).map(([target, label]) => {
              const active = clickTarget === target;
              const disabled = target === "stop" && current.stops.length >= maxStops;
              return (
                <Button
                  key={target}
                  type="button"
                  size="sm"
                  role="radio"
                  aria-checked={active}
                  variant="outline"
                  className="planner-click-radio"
                  data-kind={target}
                  disabled={disabled}
                  onClick={() => setClickTarget(target)}
                >
                  <span className={`planner-dot planner-dot-${target}`} aria-hidden="true" />
                  {label}
                </Button>
              );
            })}
          </div>
        </div>

        {(walking || allowTeleports || jobFerries) && (
          <label className="planner-field-full">
            <span>{t("mode")}</span>
            <select value={style} onChange={(event) => setStyle(event.target.value as WaypointStyle)}>
              {allowTeleports && <option value="allow_teleports">{t("allowTeleports")}</option>}
              {walking && <option value="walking">{t("walking")}</option>}
              {jobFerries && <option value="job_ferries">{t("jobFerries")}</option>}
              <option value="manual">{t("manualWaypoints")}</option>
            </select>
          </label>
        )}

        {mixedAreas && areas === null && (
          <p className="planner-status" role="status">{t("regionsNeedTeleports")}</p>
        )}

        <p className="planner-hint">{t("dragHint")}</p>

        <div>
          <Button type="button" size="sm" variant="outline" onClick={() => setPasteOpen(true)}>
            <ClipboardPaste aria-hidden="true" />
            {t("pasteScript")}
          </Button>
        </div>
      </div>

      <SaveRouteDialog
        open={saveOpen}
        onOpenChange={setSaveOpen}
        character={character}
        script={script}
        fareSource={route?.fare_estimate?.source}
        canSave={exportable}
        busy={busy}
      />
      <LoadRouteDialog
        open={loadOpen}
        onOpenChange={(open) => {
          if (!open) cancelImport();
          setLoadOpen(open);
        }}
        character={character}
        busy={busy}
        loadError={typeof importScript.variables?.source === "number" ? importScript.error : null}
        onLoad={loadOrPreview}
      />
      <PasteRouteDialog
        open={pasteOpen}
        onOpenChange={(open) => {
          if (!open) cancelImport();
          setPasteOpen(open);
        }}
        script={pasteText}
        onChange={(value) => {
          onDraft({ pasted: value });
          importScript.reset();
        }}
        onSubmit={() => loadOrPreview(pasteText)}
        onClear={() => {
          onDraft({ pasted: "" });
          importScript.reset();
        }}
        busy={busy}
        error={typeof importScript.variables?.source === "string" ? importScript.error : null}
      />
    </aside>
  );
}
