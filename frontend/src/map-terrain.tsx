import { useQuery } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { api } from "./lib/api";
import { outdoorRegion } from "./lib/map-coordinates";

type TerrainFocus = { id: number; server: string; region: number; x: number; y: number; z?: unknown };
type RouteTerrain = { request: string; expires_at: number; leg: number; waypoint: number };
type Bounds = { left: number; bottom: number; right: number; top: number };
type Tile = { id: string; bounds: Bounds };
type Terrain = {
  server: string;
  region: number | null;
  outdoor: boolean;
  z: number | null;
  tiles: Tile[];
  truncated: boolean;
};

const worldLimit = 1_000_000;
const grid = 192;

function viewportBounds(x: number, y: number, factor: number): Bounds {
  return {
    left: Math.max(-worldLimit, Math.floor((x - 400 / factor) / grid) * grid),
    bottom: Math.max(-worldLimit, Math.floor((y - 200 / factor) / grid) * grid),
    right: Math.min(worldLimit, Math.ceil((x + 400 / factor) / grid) * grid),
    top: Math.min(worldLimit, Math.ceil((y + 200 / factor) / grid) * grid),
  };
}

export function MapTerrain({ focus, route, centerX, centerY, factor, projectX, projectY }: {
  focus: TerrainFocus;
  route?: RouteTerrain;
  centerX: number;
  centerY: number;
  factor: number;
  projectX: (worldX: number) => number;
  projectY: (worldY: number) => number;
}) {
  const outdoor = outdoorRegion(focus.x, focus.y) === focus.region;
  const z = !outdoor && typeof focus.z === "number" ? focus.z : null;
  const bounds = viewportBounds(centerX, centerY, factor);
  const query = new URLSearchParams({
    left: String(bounds.left), bottom: String(bounds.bottom),
    right: String(bounds.right), top: String(bounds.top),
  });
  const path = route
    ? `/api/characters/${focus.id}/routes/calculations/${encodeURIComponent(route.request)}/terrain/${route.leg}/${route.waypoint}`
    : `/api/characters/${focus.id}/map/terrain`;
  const expires = route?.expires_at;
  const [expired, setExpired] = useState<number>();
  useEffect(() => {
    if (expires === undefined) return;
    const timer = window.setTimeout(() => setExpired(expires), Math.max(0, expires * 1000 - Date.now()));
    return () => window.clearTimeout(timer);
  }, [expires]);
  const usable = expires === undefined || expires !== expired && Date.now() < expires * 1000;
  const result = useQuery({
    queryKey: ["map-terrain", focus.id, path, focus.server, focus.region, outdoor, z, bounds],
    queryFn: ({ signal }) => api<Terrain>(`${path}?${query}`, { signal }),
    enabled: usable && bounds.left < bounds.right && bounds.bottom < bounds.top,
    meta: { characterAccess: true },
    staleTime: 5 * 60_000,
    gcTime: 60_000,
    retry: false,
  });
  const terrain = result.data;
  if (!usable || result.isError || terrain?.server !== focus.server
    || terrain.region !== focus.region || terrain.outdoor !== outdoor || terrain.z !== z) {
    return null;
  }
  return (
    <g aria-hidden="true" pointerEvents="none" opacity={0.85}>
      {terrain.tiles.map(({ id, bounds }) => (
        <image key={id}
          href={`${path}/${encodeURIComponent(id)}`}
          x={projectX(bounds.left)}
          y={projectY(bounds.top)}
          width={(bounds.right - bounds.left) * factor}
          height={(bounds.top - bounds.bottom) * factor}
          preserveAspectRatio="none"
        />
      ))}
    </g>
  );
}
