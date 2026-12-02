import { useState } from "react";
import { itineraryArea, itineraryRegion } from "./map-coordinates";

export type Coordinates = { x: number; y: number; z: number };
export type MapScriptDraft = { applied: string; pasted?: string };
export type WaypointDraft = { id: string; x: string; y: string; z: string; area?: number };
export type CaveChoice = { region: number; name: string | null };
export type Placement = "start" | "stop" | "destination";
export type WaypointPlan = {
  start: WaypointDraft;
  stops: WaypointDraft[];
  destination: WaypointDraft | null;
  training: boolean;
  radius: string;
};
export type DraftRequest = { region: number; points: Coordinates[]; training?: { radius: number | null } };
export type RoutePoint = { region: number; x: number; y: number; z: number | null };
export type RouteItinerary = { start?: RoutePoint; stops: RoutePoint[]; training?: { radius: number | null } };
export type WaypointStyle = "manual" | "walking" | "allow_teleports" | "job_ferries";
export const maxStops = 30;

function waypoint(id: string, point: Coordinates): WaypointDraft {
  return { id, x: String(point.x), y: String(point.y), z: String(point.z) };
}

export function orderedPoints(plan: WaypointPlan) {
  return [plan.start, ...plan.stops, ...(plan.destination ? [plan.destination] : [])];
}

export function coordinates(point: WaypointDraft): Coordinates | null {
  if ([point.x, point.y, point.z].some((value) => !value.trim() || !Number.isFinite(Number(value))
    || Math.abs(Number(value)) > 1_000_000)) return null;
  return { x: Number(point.x), y: Number(point.y), z: Number(point.z) };
}

export function draftRequest(region: number, plan: WaypointPlan): DraftRequest | null {
  if (!plan.destination) return null;
  const points = orderedPoints(plan).map((point) =>
    itineraryArea(region, point.area) === itineraryArea(region) ? coordinates(point) : null);
  if (points.some((point) => point === null)) return null;
  const radius = plan.radius.trim() ? Number(plan.radius) : null;
  if (plan.training && radius !== null && (!Number.isInteger(radius) || radius < 0 || radius > 1000)) return null;
  return { region, points: points.filter((point): point is Coordinates => point !== null),
    ...(plan.training ? { training: { radius } } : {}) };
}

export function routedDraft(plan: WaypointPlan, focusRegion: number, caveChoices: readonly CaveChoice[] | null):
  { destination: RoutePoint; itinerary: RouteItinerary } | null {
  if (!plan.destination) return null;
  const focusArea = itineraryArea(focusRegion);
  const points = orderedPoints(plan).map((point): RoutePoint | null => {
    if (!point.x.trim() || !point.y.trim()) return null;
    const area = itineraryArea(focusRegion, point.area);
    if (area !== focusArea && (caveChoices === null || area !== 0 && !caveChoices.some((choice) => choice.region === area))) return null;
    const x = Number(point.x), y = Number(point.y), z = point.z.trim() ? Number(point.z) : null;
    const region = itineraryRegion(area, x, y);
    if (region === null || z !== null && (!Number.isFinite(z) || Math.abs(z) > 1_000_000)) return null;
    return { x, y, z, region };
  });
  const [start, ...after] = points;
  const destination = after.pop();
  if (!start || !destination || !after.every((point): point is RoutePoint => point !== null)) return null;
  const radius = plan.radius.trim() ? Number(plan.radius) : null;
  if (plan.training && radius !== null && (!Number.isInteger(radius) || radius < 0 || radius > 1000)) return null;
  return { destination, itinerary: { start, stops: after, ...(plan.training ? { training: { radius } } : {}) } };
}

export function useWaypointPlan(origin: Coordinates) {
  const initial: WaypointPlan = { start: waypoint("start", origin), stops: [], destination: null, training: false, radius: "" };
  const [state, set] = useState<{ current: WaypointPlan | null; undo: WaypointPlan[] }>({ current: null, undo: [] });
  function change(edit: (plan: WaypointPlan) => WaypointPlan) {
    set((previous) => {
      const current = previous.current ?? initial;
      const next = edit(current);
      return next === current ? previous : { current: next, undo: [...previous.undo.slice(-31), current] };
    });
  }
  function place(target: Placement, point: Coordinates, before?: string, automaticHeight = false) {
    const next = waypoint(target === "stop" ? crypto.randomUUID() : target, point);
    if (automaticHeight) next.z = "";
    change((plan) => {
      if (target !== "stop") return { ...plan, [target]: next };
      if (plan.stops.length >= maxStops) return plan;
      const index = before === undefined ? -1 : plan.stops.findIndex((stop) => stop.id === before);
      const stops = [...plan.stops];
      stops.splice(index < 0 ? stops.length : index, 0, next);
      return { ...plan, stops };
    });
  }
  function update(point: WaypointDraft) {
    change((plan) => {
      if (point.id === "start" || point.id === "destination") return { ...plan, [point.id]: point };
      return { ...plan, stops: plan.stops.map((existing) => existing.id === point.id ? point : existing) };
    });
  }
  function remove(id: string) {
    if (id === "start") return;
    change((plan) => id === "destination" ? { ...plan, destination: null }
      : { ...plan, stops: plan.stops.filter((stop) => stop.id !== id) });
  }
  function reverse() {
    change((plan) => plan.destination ? { ...plan, start: { ...plan.destination, id: "start" },
      destination: { ...plan.start, id: "destination" }, stops: [...plan.stops].reverse() } : plan);
  }
  function moveStop(id: string, offset: number) {
    change((plan) => {
      const index = plan.stops.findIndex((stop) => stop.id === id);
      const other = index + offset;
      if (index < 0 || other < 0 || other >= plan.stops.length) return plan;
      const stops = [...plan.stops];
      [stops[index], stops[other]] = [stops[other], stops[index]];
      return { ...plan, stops };
    });
  }
  return {
    current: state.current ?? initial, canUndo: state.undo.length > 0, change, place, update, remove, reverse, moveStop,
    clear: () => change((plan) => ({ ...plan, start: waypoint("start", origin), stops: [], destination: null })),
    undo: () => set((prior) => {
      const current = prior.undo.at(-1);
      return current ? { current, undo: prior.undo.slice(0, -1) } : prior;
    }),
  };
}

export type WaypointEditor = ReturnType<typeof useWaypointPlan>;
