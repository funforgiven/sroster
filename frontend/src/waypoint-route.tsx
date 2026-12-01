import { useMutation } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { post } from "./lib/api";
import { useCopy, useLocale } from "./lib/locale";
import { mapWaypointLabel } from "./lib/map-copy";
import { routeCopy } from "./lib/route-copy";
import { useSession } from "./lib/session";
import { draftRequest, maxStops, orderedPoints, type Coordinates, type DraftRequest,
  type WaypointEditor, type WaypointPlan } from "./lib/route-draft";
import type { RoutePreview } from "./route-preview";

export function WaypointRoute({ character, region, origin, editor, onClear, onFit, busy, onUse }: {
  character: number; region: number; origin: Coordinates; editor: WaypointEditor;
  onClear: () => void; onFit: () => void;
  busy: boolean; onUse: (script: string, preview: RoutePreview) => void;
}) {
  const locale = useLocale();
  const t = useCopy(routeCopy);
  const csrf = useSession().data?.csrf_token;
  const { current } = editor;
  const body = draftRequest(region, current);
  const compile = useMutation({
    mutationFn: ({ snapshot, body }: { snapshot: WaypointPlan; body: DraftRequest }) =>
      post<{ script: string; preview: RoutePreview }>(`/api/characters/${character}/routes/draft`, csrf ?? "", body)
        .then((result) => ({ ...result, snapshot })),
  });
  const result = compile.data?.snapshot === current ? compile.data : null;
  const adding = current.stops.length < maxStops;
  return <section className="stack" lang={locale} aria-label={t("editWaypoints")}>
    <h3>{t("waypoints")}</h3>
    <p>{t("waypointHelp")}</p>
    <div className="actions">
      {!current.destination && <Button variant="outline" onClick={() => editor.place("destination", origin)}>{t("enterDestination")}</Button>}
      <Button variant="outline" disabled={!adding} onClick={() => editor.place("stop", origin)}>{t("enterStop")}</Button>
    </div>
    <ol className="route-waypoints">
      {orderedPoints(current).map((point, index) => {
        const label = mapWaypointLabel(point.id, index, locale);
        const number = index.toLocaleString(locale);
        return <li key={point.id}>
          <fieldset className="actions">
            <legend>{label}</legend>
            {(["x", "y", "z"] as const).map((axis) => <label key={axis}>
              {axis.toUpperCase()}
              <input type="number" min={-1000000} max={1000000} step="any" value={point[axis]}
                aria-label={t("waypointAxis", { point: label, axis: axis.toUpperCase() })}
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
      <Button disabled={!body || !csrf || compile.isPending || busy} onClick={() => {
        if (body) compile.mutate({ snapshot: current, body });
      }}>{t("buildScript")}</Button>
      {result && <Button variant="outline" disabled={busy} onClick={() => onUse(result.script, result.preview)}>{t("useWaypoints")}</Button>}
    </div>
    {compile.isPending && <p role="status">{t("building")}</p>}
    {compile.error && <p role="alert" lang="en">{compile.error.message}</p>}
  </section>;
}
