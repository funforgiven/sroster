import { useEffect, useRef, useState, type PointerEvent } from "react";
import { Button } from "./components/ui/button";
import { useCopy, useLocale } from "./lib/locale";
import { trainingFlowerCopy } from "./lib/training-flower-copy";
import { screenToSvg } from "./lib/map-coordinates";
import type { FlowerPosition, FlowerSlot } from "./profile-settings";

type Point = { x: number; y: number };
const limits = 1_000_000;

export function FlowerMap({ origin, live, slots, picking, onPlace }: {
  origin: FlowerPosition; live?: FlowerPosition; slots: (FlowerSlot | null)[];
  picking?: number; onPlace?: (slot: number, position: FlowerPosition) => void;
}) {
  const t = useCopy(trainingFlowerCopy);
  const locale = useLocale();
  const [center, setCenter] = useState<Point>(origin);
  const [width, setWidth] = useState(() => Math.min(4_000_000, Math.max(100, ...slots.flatMap((slot) => {
    const p = slot?.position;
    return p?.region === origin.region ? [3 * Math.max(Math.abs(p.x - origin.x), Math.abs(p.y - origin.y))] : [];
  }))));
  const [preview, setPreview] = useState<{ slot: number; position: FlowerPosition }>();
  const svg = useRef<SVGSVGElement>(null);
  const pointer = useRef<{
    id: number; start: Point; screen: Point; center: Point; slot: number | undefined;
    project: NonNullable<ReturnType<typeof screenToSvg>>; moved: boolean;
  } | null>(null);
  const height = width * 0.6;
  const dot = width / 65;
  const zoom = (factor: number) => setWidth((previous) => Math.max(12, Math.min(4_000_000, previous * factor)));

  useEffect(() => {
    const plot = svg.current;
    if (!plot) return;
    const wheel = (event: WheelEvent) => {
      event.preventDefault();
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
    const slot = target.closest("[data-slot]")?.getAttribute("data-slot");
    pointer.current = { id: event.pointerId, start: project(event.clientX, event.clientY),
      screen: { x: event.clientX, y: event.clientY }, center, project,
      slot: onPlace && slot != null ? Number(slot) : undefined, moved: false };
    event.currentTarget.setPointerCapture(event.pointerId);
  }

  function local(point: Point): FlowerPosition {
    const bounded = (value: number) => Number(Math.min(limits, Math.max(-limits, value)).toFixed(2));
    return { region: origin.region, x: bounded(point.x), y: bounded(-point.y) };
  }

  function move(event: PointerEvent<SVGSVGElement>) {
    const active = pointer.current;
    if (active?.id !== event.pointerId) return;
    active.moved ||= Math.hypot(event.clientX - active.screen.x, event.clientY - active.screen.y) >= 4;
    if (!active.moved) return;
    const point = active.project(event.clientX, event.clientY);
    if (active.slot !== undefined) setPreview({ slot: active.slot, position: local(point) });
    else setCenter({ x: active.center.x + active.start.x - point.x, y: active.center.y + point.y - active.start.y });
  }

  function finish(event: PointerEvent<SVGSVGElement>) {
    const active = pointer.current;
    if (active?.id !== event.pointerId) return;
    const slot = active.moved ? active.slot : picking;
    if (slot !== undefined) onPlace?.(slot, local(active.project(event.clientX, event.clientY)));
    pointer.current = null;
    setPreview(undefined);
  }

  return <div className="stack">
    <div className="actions" aria-label={t("mapControls")} role="group">
      <span>{t("regionId", { id: String(origin.region) })}</span>
      <Button type="button" variant="outline" onClick={() => zoom(0.8)}>{t("zoomIn")}</Button>
      <Button type="button" variant="outline" onClick={() => zoom(1.25)}>{t("zoomOut")}</Button>
      <Button type="button" variant="outline" onClick={() => setCenter(origin)}>{t("center")}</Button>
    </div>
    <div className="map-canvas flower-position-plot">
      <svg ref={svg} viewBox={`${center.x - width / 2} ${-center.y - height / 2} ${width} ${height}`}
        role="img" aria-label={t("mapRegion", { id: String(origin.region) })}
        className={picking !== undefined ? "map-picking-destination" : "map-interactive"}
        onPointerDown={start} onPointerMove={move} onPointerUp={finish}
        onLostPointerCapture={() => { pointer.current = null; setPreview(undefined); }}>
        <rect x={center.x - width / 2} y={-center.y - height / 2} width={width} height={height} fill="var(--map-background)" />
        {live?.region === origin.region && <circle cx={live.x} cy={-live.y} r={dot / 1.5} fill="var(--gold)">
          <title>{t("livePosition")}</title>
        </circle>}
        {slots.map((slot, index) => {
          const p = preview?.slot === index ? preview.position : slot?.position;
          if (p?.region !== origin.region) return null;
          return <g key={index} data-slot={index} opacity={slot?.enabled ? 1 : 0.55}>
            <title>{t("slot", { number: (index + 1).toLocaleString(locale) })}</title>
            <circle cx={p.x} cy={-p.y} r={dot} fill="var(--lilac)" />
            <text x={p.x} y={-p.y} fontSize={dot * 1.25} textAnchor="middle" dominantBaseline="central"
              fill="var(--map-background)">{(index + 1).toLocaleString(locale)}</text>
          </g>;
        })}
      </svg>
    </div>
  </div>;
}
