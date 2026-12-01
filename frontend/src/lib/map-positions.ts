import { useContext, useEffect, useMemo, useRef, useState } from "react";
import { LiveMeasurementsContext, type LivePosition } from "./live-measurements.ts";
import { itineraryArea } from "./map-coordinates.ts";

export type { LivePosition } from "./live-measurements.ts";

type Positions = ReadonlyMap<number, LivePosition>;
const empty: Positions = new Map();
const transitionMs = 240;

export function interpolatePosition(from: LivePosition | undefined, to: LivePosition, progress: number): LivePosition {
  if (from?.motion !== to.motion || itineraryArea(from.region) !== itineraryArea(to.region)
    || Math.hypot(to.x - from.x, to.y - from.y) > 32 || progress >= 1) return to;
  return {
    ...to,
    x: from.x + (to.x - from.x) * progress,
    y: from.y + (to.y - from.y) * progress,
  };
}

export function useMapPositions(server: string, scope: string | null, enabled: boolean) {
  const frames = useContext(LiveMeasurementsContext);
  const key = enabled && scope ? JSON.stringify([server, scope]) : null;
  const targets = useMemo<Positions>(() => {
    if (!key) return empty;
    const positions = new Map<number, LivePosition>();
    for (const [id, frame] of frames) {
      if (frame.position) positions.set(id, frame.position);
    }
    return positions;
  }, [key, frames]);
  const rendered = useRef<{ key: string | null; positions: Positions }>({ key: null, positions: empty });
  const [display, setDisplay] = useState(rendered.current);

  useEffect(() => {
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
    if (!moving || window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
      draw(targets);
      return;
    }
    const began = performance.now();
    let handle = requestAnimationFrame(function animate(now) {
      const progress = Math.min(1, (now - began) / transitionMs);
      if (progress >= 1) {
        draw(targets);
        return;
      }
      draw(new Map([...targets].map(([id, to]) => [id, interpolatePosition(start.get(id), to, progress)])));
      handle = requestAnimationFrame(animate);
    });
    return () => cancelAnimationFrame(handle);
  }, [key, targets]);

  const animation = display.key === key ? display.positions : empty;
  return {
    targets,
    party: (id: number) => key ? frames.get(id)?.party : undefined,
    visual(id: number) {
      const target = targets.get(id);
      const point = animation.get(id);
      return point && point.motion === target?.motion && itineraryArea(point.region) === itineraryArea(target.region)
        ? point : target;
    },
  };
}
