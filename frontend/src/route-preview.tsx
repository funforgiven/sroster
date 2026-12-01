import { useState, type ComponentProps } from "react";
import { useMutation } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api, post } from "./lib/api";
import { useSession } from "./lib/session";
import { copyFor, useLocale } from "./lib/locale";
import { RouteLibrary, type FareSource } from "./route-library";
import { NativeRoute } from "./native-route";
import { WaypointRoute } from "./waypoint-route";
import type { WaypointPlan } from "./lib/route-draft";

type Waypoint = { line: number; x: number; y: number; z: number; region?: number };
type TeleportStep = {
  line: number;
  source: string;
  destination: string;
  fare: { gold: number; source_name?: string; destination_name?: string } | null;
};
const routeCopy = {
  estimate: ["{amount} gold estimated", "Tahmini {amount} altın", "Geschätzt {amount} Gold", "{amount} de oro estimado", "{amount} de ouro estimado"],
  unknownTotal: ["Teleport fare unknown", "Işınlanma ücreti bilinmiyor", "Teleportkosten unbekannt", "Coste de teletransporte desconocido", "Custo de teleporte desconhecido"],
  fares: ["Teleport fares", "Işınlanma ücretleri", "Teleportkosten", "Costes de teletransporte", "Custos de teleporte"],
  gold: ["{amount} gold", "{amount} altın", "{amount} Gold", "{amount} de oro", "{amount} de ouro"],
  unknown: ["Fare unknown", "Ücret bilinmiyor", "Kosten unbekannt", "Coste desconocido", "Custo desconhecido"],
  observed: ["Estimated on {date}", "{date} tarihinde tahmin edildi", "Geschätzt am {date}", "Estimación del {date}", "Estimativa de {date}"],
  reverse: ["Reverse route", "Rotayı ters çevir", "Route umkehren", "Invertir ruta", "Inverter rota"],
  undoReverse: ["Undo reverse", "Ters çevirmeyi geri al", "Umkehr rückgängig machen", "Deshacer inversión", "Desfazer inversão"],
} as const;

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
};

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
  const t = copyFor(routeCopy, locale);
  const [copyStatus, setCopyStatus] = useState("");
  const [beforeReverse, setBeforeReverse] = useState<{ script: string; preview: RoutePreview } | null>(null);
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
    mutationFn: (input: { script: string; fare_source?: FareSource }) =>
      post<{ script: string; preview: RoutePreview }>(`${url}/reverse`, session.data?.csrf_token ?? "", input),
  });
  const busy = preview.isPending || reverse.isPending;
  function publishPreview(text: string, next: RoutePreview, source?: WaypointPlan) {
    setScript(text);
    onPreview(next, source);
  }
  function show(source: string | number) {
    onPreview(null);
    setCopyStatus("");
    setBeforeReverse(null);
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
    setCopyStatus("");
    setBeforeReverse(null);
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
  function useGenerated(text: string, next: RoutePreview, source?: WaypointPlan) {
    preview.reset();
    reverse.reset();
    setCopyStatus("");
    setBeforeReverse(null);
    publishPreview(text, next, source);
  }
  function reverseRoute() {
    if (!route) return;
    reverse.mutate({ script, fare_source: route.fare_estimate?.source }, {
      onSuccess: (next) => {
        setCopyStatus("");
        setBeforeReverse({ script, preview: route });
        publishPreview(next.script, next.preview);
      },
    });
  }
  function undoReverse() {
    if (beforeReverse) useGenerated(beforeReverse.script, beforeReverse.preview);
  }
  return (
    <details className="route-script" open={waypoints ? true : undefined}>
      <summary>Route script</summary>
      {waypoints && <WaypointRoute {...waypoints} character={character} busy={busy}
        onUse={(text, next) => useGenerated(text, next, waypoints.editor.current)} />}
      {native && (
        <NativeRoute
          key={`${native.origin.region}/${native.walking}/${native.worldWalking}/${native.teleports}`}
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
          phBot script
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
            Show on map
          </Button>
          {script && (
            <Button
              type="button"
              variant="outline"
              disabled={busy}
              onClick={() => edit("")}
            >
              Clear script
            </Button>
          )}
        </div>
      </form>
      {(reverse.error || preview.error) && <p role="alert">{(reverse.error ?? preview.error)?.message}</p>}
      {route && (
        <>
          <p role="status">
            {Math.round(route.distance)} units ·{" "}
            {Math.round(route.estimated_seconds)} s estimated ·{" "}
            {route.teleports} {route.teleports === 1 ? "teleport" : "teleports"}{" "}
            · {route.wait_ms / 1000} s waiting{" "}
            · {route.estimated_gold != null || route.teleports === 0
              ? t("estimate", { amount: (route.estimated_gold ?? 0).toLocaleString(locale) })
              : t("unknownTotal")}
          </p>
          {!!route.teleport_steps?.length && (
            <details>
              <summary>{t("fares")}</summary>
              {route.fare_estimate && <p>{t("observed", {
                date: new Date(route.fare_estimate.at * 1000).toLocaleString(locale),
              })}</p>}
              <ol>{route.teleport_steps.map(({ line, source, destination, fare }) => (
                <li key={line}>
                  {fare?.source_name ?? source} → {fare?.destination_name ?? destination}
                  {" · "}{fare ? t("gold", { amount: fare.gold.toLocaleString(locale) }) : t("unknown")}
                </li>
              ))}</ol>
            </details>
          )}
          {route.training && <p>{route.training.radius == null ? "Active training radius unavailable"
            : `Training radius ${route.training.radius.toLocaleString()} units`} · Destination {route.training.x}, {route.training.y}</p>}
          {route.skipped_lines.length > 0 && (
            <p>
              Unrecognized script lines skipped in preview:{" "}
              {route.skipped_lines.join(", ")}
            </p>
          )}
          <div className="actions">
            <Button variant="outline" onClick={onFit}>
              Fit route
            </Button>
            {!fromWaypoints && route.skipped_lines.length === 0 && route.legs.flat().length >= 2 && (
              <Button variant="outline" onClick={reverseRoute} disabled={busy || !session.data?.csrf_token}>
                {t("reverse")}
              </Button>
            )}
            {beforeReverse && <Button variant="outline" onClick={undoReverse} disabled={busy}>
              {t("undoReverse")}
            </Button>}
            <Button
              variant="outline"
              onClick={async () => {
                try {
                  await navigator.clipboard.writeText(script);
                  setCopyStatus("Script copied.");
                } catch {
                  setCopyStatus(
                    "Copy unavailable. Select the script text to copy it.",
                  );
                }
              }}
            >
              Copy script
            </Button>
            <Button variant="outline" onClick={download}>
              Download script
            </Button>
          </div>
          {copyStatus && <p role="status">{copyStatus}</p>}
        </>
      )}
      <RouteLibrary
        character={character}
        script={script}
        fareSource={route?.fare_estimate?.source}
        canSave={!!route}
        busy={busy}
        onLoad={show}
      />
    </details>
  );
}
