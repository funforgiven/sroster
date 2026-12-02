import type { FareSource } from "./route-library";

export type Waypoint = { line: number; x: number; y: number; z: number; region?: number };

export type TeleportStep = {
  line: number;
  source: string;
  destination: string;
  fare: { gold: number; source_name?: string; destination_name?: string } | null;
  walk_on_trigger?: Waypoint;
  walk_on_arrival?: Waypoint;
};

export type RoutePreview = {
  legs: Waypoint[][];
  distance: number;
  estimated_seconds: number;
  wait_ms: number;
  teleports: number;
  teleport_steps?: TeleportStep[];
  estimated_gold?: number | null;
  fare_estimate?: { at: number; source: FareSource };
  skipped_lines: number[];
  training?: { x: number; y: number; radius: number | null };
  preview_only?: boolean;
  terrain_source?: { request: string; expires_at: number };
};
