import { useState } from "react";
import { useMutation } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { post } from "./lib/api";
import { useCopy, useLocale } from "./lib/locale";
import { mapWaypointLabel } from "./lib/map-copy";
import { itineraryArea } from "./lib/map-coordinates";
import { routeCopy, routeStatusCopy } from "./lib/route-copy";
import { draftRequest, maxStops, orderedPoints, routedDraft, type CaveChoice, type Coordinates, type DraftRequest,
  type WaypointEditor, type WaypointPlan, type WaypointStyle } from "./lib/route-draft";
import { calculationStatus, useRouteCalculation } from "./native-route";
import type { RoutePreview } from "./route-preview";

export function WaypointRoute({
  character, reporter, region, origin, editor, onClear, onFit, busy, walking, allowTeleports, caveChoices, jobFerries, style, setStyle, onUse,
}: {
  character: number; reporter: string; region: number; origin: Coordinates; editor: WaypointEditor;
  onClear: () => void; onFit: () => void;
  busy: boolean; walking: boolean; allowTeleports: boolean; caveChoices: CaveChoice[] | null; jobFerries: boolean;
  style: WaypointStyle; setStyle: (style: WaypointStyle) => void;
  onUse: (script: string | null, preview: RoutePreview) => void;
}) {
  const locale = useLocale();
  const t = useCopy(routeCopy);
  const statusText = useCopy(routeStatusCopy);
  const calculation = useRouteCalculation(character);
  const { csrf } = calculation;
  const [attempt, setAttempt] = useState<{ id: string; snapshot: WaypointPlan; style: WaypointStyle } | null>(null);
  const { current } = editor;
  const body = draftRequest(region, current);
  const compile = useMutation({
    mutationFn: ({ snapshot, body }: { snapshot: WaypointPlan; body: DraftRequest }) =>
      post<{ script: string; preview: RoutePreview }>(`/api/characters/${character}/routes/draft`, csrf ?? "", body)
        .then((result) => ({ ...result, snapshot })),
  });
  const areas = style === "allow_teleports" ? caveChoices : null;
  const waypoints = orderedPoints(current);
  const focusArea = itineraryArea(region);
  const mixedAreas = waypoints.some((point) => itineraryArea(region, point.area) !== focusArea);
  const routed = style !== "manual" ? routedDraft(current, region, areas) : null;
  const samePlan = attempt?.snapshot === current && attempt.style === style;
  const solved = samePlan && calculation.create.data?.request.request_id === attempt?.id
    && calculation.result.isSuccess && calculation.status === "ready" ? calculation.result.data : null;
  const result = style === "manual" ? compile.data?.snapshot === current ? compile.data : null : solved;
  const adding = current.stops.length < maxStops;
  return <section className="stack" lang={locale} aria-label={t("editWaypoints")}>
    <h3>{t("waypointsFor", { name: reporter })}</h3>
    <p>{t("waypointHelp")}</p>
    {(walking || allowTeleports || jobFerries) && <label>{t("mode")} <select value={style} onChange={(event) => setStyle(event.target.value as WaypointStyle)}>
      {allowTeleports && <option value="allow_teleports">{t("allowTeleports")}</option>}
      {walking && <option value="walking">{t("walking")}</option>}
      {jobFerries && <option value="job_ferries">{t("jobFerries")}</option>}
      <option value="manual">{t("manualWaypoints")}</option>
    </select></label>}
    {mixedAreas && areas === null && <p role="status">{t("regionsNeedTeleports")}</p>}
    <div className="actions">
      {!current.destination && <Button variant="outline" onClick={() => editor.place("destination", origin, undefined, style !== "manual")}>{t("enterDestination")}</Button>}
      <Button variant="outline" disabled={!adding} onClick={() => editor.place("stop", origin, undefined, style !== "manual")}>{t("enterStop")}</Button>
    </div>
    <ol className="route-waypoints">
      {waypoints.map((point, index) => {
        const label = mapWaypointLabel(point.id, index, locale);
        const number = index.toLocaleString(locale);
        return <li key={point.id}>
          <fieldset className="actions">
            <legend>{label}</legend>
            {areas && <label>{t("waypointArea")} <select value={itineraryArea(region, point.area)}
              onChange={(event) => editor.update({ ...point, area: Number(event.target.value) })}>
              <option value="0">{t("outdoors")}</option>
              {focusArea !== 0 && !areas.some((choice) => choice.region === focusArea) &&
                <option value={focusArea}>{t("caveRegion", { number: String(focusArea) })}</option>}
              {areas.map((choice) => <option key={choice.region} value={choice.region}>
                {choice.name ? `${choice.name} (${choice.region})` : t("caveRegion", { number: String(choice.region) })}
              </option>)}
            </select></label>}
            {(["x", "y", "z"] as const).map((axis) => <label key={axis}>
              {axis.toUpperCase()}
              <input type="number" min={-1000000} max={1000000} step="any" value={point[axis]}
                aria-label={t("waypointAxis", { point: label, axis: axis.toUpperCase() })}
                placeholder={axis === "z" && style !== "manual" ? t("automaticHeight") : undefined}
                onChange={(event) => editor.update({ ...point, [axis]: event.target.value })} />
            </label>)}
            {point.id !== "start" && point.id !== "destination" && <>
              <Button variant="outline" disabled={index === 1} onClick={() => editor.moveStop(point.id, -1)}>{t("stopUp", { number })}</Button>
              <Button variant="outline" disabled={index === current.stops.length} onClick={() => editor.moveStop(point.id, 1)}>{t("stopDown", { number })}</Button>
            </>}
            {point.id !== "start" && <Button variant="outline" onClick={() => editor.remove(point.id)}>
              {point.id === "destination" ? t("removeDestination") : t("removeStop", { number })}
            </Button>}
          </fieldset>
        </li>;
      })}
    </ol>
    <div className="actions">
      <Button variant="outline" onClick={onFit}>{t("fitWaypoints")}</Button>
      <Button variant="outline" disabled={!current.destination} onClick={editor.reverse}>{t("reverseWaypoints")}</Button>
      <Button variant="outline" disabled={!editor.canUndo} onClick={editor.undo}>{t("undo")}</Button>
      <Button variant="outline" onClick={onClear}>{t("clearWaypoints")}</Button>
    </div>
    <div className="actions">
      <label>{t("scriptDestination")} <select value={current.training ? "train" : "walk"} onChange={(event) => {
        const training = event.target.value === "train";
        editor.change((plan) => ({ ...plan, training }));
      }}><option value="walk">{t("walk")}</option><option value="train">{t("train")}</option></select></label>
      {current.training && <label>{t("trainingRadius")} <input type="number" min={0} max={1000} step={1}
        placeholder={t("profileRadius")} value={current.radius} onChange={(event) => {
          const radius = event.target.value;
          editor.change((plan) => ({ ...plan, radius }));
        }} /></label>}
    </div>
    {current.training && <p>{t("trainingHelp")}</p>}
    <div className="actions">
      <Button disabled={!(style === "manual" ? body : routed) || !csrf || compile.isPending || calculation.pending || busy} onClick={() => {
        if (style === "manual") {
          if (body) compile.mutate({ snapshot: current, body });
        } else if (routed) {
          const id = samePlan && calculation.create.isError && attempt ? attempt.id : crypto.randomUUID();
          setAttempt({ id, snapshot: current, style });
          calculation.create.mutate({ request_id: id, mode: style, ...routed });
        }
      }}>{t(style === "manual" ? "buildScript" : "calculate")}</Button>
      {result?.preview && <Button variant="outline" disabled={busy} onClick={() => {
        if (result.preview) onUse(result.script, result.preview);
      }}>{t(result.script === null ? "showPlannedRoute" : "useWaypoints")}</Button>}
    </div>
    {style === "manual" && compile.isPending && <p role="status">{t("building")}</p>}
    {style === "manual" && compile.error && <p role="alert" lang="en">{compile.error.message}</p>}
    {samePlan && calculation.create.error && <p role="alert" lang="en">{calculation.create.error.message}</p>}
    {samePlan && calculation.result.error && <p role="alert" lang="en">{calculation.result.error.message}</p>}
    {samePlan && calculation.status && !calculation.result.error && <p role="status">
      {statusText(calculationStatus(calculation.status, calculation.create.data?.request.mode === "job_ferries" ? "job" : "outdoor"))}
    </p>}
  </section>;
}
