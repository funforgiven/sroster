export function screenToSvg(svg: SVGSVGElement) {
  const matrix = svg.getScreenCTM()?.inverse();
  if (!matrix) return null;
  return (clientX: number, clientY: number) => {
    const point = svg.createSVGPoint();
    point.x = clientX;
    point.y = clientY;
    return point.matrixTransform(matrix);
  };
}

export function panOffset(
  startOffset: { x: number; y: number },
  deltaSvgX: number,
  deltaSvgY: number,
  factor: number,
) {
  return {
    x: startOffset.x - deltaSvgX / factor,
    y: startOffset.y + deltaSvgY / factor,
  };
}

export function wheelDeltaY(deltaY: number, deltaMode = 0) {
  if (deltaMode === 1) return deltaY * 32;
  if (deltaMode === 2) return deltaY * 240;
  return deltaY;
}

export function wheelZoom(
  state: { scale: number; offset: { x: number; y: number } },
  deltaY: number,
  cursorSvg: { x: number; y: number },
  viewportCenter: { x: number; y: number },
  baseFactor: number,
  limits: { min: number; max: number },
) {
  if (!Number.isFinite(deltaY) || deltaY === 0 || baseFactor <= 0) return state;
  const step = Math.max(0.5, Math.min(2, Math.exp(-deltaY * 0.0018)));
  const scale = Math.max(limits.min, Math.min(limits.max, state.scale * step));
  if (scale === state.scale) return state;
  const invDelta = 1 / (baseFactor * state.scale) - 1 / (baseFactor * scale);
  return {
    scale,
    offset: {
      x: state.offset.x + (cursorSvg.x - viewportCenter.x) * invDelta,
      y: state.offset.y + (viewportCenter.y - cursorSvg.y) * invDelta,
    },
  };
}

export type RegionPosition = { region: number; x: number; y: number };

export function savedAreaGeometryKey(geometry: {
  geometry_revision?: string;
  center: (RegionPosition & { z?: number | null }) | null;
  radius: number | null;
  pick_radius: number | null;
}): string {
  if (geometry.geometry_revision) return geometry.geometry_revision;
  const { center, radius, pick_radius } = geometry;
  return JSON.stringify([center?.region, center?.x, center?.y, center?.z, radius, pick_radius]);
}

type TerrainSpace = { server: string; region: number | null; outdoor: boolean; z: number | null };

export function heightInRange(height: unknown, range?: readonly [number, number] | null): boolean {
  return typeof height === "number" && !!range && range[0] <= height && height < range[1];
}

type StandingFloor = {
  bounds: [number, number] | null;
  overlaps: [number, number][];
  reusable_heights: [number, number] | null;
};

export type CaveMapScope = { server: string; region: number; floor: StandingFloor | null };

export function currentMapFloor(
  scope: CaveMapScope | undefined,
  focus: { server: string; region: number; z?: unknown },
): StandingFloor | null | undefined {
  if (focus.region < 0x8000) return null;
  if (scope?.server !== focus.server || scope.region !== focus.region) return;
  return scope.floor === null || heightInRange(focus.z, scope.floor.reusable_heights) ? scope.floor : undefined;
}

export function onMapFloor(floor: ReturnType<typeof currentMapFloor>, height: unknown): boolean {
  return floor === null || !!floor && heightInRange(height, floor.bounds)
    && !floor.overlaps.some((range) => heightInRange(height, range));
}

export function terrainMatches(
  terrain: (TerrainSpace & { reusable_heights?: readonly [number, number] }) | undefined,
  focus: TerrainSpace,
) {
  if (!terrain || terrain.server !== focus.server || terrain.outdoor !== focus.outdoor) return false;
  if (focus.outdoor) return true;
  if (terrain.region !== focus.region) return false;
  if (terrain.z === focus.z) return true;
  return heightInRange(focus.z, terrain.reusable_heights);
}

// World coordinates use the same phBot section grid as the script parser.
export function outdoorRegion(x: number, y: number): number | null {
  const column = Math.floor(x / 192) + 135;
  const row = Math.floor(y / 192) + 92;
  if (!Number.isFinite(column) || !Number.isFinite(row) || column < 0 || column > 255 || row < 0 || row > 127) {
    return null;
  }
  return ((row << 8) | column) || null;
}

export function flowerSpotAt(origin: RegionPosition, x: number, y: number): RegionPosition | undefined {
  if (!Number.isFinite(x) || !Number.isFinite(y) || Math.abs(x) > 1_000_000 || Math.abs(y) > 1_000_000) return;
  const region = outdoorRegion(origin.x, origin.y) === origin.region ? outdoorRegion(x, y) : origin.region;
  if (region !== null) return { region, x, y };
}

export function inMapArea(focus: RegionPosition, point: RegionPosition): boolean {
  if (focus.region === point.region) return true;
  return outdoorRegion(focus.x, focus.y) === focus.region
    && outdoorRegion(point.x, point.y) === point.region
    && Math.abs((focus.region & 255) - (point.region & 255)) <= 1
    && Math.abs((focus.region >> 8) - (point.region >> 8)) <= 1;
}

export function walkingDestinationRegion(origin: RegionPosition, x: number, y: number, worldWalking: boolean): number | null {
  if (worldWalking && outdoorRegion(origin.x, origin.y) === origin.region) return outdoorRegion(x, y);
  return origin.region;
}

export function itineraryRegion(focusRegion: number, x: number, y: number): number | null {
  if (![x, y].every((value) => Number.isFinite(value) && Math.abs(value) <= 1_000_000)) return null;
  return focusRegion >= 0x8000 ? focusRegion : outdoorRegion(x, y);
}

export function itineraryArea(focusRegion: number, chosenArea?: number): number {
  return chosenArea ?? (focusRegion >= 0x8000 ? focusRegion : 0);
}

export function routePointArea(point: { region?: number; x: number; y: number }): number | null {
  if (!Number.isFinite(point.x) || !Number.isFinite(point.y)) return null;
  if (point.region !== undefined && point.region >= 0x8000) {
    return Number.isInteger(point.region) && point.region <= 0xffff ? point.region : null;
  }
  const region = outdoorRegion(point.x, point.y);
  return region !== null && (point.region === undefined || point.region === region) ? 0 : null;
}

type RoutePoint = { region?: number; x: number; y: number; z: number };

type RouteWaypoint = RoutePoint & { line: number };

export function routeArrivalLeg(legs: readonly (readonly RouteWaypoint[])[], arrival: RouteWaypoint) {
  const index = legs.findIndex(([start]) => start?.line === arrival.line && start.region === arrival.region
    && start.x === arrival.x && start.y === arrival.y && start.z === arrival.z);
  return index === -1 ? null : index;
}

export function routeTerrainAnchor(legs: readonly (readonly RoutePoint[])[], area: number, chosenLeg?: number) {
  const fitsArea = (point: RoutePoint | undefined) => point !== undefined && routePointArea(point) === area
    && Number.isFinite(point.z) && (point.region === undefined || point.region >= 0x8000);
  const leg = chosenLeg ?? legs.findIndex(([point]) => fitsArea(point));
  const point = legs[leg]?.[0];
  if (!point || !fitsArea(point)) return null;
  const region = point.region ?? outdoorRegion(point.x, point.y);
  return region === null ? null : { leg, position: { ...point, region } };
}

export function routeLegOnFloor<T extends RoutePoint>(leg: T[], floor: StandingFloor | undefined | null): T[][] {
  if (!floor) return [leg];
  const segments: T[][] = [];
  let segment: T[] | undefined;
  for (const point of leg) {
    if (!onMapFloor(floor, point.z)) {
      segment = undefined;
      continue;
    }
    if (!segment) {
      segment = [];
      segments.push(segment);
    }
    segment.push(point);
  }
  return segments;
}
