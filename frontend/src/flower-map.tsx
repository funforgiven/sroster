import { useEffect, useRef, useState, type PointerEvent } from "react";
import { Button } from "./components/ui/button";
import { useCopy, useLocale } from "./lib/locale";
import { trainingFlowerCopy } from "./lib/training-flower-copy";
import { flowerSpotAt, inMapArea, outdoorRegion, panOffset, screenToSvg } from "./lib/map-coordinates";
import { MapTerrain } from "./map-terrain";
import type { FlowerPosition, FlowerSlot } from "./profile-settings";

type Point = { x: number; y: number };
const size = [600, 360] as const;

export function FlowerMap({ origin, live, slots, reporter, profile, sourceSlot, picking, onPlace }: {
  origin: FlowerPosition; live?: FlowerPosition; slots: (FlowerSlot | null)[];
  reporter: { id: number; server: string }; profile: string | null | undefined; sourceSlot?: number;
  picking?: number; onPlace?: (slot: number, position: FlowerPosition) => void;
}) {
  const t = useCopy(trainingFlowerCopy);
  const locale = useLocale();
  const [center, setCenter] = useState<Point>(origin);
  const [width, setWidth] = useState(() => Math.min(4_000_000, Math.max(100, ...slots.flatMap((slot) => {
    const p = slot?.position;
    return p && inMapArea(origin, p) ? [3 * Math.max(Math.abs(p.x - origin.x), Math.abs(p.y - origin.y))] : [];
  }))));
  const [preview, setPreview] = useState<{ slot: number; position: FlowerPosition }>();
  const svg = useRef<SVGSVGElement>(null);
  const pointer = useRef<{
    id: number; start: Point; screen: Point; center: Point; factor: number;
    slot: number | undefined; picking: number | undefined;
    project: NonNullable<ReturnType<typeof screenToSvg>>; moved: boolean;
  } | null>(null);
  const factor = size[0] / width;
  const dot = size[0] / 65;
  const projectX = (x: number) => size[0] / 2 + (x - center.x) * factor;
  const projectY = (y: number) => size[1] / 2 - (y - center.y) * factor;
  const outdoor = outdoorRegion(origin.x, origin.y) === origin.region;
  const source = sourceSlot !== undefined && profile != null
    ? { kind: "flower" as const, slot: sourceSlot, profile } : undefined;
  const terrainPosition = source ? origin : live;
  const terrain = outdoor && terrainPosition && outdoorRegion(terrainPosition.x, terrainPosition.y) === terrainPosition.region
    ? terrainPosition : undefined;
  const zoom = (scale: number) => {
    if (!pointer.current) setWidth((previous) => Math.max(12, Math.min(4_000_000, previous * scale)));
  };

  useEffect(() => {
    const plot = svg.current;
    if (!plot) return;
    const wheel = (event: WheelEvent) => {
      event.preventDefault();
      if (pointer.current) return;
      setWidth((previous) => Math.max(12, Math.min(4_000_000, previous * (event.deltaY < 0 ? 0.8 : 1.25))));
    };
    plot.addEventListener("wheel", wheel, { passive: false });
    return () => plot.removeEventListener("wheel", wheel);
  }, []);

  function start(event: PointerEvent<SVGSVGElement>) {
    if (event.button !== 0 || pointer.current) return;
    const project = screenToSvg(event.currentTarget);
    if (!project) return;
    const target = event.target as Element;
    const marker = target.closest("[data-slot]")?.getAttribute("data-slot");
    const slot = marker == null ? undefined : Number(marker);
    pointer.current = { id: event.pointerId, start: project(event.clientX, event.clientY),
      screen: { x: event.clientX, y: event.clientY }, center, factor, project, picking,
      slot: onPlace && (picking === undefined || picking === slot) ? slot : undefined, moved: false };
    event.currentTarget.setPointerCapture(event.pointerId);
  }

  function local(point: Point, center: Point, factor: number) {
    const x = center.x + (point.x - size[0] / 2) / factor;
    const y = center.y - (point.y - size[1] / 2) / factor;
    return flowerSpotAt(origin, Number(x.toFixed(2)), Number(y.toFixed(2)));
  }

  function matches(point: FlowerPosition) {
    return outdoor ? outdoorRegion(point.x, point.y) === point.region : point.region === origin.region;
  }

  function move(event: PointerEvent<SVGSVGElement>) {
    const active = pointer.current;
    if (active?.id !== event.pointerId) return;
    active.moved ||= Math.hypot(event.clientX - active.screen.x, event.clientY - active.screen.y) >= 4;
    if (!active.moved) return;
    const point = active.project(event.clientX, event.clientY);
    if (active.slot !== undefined) {
      const position = local(point, active.center, active.factor);
      setPreview(position ? { slot: active.slot, position } : undefined);
    } else {
      setCenter(panOffset(active.center, point.x - active.start.x, point.y - active.start.y, active.factor));
    }
  }

  function finish(event: PointerEvent<SVGSVGElement>) {
    const active = pointer.current;
    if (active?.id !== event.pointerId) return;
    const slot = active.moved ? active.slot : active.picking === picking ? picking : undefined;
    if (slot !== undefined) {
      const position = local(active.project(event.clientX, event.clientY), active.center, active.factor);
      if (position) onPlace?.(slot, position);
    }
    resetPointer();
  }

  function resetPointer() {
    pointer.current = null;
    setPreview(undefined);
  }

  return <div className="stack">
    <div className="actions" aria-label={t("mapControls")} role="group">
      <span>{t("regionId", { id: String(origin.region) })}</span>
      <Button type="button" variant="outline" onClick={() => zoom(0.8)}>{t("zoomIn")}</Button>
      <Button type="button" variant="outline" onClick={() => zoom(1.25)}>{t("zoomOut")}</Button>
      <Button type="button" variant="outline" onClick={() => { if (!pointer.current) setCenter(origin); }}>{t("center")}</Button>
    </div>
    {origin.region >= 0x8000 && <p>{t("caveCoordinates")}</p>}
    <div className="map-canvas flower-position-plot">
      <svg ref={svg} viewBox={`0 0 ${size[0]} ${size[1]}`}
        role="img" aria-label={t("mapRegion", { id: String(origin.region) })}
        className={picking !== undefined ? "map-picking-destination" : "map-interactive"}
        onPointerDown={start} onPointerMove={move} onPointerUp={finish}
        onPointerCancel={(event) => { if (pointer.current?.id === event.pointerId) resetPointer(); }}
        onLostPointerCapture={(event) => { if (pointer.current?.id === event.pointerId) resetPointer(); }}>
        <rect width={size[0]} height={size[1]} fill="var(--map-background)" />
        {terrain && <MapTerrain focus={{ id: reporter.id, server: reporter.server, ...terrain }} source={source}
          centerX={center.x} centerY={center.y} factor={factor} projectX={projectX} projectY={projectY} size={size} />}
        <path className="training-map-grid" aria-hidden="true"
          d={`M 0 ${projectY(origin.y)} H ${size[0]} M ${projectX(origin.x)} 0 V ${size[1]}`} />
        {live && matches(live) && <circle cx={projectX(live.x)} cy={projectY(live.y)} r={dot / 1.5} fill="var(--gold)">
          <title>{t("livePosition")}</title>
        </circle>}
        {slots.map((slot, index) => {
          const p = preview?.slot === index ? preview.position : slot?.position;
          if (!p || !matches(p)) return null;
          const x = projectX(p.x);
          const y = projectY(p.y);
          return <g key={index} data-slot={index} opacity={slot?.enabled ? 1 : 0.55}>
            <title>{t("slot", { number: (index + 1).toLocaleString(locale) })}</title>
            <circle cx={x} cy={y} r={dot} fill="var(--lilac)" />
            <text x={x} y={y} fontSize={dot * 1.25} textAnchor="middle" dominantBaseline="central"
              fill="var(--map-background)">{(index + 1).toLocaleString(locale)}</text>
          </g>;
        })}
      </svg>
    </div>
  </div>;
}
