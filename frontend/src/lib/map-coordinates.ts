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

export type RegionPosition = { region: number; x: number; y: number };

// World coordinates use the same phBot section grid as the script parser.
export function outdoorRegion(x: number, y: number): number | null {
  const column = Math.floor(x / 192) + 135;
  const row = Math.floor(y / 192) + 92;
  if (!Number.isFinite(column) || !Number.isFinite(row) || column < 0 || column > 255 || row < 0 || row > 127) {
    return null;
  }
  return ((row << 8) | column) || null;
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

export function routeTerrainAnchor(legs: readonly (readonly RoutePoint[])[], area: number) {
  for (const [leg, [point]] of legs.entries()) {
    if (!point || routePointArea(point) !== area || !Number.isFinite(point.z)) continue;
    const region = point.region ?? outdoorRegion(point.x, point.y);
    if (region !== null && (point.region === undefined || point.region >= 0x8000)) {
      return { leg, position: { ...point, region } };
    }
  }
  return null;
}
