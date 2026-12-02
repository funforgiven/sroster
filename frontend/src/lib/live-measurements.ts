import { replaceEqualDeep } from "@tanstack/react-query";
import { createContext, useContext, useEffect, useState } from "react";
import type { Character, Measurement } from "./api";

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
  position: LivePosition | null;
  map_observer?: Omit<LivePosition, "motion">;
  party?: { name: string; region: number; x: number; y: number }[];
  party_members?: PartyMember[];
  nearby?: LiveNearby;
  nearby_objects?: LiveNearbyObjects;
  values: Partial<Pick<Character, "level" | "hp" | "hp_max" | "native_sp"
    | "potions" | "scrolls" | "free_slots" | "weapon" | "shield" | "durability" | "buffs" | "session_events">>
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

function readFrames(data: string): Frames | undefined {
  try {
    const rows: unknown = JSON.parse(data);
    if (!Array.isArray(rows)) return;
    return new Map(rows.map((row: LiveFrame) => [row.id, row]));
  } catch {
    return;
  }
}

export function useLiveMeasurements(scope: string | null, focus?: number) {
  const [received, setReceived] = useState<{ scope: string; frames: Frames }>();
  const key = scope && focus !== undefined ? JSON.stringify([scope, focus]) : scope;
  useEffect(() => {
    if (!key) return;
    const activeKey = key;
    const url = new URL("/api/telemetry/live", location.href);
    url.protocol = location.protocol === "https:" ? "wss:" : "ws:";
    if (focus !== undefined) url.searchParams.set("focus", String(focus));
    let socket: WebSocket | undefined;
    let retry: ReturnType<typeof setTimeout>;
    let delay = 500;
    function disconnect() {
      clearTimeout(retry);
      const previous = socket;
      socket = undefined;
      previous?.close();
    }
    function connect() {
      if (socket || document.hidden) return;
      const current = new WebSocket(url);
      socket = current;
      current.onmessage = ({ data }: MessageEvent<string>) => {
        if (socket !== current) return;
        const frames = readFrames(data);
        if (frames) {
          delay = 500;
          setReceived((current) => {
            const previous = current?.scope === activeKey ? current.frames : empty;
            const shared = shareLiveFrames(previous, frames);
            return current?.scope === activeKey && shared === previous ? current : { scope: activeKey, frames: shared };
          });
        }
      };
      current.onclose = () => {
        if (socket !== current) return;
        socket = undefined;
        setReceived(undefined);
        retry = setTimeout(connect, delay);
        delay = Math.min(delay * 2, 10_000);
      };
    }
    function visibility() {
      if (document.hidden) {
        disconnect();
        setReceived(undefined);
      } else {
        clearTimeout(retry);
        connect();
      }
    }
    document.addEventListener("visibilitychange", visibility);
    connect();
    return () => {
      document.removeEventListener("visibilitychange", visibility);
      disconnect();
      setReceived(undefined);
    };
  }, [key, focus]);
  return received?.scope === key ? received.frames : empty;
}

export function matchingLiveFrame(report: Pick<Character, "id" | "online" | "reported_at">, frame: LiveFrame | undefined) {
  if (report.online && frame?.id === report.id && frame.reported_at === report.reported_at) return frame;
}

export function currentCharacterPosition(character: Character, frame: LiveFrame | undefined) {
  if (!character.online) return;
  const { region, x, y, z } = matchingLiveFrame(character, frame)?.position ?? character;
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
  if (!frame) return character;
  const live = frame.values;
  const values = { ...character, ...live };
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
