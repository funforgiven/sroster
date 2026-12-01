import { replaceEqualDeep } from "@tanstack/react-query";
import { createContext, useEffect, useState } from "react";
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
  zone?: string;
  distance?: number;
};
export type LiveFrame = {
  id: number;
  position: LivePosition | null;
  party?: { name: string; region: number; x: number; y: number }[];
  party_members?: PartyMember[];
  values: Partial<Pick<Character, "level" | "hp" | "hp_max" | "native_sp" | "session_events">>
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

export function useLiveMeasurements(scope: string | null) {
  const [received, setReceived] = useState<{ scope: string; frames: Frames }>();
  useEffect(() => {
    if (!scope) return;
    const key = scope;
    const url = new URL("/api/telemetry/live", location.href);
    url.protocol = location.protocol === "https:" ? "wss:" : "ws:";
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
            const previous = current?.scope === key ? current.frames : empty;
            const shared = shareLiveFrames(previous, frames);
            return current?.scope === key && shared === previous ? current : { scope: key, frames: shared };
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
  }, [scope]);
  return received?.scope === scope ? received.frames : empty;
}

export function withLiveMeasurements(character: Character, frame: LiveFrame | undefined): Character {
  if (!character.online || !frame || frame.id !== character.id) return character;
  const values = { ...character, ...frame.values };
  if (values.level !== character.level) {
    delete values.xp_rate;
    delete values.xp_per_hour;
    delete values.xp_percent_per_hour;
    delete values.level_eta_seconds;
  }
  return values;
}
