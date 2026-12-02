import { useCallback, useEffect, useRef, useState, type SyntheticEvent } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api } from "./lib/api";
import { useLiveView } from "./lib/live-views";
import { useCopy, useLocale } from "./lib/locale";
import { defaultMapIdleMinutes, remainingMapActivity } from "./lib/map-idle";
import { useSession } from "./lib/session";
import type { MapEventSettings } from "./map-events";
import { RequestErrorText } from "./request-error-text";

export type LocalMapLayer = "party" | "players" | "monsters" | "npcs" | "drops";
export type MapLayer = LocalMapLayer | "characters" | "names" | "training_radius";
export type MapPreferences = {
  layers: MapLayer[];
  hidden: MapLayer[];
  events?: MapEventSettings;
  idle?: { minutes: number; choices: number[] };
};
export const mapPreferencesKey = ["map-preferences"] as const;
const copy = {
  idle: ["Pause when unused for", "Kullanılmadığında duraklat", "Bei Inaktivität pausieren nach", "Pausar tras este tiempo sin usar", "Pausar após este tempo sem uso"],
  minutes: ["{time} minutes", "{time} dakika", "{time} Minuten", "{time} minutos", "{time} minutos"],
  paused: ["The live map paused due to inactivity.", "Canlı harita kullanılmadığı için duraklatıldı.", "Die Live-Karte wurde wegen Inaktivität pausiert.", "El mapa en directo se pausó por inactividad.", "O mapa ao vivo foi pausado por inatividade."],
  resume: ["Continue", "Devam et", "Fortsetzen", "Continuar", "Continuar"],
} as const;

export function useMapViewer() {
  const scope = useSession(false).data?.cache_scope ?? null;
  const client = useQueryClient();
  const queryKey = [...mapPreferencesKey, scope];
  const live = useLiveView({ topic: "map_preferences" }, queryKey, scope !== null);
  const preferences = useQuery({
    queryKey,
    queryFn: ({ signal }) => api<MapPreferences>("/api/map/preferences", { signal }),
    enabled: scope !== null && !live,
    refetchInterval: scope !== null && !live ? 10000 : false,
    refetchOnWindowFocus: !live,
  });
  const minutes = preferences.data?.idle?.minutes ?? defaultMapIdleMinutes;
  const lastActive = useRef<number | null>(null);
  const [paused, setPaused] = useState(false);

  useEffect(() => {
    if (paused) return;
    let timer: number | undefined;
    lastActive.current ??= Date.now();
    const check = () => {
      window.clearTimeout(timer);
      const now = Date.now();
      const remaining = remainingMapActivity(lastActive.current ?? now, now, minutes);
      if (remaining === 0) setPaused(true);
      else timer = window.setTimeout(check, remaining);
    };
    check();
    document.addEventListener("visibilitychange", check);
    return () => {
      window.clearTimeout(timer);
      document.removeEventListener("visibilitychange", check);
    };
  }, [minutes, paused]);

  const isActive = useCallback(() => {
    const now = Date.now();
    return !paused && remainingMapActivity(lastActive.current ?? now, now, minutes) > 0;
  }, [minutes, paused]);

  function noteActivity(event: SyntheticEvent) {
    if (paused) return;
    const now = Date.now();
    if (remainingMapActivity(lastActive.current ?? now, now, minutes) === 0) {
      if (event.cancelable && event.type !== "wheel") event.preventDefault();
      event.stopPropagation();
      setPaused(true);
    } else {
      lastActive.current = now;
    }
  }

  return {
    preferences,
    refreshPreferences: () => {
      if (!live) return client.invalidateQueries({ queryKey, exact: true });
    },
    paused,
    isActive,
    resume: () => { lastActive.current = Date.now(); setPaused(false); },
    activity: {
      onClickCapture: noteActivity, onFocusCapture: noteActivity, onKeyDownCapture: noteActivity, onWheelCapture: noteActivity,
      onPointerDownCapture: noteActivity, onPointerMoveCapture: noteActivity,
    },
  };
}

export function MapViewerSettings({ viewer }: { viewer: ReturnType<typeof useMapViewer> }) {
  const locale = useLocale();
  const t = useCopy(copy);
  const session = useSession().data;
  const input = useRef<HTMLSelectElement>(null);
  const idle = viewer.preferences.data?.idle;
  const save = useMutation({
    mutationFn: (minutes: number) => api<MapPreferences>("/api/map/preferences/idle", {
      method: "PUT",
      headers: { "Content-Type": "application/json", "X-CSRF-Token": session?.csrf_token ?? "" },
      body: JSON.stringify({ minutes }),
    }),
    onSettled: viewer.refreshPreferences,
  });
  return <div className="map-viewer-settings" lang={locale}>
    {idle && <label className="inline">
      {t("idle")}
      <select ref={input} value={idle.minutes}
        disabled={!session?.csrf_token || !!session.user?.locked || save.isPending}
        onChange={(event) => save.mutate(Number(event.target.value))}>
        {idle.choices.map((minutes) => <option key={minutes} value={minutes}>
          {t("minutes", { time: minutes.toLocaleString(locale) })}
        </option>)}
      </select>
    </label>}
    {save.error && <p role="alert"><RequestErrorText error={save.error} /></p>}
    {viewer.paused && <div className="actions">
      <p role="status">{t("paused")}</p>
      <Button onClick={() => { viewer.resume(); input.current?.focus(); }}>{t("resume")}</Button>
    </div>}
  </div>;
}
