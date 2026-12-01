import { useQuery } from "@tanstack/react-query";
import { api } from "./lib/api";
import { outdoorRegion } from "./lib/map-coordinates";

type TerrainFocus = { id: number; server: string; region: number; x: number; y: number; z?: unknown };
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

export function MapTerrain({ focus, centerX, centerY, factor, projectX, projectY }: {
  focus: TerrainFocus;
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
  const path = `/api/characters/${focus.id}/map/terrain`;
  const result = useQuery({
    queryKey: ["map-terrain", focus.id, focus.server, focus.region, outdoor, z, bounds],
    queryFn: ({ signal }) => api<Terrain>(`${path}?${query}`, { signal }),
    enabled: bounds.left < bounds.right && bounds.bottom < bounds.top,
    meta: { characterAccess: true },
    staleTime: 5 * 60_000,
    gcTime: 60_000,
    retry: false,
  });
  const terrain = result.data;
  if (terrain?.server !== focus.server || terrain.region !== focus.region || terrain.outdoor !== outdoor || terrain.z !== z) {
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
