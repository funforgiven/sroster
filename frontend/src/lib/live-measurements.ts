import { queryOptions, replaceEqualDeep, useQuery } from "@tanstack/react-query";
import { createContext, useContext, useEffect, useState, useSyncExternalStore } from "react";
import { api, sessionSocketUrl, type Character, type Measurement } from "./api.ts";

export type LivePosition = {
  region: number;
  x: number;
  y: number;
  z: number;
  motion: string;
};
export type PartyMember = {
  name: string;
  level: number | null;
  guild: string | null;
  hp: number | null;
  mp: number | null;
  leader: boolean | null;
  nearby: boolean | null;
  position: { region: number | null; x: number; y: number } | null;
  remote_region?: number;
  zone?: string;
  distance?: number;
};
type NearbyMarker = { name: string; region: number; x: number; y: number; estimated?: boolean };
export type LiveNearby = {
  region: number;
  x: number;
  y: number;
  players?: NearbyMarker[];
  monsters?: (NearbyMarker & { model?: number; level?: number; z?: number })[];
};
type LiveNearbyObjects = {
  npcs?: NearbyMarker[];
  drops?: (NearbyMarker & { model?: number; plus?: number; blue?: boolean; can_pick?: boolean })[];
};
export type LiveFrame = {
  id: number;
  reported_at?: number;
  position_snapshot_at?: number;
  position: LivePosition | null;
  map_observer?: Omit<LivePosition, "motion">;
  party?: { name: string; region: number; x: number; y: number }[];
  party_members?: PartyMember[];
  nearby?: LiveNearby;
  nearby_objects?: LiveNearbyObjects;
  values: Partial<Pick<Character, "level" | "hp" | "hp_max" | "native_sp"
    | "potions" | "scrolls" | "free_slots" | "weapon" | "shield" | "durability" | "buffs" | "session_events"
    | "reverse_scrolls" | "reverse_busy" | "reverse_party_targets">>
    & { trace_targets?: string[] | null; trace_targets_source?: Character["trace_targets_source"] }
    & Record<string, Measurement | undefined>;
};
type Frames = ReadonlyMap<number, LiveFrame>;
const empty: Frames = new Map();

export const LiveMeasurementsContext = createContext<Frames>(empty);

export function shareLiveFrames(previous: Frames, received: Frames): Frames {
  const shared = new Map<number, LiveFrame>();
  let unchanged = previous.size === received.size;
  for (const [id, frame] of received) {
    const prior = previous.get(id);
    const next = replaceEqualDeep(prior, frame);
    unchanged &&= next === prior;
    shared.set(id, next);
  }
  return unchanged ? previous : shared;
}

function framesById(rows: unknown): Frames {
  if (!Array.isArray(rows) || !rows.every((row: LiveFrame) => row && Number.isSafeInteger(row.id) && row.id > 0
      && row.values && typeof row.values === "object" && !Array.isArray(row.values))) {
    throw new Error("Invalid live telemetry response.");
  }
  return new Map(rows.map((row: LiveFrame) => [row.id, row]));
}

function focusSearch(focus: number | undefined, actors: boolean) {
  return focus === undefined ? "" : `?focus=${focus}${actors ? "" : "&actors=false"}`;
}

export function telemetryFallbackOptions(scope: string | null, focus?: number, actors = true) {
  return queryOptions({
    queryKey: ["telemetry-fallback", scope, scope ? focus ?? null : null, actors],
    queryFn: ({ signal }) => api<unknown>(`/api/telemetry${focusSearch(focus, actors)}`, { signal, cacheScope: scope }),
    enabled: !!scope,
    select: framesById,
    refetchInterval: scope ? 5000 : false,
    refetchIntervalInBackground: false,
    retry: false,
    staleTime: 6000,
    gcTime: 0,
    meta: { characterAccess: true },
  });
}

function subscribeVisibility(change: () => void) {
  document.addEventListener("visibilitychange", change);
  return () => document.removeEventListener("visibilitychange", change);
}

const pageIsVisible = () => !document.hidden;

export function useLiveMeasurements(scope: string | null, focus?: number, actors = true) {
  const [received, setReceived] = useState<{ scope: string; frames: Frames }>();
  const visible = useSyncExternalStore(subscribeVisibility, pageIsVisible, () => false);
  const key = scope ? JSON.stringify([scope, focus ?? null, actors]) : null;
  const live = visible && received && received.scope === key ? received.frames : undefined;
  // Leaving the active query key removes its observer and aborts an unneeded read.
  const [fallbackKey, setFallbackKey] = useState<string | null>(null);
  const pollingScope = visible && fallbackKey === key && live === undefined ? scope : null;
  const fallback = useQuery(telemetryFallbackOptions(pollingScope, focus, actors));

  useEffect(() => {
    if (!scope || !key || !visible) return;
    const activeKey = key;
    const url = sessionSocketUrl(`/api/telemetry/live${focusSearch(focus, actors)}`, location.href, scope);
    let socket: WebSocket | undefined;
    let retry: ReturnType<typeof setTimeout>;
    let delay = 500;
    // Give the socket its first frame before issuing a duplicate HTTP read.
    const grace = setTimeout(() => setFallbackKey(activeKey), 1500);
    function scheduleRetry() {
      retry = setTimeout(connect, delay);
      delay = Math.min(delay * 2, 10_000);
    }
    function connect() {
      if (socket || document.hidden) return;
      let current: WebSocket;
      try { current = new WebSocket(url); } catch { scheduleRetry(); return; }
      socket = current;
      current.onmessage = ({ data }: MessageEvent<string>) => {
        if (socket !== current) return;
        let frames: Frames;
        try { frames = framesById(JSON.parse(data)); } catch { return; }
        clearTimeout(grace);
        delay = 500;
        setReceived((current) => {
          const previous = current?.scope === activeKey ? current.frames : empty;
          const shared = shareLiveFrames(previous, frames);
          return current?.scope === activeKey && shared === previous ? current : { scope: activeKey, frames: shared };
        });
      };
      current.onclose = () => {
        if (socket !== current) return;
        socket = undefined;
        setFallbackKey(activeKey);
        setReceived(undefined);
        scheduleRetry();
      };
    }
    connect();
    return () => {
      clearTimeout(grace);
      clearTimeout(retry);
      const previous = socket;
      socket = undefined;
      previous?.close();
      setFallbackKey(null);
      setReceived(undefined);
    };
  }, [key, scope, focus, actors, visible]);

  return live ?? (pollingScope && fallback.isSuccess && !fallback.isStale ? fallback.data : empty);
}

export function matchingLiveFrame(report: Pick<Character, "id" | "online" | "reported_at">, frame: LiveFrame | undefined) {
  if (report.online && frame?.id === report.id && frame.reported_at === report.reported_at) return frame;
}

export function matchingLiveMapFrame(
  report: Pick<Character, "id" | "online" | "reported_at" | "previous_snapshot_at" | "region" | "position_motion">,
  frame: LiveFrame | undefined,
) {
  if (!report.online || frame?.id !== report.id) return;
  const source = frame.position_snapshot_at ?? frame.reported_at;
  if (source === report.reported_at) return frame;
  if (source === undefined || source !== report.previous_snapshot_at || !frame.position
    || frame.position.region !== report.region
    || (report.position_motion !== undefined && frame.position.motion !== report.position_motion)) return;
  return frame;
}

export function currentCharacterPosition(character: Character, frame: LiveFrame | undefined) {
  if (!character.online) return;
  const { region, x, y, z } = matchingLiveMapFrame(character, frame)?.position ?? character;
  const coordinate = (value: unknown): value is number => typeof value === "number" && Math.abs(value) <= 1_000_000;
  if (typeof region !== "number" || !Number.isInteger(region) || region < 1 || region > 65_535
    || !coordinate(x) || !coordinate(y)) return;
  return { region, x, y, z: coordinate(z) ? z : undefined };
}

export function useCharacterPosition(character: Character) {
  const frames = useContext(LiveMeasurementsContext);
  return currentCharacterPosition(character, frames.get(character.id));
}

export function withLiveMeasurements(character: Character, candidate: LiveFrame | undefined): Character {
  const frame = matchingLiveFrame(character, candidate);
  if (!frame && !character.trace_targets_live && !character.job_suit_live && !character.reverse_controls_live) return character;
  const snapshot: LiveFrame["values"] = frame?.values ?? {};
  const { trace_targets, trace_targets_source,
    job_suit_worn, job_suit_name, job_suit_on_revision, job_suit_off_revision,
    reverse_scrolls, reverse_busy, reverse_party_targets, ...live } = snapshot;
  const values: Character = { ...character, ...live };
  if (character.trace_targets_live === true) {
    values.trace_targets = trace_targets ?? undefined;
    values.trace_targets_source = values.trace_targets ? trace_targets_source : undefined;
  }
  if (character.job_suit_live === true) {
    values.job_suit_worn = job_suit_worn;
    values.job_suit_name = job_suit_name;
    values.job_suit_on_revision = job_suit_on_revision;
    values.job_suit_off_revision = job_suit_off_revision;
  }
  if (character.reverse_controls_live === true) {
    values.reverse_scrolls = reverse_scrolls;
    values.reverse_busy = reverse_busy;
    values.reverse_party_targets = reverse_party_targets;
  }
  const levelChanged = values.level !== character.level;
  if (levelChanged || live.xp !== undefined || live.max_xp !== undefined || live.xp_percent !== undefined) {
    values.xp = live.xp;
    values.max_xp = live.max_xp;
    values.xp_percent = live.xp_percent;
  }
  if (values.job_type !== character.job_type || values.job_level !== character.job_level
    || live.job_xp !== undefined || live.job_max_xp !== undefined) {
    values.job_xp = live.job_xp;
    values.job_max_xp = live.job_max_xp;
  }
  if (levelChanged) {
    delete values.xp_rate;
    delete values.xp_per_hour;
    delete values.xp_percent_per_hour;
    delete values.level_eta_seconds;
  }
  return values;
}
