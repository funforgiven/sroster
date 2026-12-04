import { useContext, useEffect, useMemo, useRef, useState } from "react";
import { LiveMeasurementsContext, matchingLiveMapFrame, type LiveFrame, type LivePosition } from "./live-measurements.ts";
import { itineraryArea } from "./map-coordinates.ts";

export type { LivePosition } from "./live-measurements.ts";

type MapPosition = Omit<LivePosition, "z"> & { z?: number };
type ReportedPosition = Pick<MapPosition, "region" | "x" | "y"> & {
  id: number;
  server: string;
  online: boolean;
  reported_at?: number;
  previous_snapshot_at?: number;
  position_motion?: string;
  z?: unknown;
};
type Positions = ReadonlyMap<number, MapPosition>;
const empty: Positions = new Map();
const transitionMs = 240;

export function suppressedActorNames(members: readonly { id: number; name: string }[],
  plotted: readonly { name: string }[], hidden: readonly number[]) {
  const names = new Set(plotted.map(({ name }) => name.toLowerCase()));
  for (const member of members) {
    if (hidden.includes(member.id)) names.add(member.name.toLowerCase());
  }
  return names;
}

export function distinctMapActors<T extends { name: string }>(markers: readonly T[], suppressed: ReadonlySet<string>): T[] {
  const seen = new Set(suppressed);
  return markers.filter(({ name }) => {
    const key = name.toLowerCase();
    if (seen.has(key)) return false;
    seen.add(key);
    return true;
  });
}

function canAnimate(from: MapPosition | undefined, to: MapPosition): from is MapPosition {
  return !!from && matchingMapMotion(from.motion, to.motion)
    && itineraryArea(from.region) === itineraryArea(to.region)
    && Math.hypot(to.x - from.x, to.y - from.y) <= 32;
}

export function matchingMapMotion(observation: string | undefined, current: string | undefined) {
  return !observation || !current || observation === current;
}

export function interpolatePosition(from: MapPosition | undefined, to: MapPosition, progress: number): MapPosition {
  if (!canAnimate(from, to) || progress >= 1) return to;
  return {
    ...to,
    x: from.x + (to.x - from.x) * progress,
    y: from.y + (to.y - from.y) * progress,
  };
}

export function mapPositionForReport(report: ReportedPosition, frame?: LiveFrame): MapPosition {
  return matchingLiveMapFrame(report, frame)?.position ?? {
    region: report.region,
    x: report.x,
    y: report.y,
    z: typeof report.z === "number" ? report.z : undefined,
    motion: report.position_motion ?? "",
  };
}

function samePositions(previous: Positions, next: Positions) {
  return previous.size === next.size && [...next].every(([id, to]) => {
    const from = previous.get(id);
    return from?.motion === to.motion && from.region === to.region
      && from.x === to.x && from.y === to.y && from.z === to.z;
  });
}

export function useMapPositions(server: string, scope: string | null, enabled: boolean, reports: readonly ReportedPosition[], animate = true) {
  const frames = useContext(LiveMeasurementsContext);
  const key = enabled && scope ? JSON.stringify([server, scope]) : null;
  const targets = useMemo<Positions>(() => {
    if (!key) return empty;
    const positions = new Map<number, MapPosition>();
    for (const report of reports) {
      if (report.online && report.server === server) {
        positions.set(report.id, mapPositionForReport(report, frames.get(report.id)));
      }
    }
    return positions;
  }, [key, frames, reports, server]);
  const rendered = useRef<{ key: string | null; positions: Positions }>({ key: null, positions: empty });
  const requested = useRef(rendered.current);
  const handle = useRef<number | undefined>(undefined);
  const [display, setDisplay] = useState(rendered.current);

  useEffect(() => () => {
    if (handle.current !== undefined) cancelAnimationFrame(handle.current);
    requested.current = { key: null, positions: empty };
  }, []);

  useEffect(() => {
    if (requested.current.key === key && samePositions(requested.current.positions, targets)
      && (animate || handle.current === undefined)) return;
    if (handle.current !== undefined) cancelAnimationFrame(handle.current);
    requested.current = { key, positions: targets };
    const prior = rendered.current.key === key ? rendered.current.positions : empty;
    function draw(positions: Positions) {
      rendered.current = { key, positions };
      setDisplay(rendered.current);
    }
    const start = new Map([...targets].map(([id, to]) => [id, interpolatePosition(prior.get(id), to, 0)]));
    const moving = [...targets].some(([id, to]) => {
      const from = start.get(id);
      return from?.x !== to.x || from.y !== to.y;
    });
    if (!moving || !animate || window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
      handle.current = undefined;
      draw(targets);
      return;
    }
    const began = performance.now();
    handle.current = requestAnimationFrame(function animate(now) {
      const progress = Math.min(1, (now - began) / transitionMs);
      if (progress >= 1) {
        draw(targets);
        handle.current = undefined;
        return;
      }
      draw(new Map([...targets].map(([id, to]) => [id, interpolatePosition(start.get(id), to, progress)])));
      handle.current = requestAnimationFrame(animate);
    });
  }, [animate, key, targets]);

  const animation = display.key === key ? display.positions : empty;
  return {
    targets,
    frame(id: number) {
      const report = key ? reports.find((candidate) => candidate.id === id && candidate.server === server) : undefined;
      return report ? matchingLiveMapFrame(report, frames.get(id)) : undefined;
    },
    visual(id: number) {
      const target = targets.get(id);
      const point = animation.get(id);
      return target && canAnimate(point, target) ? point : target;
    },
  };
}
