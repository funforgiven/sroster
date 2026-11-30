import { useMutation } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { post } from "./lib/api";
import { useSession } from "./lib/session";
import { draftRequest, maxStops, orderedPoints, type Coordinates, type DraftRequest,
  type WaypointEditor, type WaypointPlan } from "./lib/route-draft";
import type { RoutePreview } from "./route-preview";

export function WaypointRoute({ character, region, origin, editor, onClear, onFit, busy, onUse }: {
  character: number; region: number; origin: Coordinates; editor: WaypointEditor;
  onClear: () => void; onFit: () => void;
  busy: boolean; onUse: (script: string, preview: RoutePreview) => void;
}) {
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
  return <section className="stack" aria-label="Edit route waypoints">
    <h3>Waypoints</h3>
    <p>Place points on the map or enter coordinates. The script follows the points in order.</p>
    <div className="actions">
      {!current.destination && <Button variant="outline" onClick={() => editor.place("destination", origin)}>Enter destination</Button>}
      <Button variant="outline" disabled={!adding} onClick={() => editor.place("stop", origin)}>Enter stop</Button>
    </div>
    <ol className="route-waypoints">
      {orderedPoints(current).map((point, index) => {
        const label = point.id === "start" ? "Start" : point.id === "destination" ? "Destination" : `Stop ${index}`;
        return <li key={point.id}>
          <fieldset className="actions">
            <legend>{label}</legend>
            {(["x", "y", "z"] as const).map((axis) => <label key={axis}>
              {axis.toUpperCase()}
              <input type="number" min={-1000000} max={1000000} step="any" value={point[axis]}
                aria-label={`${label} ${axis.toUpperCase()}`}
                onChange={(event) => editor.update({ ...point, [axis]: event.target.value })} />
            </label>)}
            {point.id !== "start" && point.id !== "destination" && <>
              <Button variant="outline" disabled={index === 1} onClick={() => editor.moveStop(point.id, -1)}>Move {label.toLowerCase()} up</Button>
              <Button variant="outline" disabled={index === current.stops.length} onClick={() => editor.moveStop(point.id, 1)}>Move {label.toLowerCase()} down</Button>
            </>}
            {point.id !== "start" && <Button variant="outline" onClick={() => editor.remove(point.id)}>Remove {label.toLowerCase()}</Button>}
          </fieldset>
        </li>;
      })}
    </ol>
    <div className="actions">
      <Button variant="outline" onClick={onFit}>Fit waypoints</Button>
      <Button variant="outline" disabled={!current.destination} onClick={editor.reverse}>Reverse</Button>
      <Button variant="outline" disabled={!editor.canUndo} onClick={editor.undo}>Undo</Button>
      <Button variant="outline" onClick={onClear}>Clear waypoints</Button>
    </div>
    <div className="actions">
      <label>Script destination <select value={current.training ? "train" : "walk"} onChange={(event) => {
        const training = event.target.value === "train";
        editor.change((plan) => ({ ...plan, training }));
      }}><option value="walk">Just walk</option><option value="train">Train here</option></select></label>
      {current.training && <label>Training radius <input type="number" min={0} max={1000} step={1}
        placeholder="Active profile radius" value={current.radius} onChange={(event) => {
          const radius = event.target.value;
          editor.change((plan) => ({ ...plan, radius }));
        }} /></label>}
    </div>
    {current.training && <p>Start the route where the town loop ends. Save it to your library, then assign it to the active area under Training area → Script.</p>}
    <div className="actions">
      <Button disabled={!body || !csrf || compile.isPending || busy} onClick={() => {
        if (body) compile.mutate({ snapshot: current, body });
      }}>Build script</Button>
      {result && <Button variant="outline" disabled={busy} onClick={() => onUse(result.script, result.preview)}>Use waypoint script</Button>}
    </div>
    {compile.isPending && <p role="status">Building script…</p>}
    {compile.error && <p role="alert">{compile.error.message}</p>}
  </section>;
}
