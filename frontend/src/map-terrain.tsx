import { useQuery } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { readableQueryData, api } from "./lib/api";
import { outdoorRegion, terrainMatches } from "./lib/map-coordinates";

type TerrainFocus = { id: number; server: string; region: number; x: number; y: number; z?: unknown };
type TrainingTerrain = { kind: "training"; profile: string; area: string; geometryRevision?: string };
type FlowerTerrain = { kind: "flower"; profile: string; slot: number };
type RouteTerrain = { kind: "route"; request: string; expires_at: number; leg: number; waypoint: number };
export type MonsterTerrain = {
  kind: "monster";
  source: "sightings" | "spawns";
  level: number;
  model: number;
  location: string;
  seenAt?: number;
};
export type MapTerrainSource = RouteTerrain | TrainingTerrain | FlowerTerrain | MonsterTerrain;
type Bounds = { left: number; bottom: number; right: number; top: number };
type Tile = { id: string; bounds: Bounds };
type Terrain = {
  server: string;
  region: number | null;
  outdoor: boolean;
  z: number | null;
  reusable_heights?: [number, number];
  tiles: Tile[];
  truncated: boolean;
  pending?: boolean;
};

const worldLimit = 1_000_000;
const grid = 192;
const discoveryInterval = 3000;
const discoveryWindow = 30 * discoveryInterval;

function viewportBounds(x: number, y: number, factor: number, width: number, height: number): Bounds {
  const dx = width / (2 * factor);
  const dy = height / (2 * factor);
  return {
    left: Math.max(-worldLimit, Math.floor((x - dx) / grid) * grid),
    bottom: Math.max(-worldLimit, Math.floor((y - dy) / grid) * grid),
    right: Math.min(worldLimit, Math.ceil((x + dx) / grid) * grid),
    top: Math.min(worldLimit, Math.ceil((y + dy) / grid) * grid),
  };
}

export function MapTerrain({ focus, source, centerX, centerY, factor, projectX, projectY, size = [800, 400] }: {
  focus: TerrainFocus;
  source?: MapTerrainSource;
  centerX: number;
  centerY: number;
  factor: number;
  projectX: (worldX: number) => number;
  projectY: (worldY: number) => number;
  size?: readonly [width: number, height: number];
}) {
  const outdoor = outdoorRegion(focus.x, focus.y) === focus.region;
  const z = !outdoor && typeof focus.z === "number" ? focus.z : null;
  const bounds = viewportBounds(centerX, centerY, factor, ...size);
  const training = source?.kind === "training" ? source : undefined;
  const flower = source?.kind === "flower" ? source : undefined;
  const monster = source?.kind === "monster" ? source : undefined;
  const route = source?.kind === "route" ? source : undefined;
  const characterPath = `/api/characters/${focus.id}`;
  const path = route ? `${characterPath}/routes/calculations/${encodeURIComponent(route.request)}/terrain/${route.leg}/${route.waypoint}`
    : training ? `${characterPath}/training/area-map/terrain`
      : flower ? `${characterPath}/training/flowers/${flower.slot}/terrain`
        : monster ? `${characterPath}/training/monster-areas/terrain` : `${characterPath}/map/terrain`;
  const query = training ? new URLSearchParams({ profile: training.profile, area: training.area })
    : flower ? new URLSearchParams({ profile: flower.profile }) : monster ? new URLSearchParams({
      source: monster.source, level: String(monster.level), model: String(monster.model), location: monster.location,
    }) : new URLSearchParams();
  if (training?.geometryRevision) query.set("geometry_revision", training.geometryRevision);
  if (monster?.seenAt !== undefined) query.set("seen_at", String(monster.seenAt));
  const selection = query.toString();
  for (const [key, value] of Object.entries(bounds)) query.set(key, String(value));
  const expires = route?.expires_at;
  const [expired, setExpired] = useState<number>();
  useEffect(() => {
    if (expires === undefined) return;
    const timer = window.setTimeout(() => setExpired(expires), Math.max(0, expires * 1000 - Date.now()));
    return () => window.clearTimeout(timer);
  }, [expires]);
  const usable = expires === undefined || expires !== expired && Date.now() < expires * 1000;
  const space = { server: focus.server, region: focus.region, outdoor, z };
  const liveCave = !source && focus.region >= 0x8000;
  const key = ["map-terrain", focus.id, path, selection] as const;
  const queryKey = [...key, focus.server, focus.region, outdoor, liveCave ? "current-floor" : z, bounds];
  const discoveryKey = liveCave ? JSON.stringify(queryKey) : null;
  const [discovery, setDiscovery] = useState<{ key: string; started: number }>();
  const result = useQuery({
    queryKey,
    queryFn: ({ signal }) => api<Terrain>(`${path}?${query}`, { signal }),
    placeholderData: (previous, request) => previous && key.every((value, index) => request?.queryKey[index] === value)
      && terrainMatches(previous, space) ? previous : undefined,
    enabled: usable && bounds.left < bounds.right && bounds.bottom < bounds.top,
    meta: { characterAccess: true },
    staleTime: 5 * 60_000,
    refetchInterval: ({ state }) => {
      // Height can change on every observation. Refresh only when the
      // receiver's last confirmation can no longer describe the floor.
      if (liveCave && state.data && !terrainMatches(state.data, space)) return 750;
      if (!state.data?.pending) return false;
      if (!liveCave) return state.dataUpdateCount < 30 ? discoveryInterval : false;
      return !discovery || discovery.key !== discoveryKey || Date.now() - discovery.started < discoveryWindow
        ? discoveryInterval : false;
    },
    gcTime: 60_000,
    retry: false,
  });
  const terrain = readableQueryData(result);
  const matches = terrainMatches(terrain, space);
  const pendingDiscovery = usable && matches && terrain?.pending === true;
  useEffect(() => {
    if (!pendingDiscovery || !discoveryKey) {
      setDiscovery(undefined);
      return;
    }
    const started = Date.now();
    setDiscovery((previous) => previous?.key === discoveryKey ? previous : { key: discoveryKey, started });
  }, [discoveryKey, pendingDiscovery]);
  if (!usable || !terrain || !matches) {
    return null;
  }
  return (
    <g aria-hidden="true" pointerEvents="none" opacity={0.85}>
      {terrain.tiles.map(({ id, bounds }) => (
        <image key={id}
          href={`${path}/${encodeURIComponent(id)}${selection ? `?${selection}` : ""}`}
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
