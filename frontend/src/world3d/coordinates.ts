import type { PlacedObject3d, Region3dBundle, WaterBlock3d } from "./types";

export const SECTOR_WORLD_UNITS = 192.0;
export const X_ORIGIN = 135.0;
export const Y_ORIGIN = 92.0;
// phBot world coordinates are 1/10th of native Silkroad internal units (1920 -> 192).
export const NATIVE_TO_WORLD = 0.1;

export interface Vec3 {
  x: number;
  y: number;
  z: number;
}

/** Convert phBot world (x, y, z) relative to an anchor into Three.js right-handed (X, Y_up, -Z) meters. */
export function gameToScene(
  point: { x: number; y: number; z?: number | null },
  anchor: { x: number; y: number; z: number },
): Vec3 {
  return {
    x: point.x - anchor.x,
    y: (typeof point.z === "number" && Number.isFinite(point.z) ? point.z : anchor.z) - anchor.z,
    z: -(point.y - anchor.y),
  };
}

/** Convert Three.js scene (X, Y, Z) back into phBot world (x, y, z) coordinates. */
export function sceneToGame(
  scenePos: Vec3,
  anchor: { x: number; y: number; z: number },
): { x: number; y: number; z: number } {
  return {
    x: Number((anchor.x + scenePos.x).toFixed(2)),
    y: Number((anchor.y - scenePos.z).toFixed(2)),
    z: Number((anchor.z + scenePos.y).toFixed(2)),
  };
}

export function isCaveRegion(region: number): boolean {
  return region >= 0x8000;
}

export function sectorOrigin(region: number): { x: number; y: number } {
  const sx = region & 0xff;
  const sy = (region >> 8) & 0xff;
  return {
    x: (sx - X_ORIGIN) * SECTOR_WORLD_UNITS,
    y: (sy - Y_ORIGIN) * SECTOR_WORLD_UNITS,
  };
}

export function cavePlacementToScene(region: number, position: Vec3, anchor: Vec3): Vec3 {
  // The 128/128 cave convention is also used by phBot route calculation.
  return gameToScene({
    x: ((region & 0xff) - 128) * SECTOR_WORLD_UNITS + position.x * NATIVE_TO_WORLD,
    y: ((region >> 8) - 128) * SECTOR_WORLD_UNITS + position.y * NATIVE_TO_WORLD,
    z: position.z * NATIVE_TO_WORLD,
  }, anchor);
}

export function placedObjectPosition(object: PlacedObject3d, region: number, anchor: Vec3): Vec3 {
  const origin = sectorOrigin(object.region ?? region);
  return gameToScene({
    x: origin.x + object.x * NATIVE_TO_WORLD,
    y: origin.y + object.y * NATIVE_TO_WORLD,
    z: object.z * NATIVE_TO_WORLD,
  }, anchor);
}

export function terrainPlaneAt(bundle: Region3dBundle | null, worldX: number, worldY: number): WaterBlock3d | undefined {
  if (bundle?.area !== "outdoor" || !bundle.water?.length) return undefined;
  const origin = sectorOrigin(bundle.region);
  const blockWidth = SECTOR_WORLD_UNITS / 6;
  const x = Math.floor((worldX - origin.x) / blockWidth);
  const y = Math.floor((worldY - origin.y) / blockWidth);
  if (x < 0 || y < 0 || x >= 6 || y >= 6) return undefined;
  return bundle.water.find((plane) => plane.bx === x && plane.by === y
    && (plane.water_type === 0 || plane.water_type === 1) && Number.isFinite(plane.height));
}

export function neighborRegions(region: number, range: 1 | 2 | 3 | 4 | 5): number[] {
  if (isCaveRegion(region)) return [region];
  const radius = range <= 2 ? 0 : 1;
  const sx = region & 0xff;
  const sy = (region >> 8) & 0xff;
  const out: number[] = [];
  for (let dy = -radius; dy <= radius; dy++) {
    for (let dx = -radius; dx <= radius; dx++) {
      const nx = sx + dx;
      const ny = sy + dy;
      if (nx >= 0 && nx <= 255 && ny >= 0 && ny < 128 && (nx !== 0 || ny !== 0)) {
        out.push((ny << 8) | nx);
      }
    }
  }
  return out;
}

/** Smooth deterministic fallback elevation when native heightmaps have not been loaded yet. */
export function proceduralGroundHeight(worldX: number, worldY: number, baseZ: number): number {
  const hillA = Math.sin(worldX * 0.022) * Math.cos(worldY * 0.021) * 1.65;
  const hillB = Math.sin((worldX + worldY) * 0.055) * 0.45;
  const ridge = Math.cos(worldX * 0.008 - worldY * 0.011) * 1.1;
  return baseZ + hillA + hillB + ridge;
}

/** Bilinear height lookup against a native Silkroad 97x97 region bundle (falls back smoothly outside). */
export function sampleRegionHeight(
  bundle: Region3dBundle | null,
  worldX: number,
  worldY: number,
  fallbackZ: number,
): number {
  if (!bundle || bundle.area !== "outdoor" || !bundle.heights || !bundle.grid_size) {
    return proceduralGroundHeight(worldX, worldY, fallbackZ);
  }
  const grid = bundle.grid_size;
  if (grid < 2 || bundle.heights.length < grid * grid) {
    return proceduralGroundHeight(worldX, worldY, fallbackZ);
  }
  const origin = sectorOrigin(bundle.region);
  const u = (worldX - origin.x) / SECTOR_WORLD_UNITS;
  const v = (worldY - origin.y) / SECTOR_WORLD_UNITS;
  if (u < 0 || u > 1 || v < 0 || v > 1) {
    return proceduralGroundHeight(worldX, worldY, fallbackZ);
  }
  const gx = u * (grid - 1);
  const gy = v * (grid - 1);
  const x0 = Math.min(grid - 2, Math.max(0, Math.floor(gx)));
  const y0 = Math.min(grid - 2, Math.max(0, Math.floor(gy)));
  const fx = gx - x0;
  const fy = gy - y0;
  const h00 = bundle.heights[y0 * grid + x0] * NATIVE_TO_WORLD;
  const h10 = bundle.heights[y0 * grid + x0 + 1] * NATIVE_TO_WORLD;
  const h01 = bundle.heights[(y0 + 1) * grid + x0] * NATIVE_TO_WORLD;
  const h11 = bundle.heights[(y0 + 1) * grid + x0 + 1] * NATIVE_TO_WORLD;
  const h0 = h00 + (h10 - h00) * fx;
  const h1 = h01 + (h11 - h01) * fx;
  return h0 + (h1 - h0) * fy;
}

export function backgroundSightDistance(level: 1 | 2 | 3 | 4 | 5): number {
  const table: Record<1 | 2 | 3 | 4 | 5, number> = {
    1: 95,
    2: 145,
    3: 210,
    4: 300,
    5: 420,
  };
  return table[level];
}

export function characterSightDistance(level: 1 | 2 | 3 | 4 | 5): number {
  const table: Record<1 | 2 | 3 | 4 | 5, number> = {
    1: 35,
    2: 60,
    3: 95,
    4: 140,
    5: 220,
  };
  return table[level];
}

export function clampCameraOrbit(
  pitch: number,
  distance: number,
  bounds = { minPitch: 0.14, maxPitch: 1.38, minDistance: 6, maxDistance: 95 },
): { pitch: number; distance: number } {
  return {
    pitch: Math.max(bounds.minPitch, Math.min(bounds.maxPitch, pitch)),
    distance: Math.max(bounds.minDistance, Math.min(bounds.maxDistance, distance)),
  };
}

export function pixelRatioForQuality(
  quality: "automatic" | "low" | "medium" | "high",
  deviceDpr: number,
): number {
  const dpr = Math.max(1, deviceDpr || 1);
  switch (quality) {
    case "low":
      return Math.min(dpr, 0.85);
    case "medium":
      return Math.min(dpr, 1.25);
    case "high":
      return Math.min(dpr, 2.0);
    case "automatic":
    default:
      return Math.min(dpr, 1.6);
  }
}
