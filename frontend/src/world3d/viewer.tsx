import { useCallback, useEffect, useRef, useState } from "react";
import { Link } from "@tanstack/react-router";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { RotateCcw, ShieldAlert } from "lucide-react";
import { Button } from "../components/ui/button";
import { useDashboardLanguage } from "../language";
import { api, ApiError } from "../lib/api";
import { useAppearance } from "../lib/appearance";
import { useLiveRoster } from "../lib/live";
import { LocaleContext, useCopy, useLocale } from "../lib/locale";
import { useSession } from "../lib/session";
import { shellCopy } from "../lib/shell-copy";
import { mapPreferencesKey, MapViewerSettings, useMapViewer } from "../map-viewer-settings";
import { RequestErrorText } from "../request-error-text";
import { useDashboardTheme } from "../theme";
import { assetCategory, assetCopy } from "./asset-copy";
import { World3dAssetManager } from "./asset-manager";
import { regionAssetRequest, type AssetRequestResponse } from "./asset-request";
import { isCaveRegion, neighborRegions } from "./coordinates";
import { World3dEngine, type World3dReadiness } from "./engine";
import { World3dHud } from "./hud";
import { hudCopy } from "./hud-copy";
import { CharacterInventoryOverlay, PetInventoryOverlay } from "./overlays";
import {
  broadcastViewer3dSync,
  DEFAULT_VIEWER3D_SETTINGS,
  subscribeViewer3dSync,
} from "./settings";
import { Viewer3dSettingsDialog } from "./settings-dialog";
import { viewerCopy } from "./viewer-copy";
import type {
  AssetStatus3d,
  Region3dBundle,
  Scene3dSnapshot,
  SelectedEntity3d,
  Teleport3d,
  TeleportLink3d,
  Viewer3dPreferencesResponse,
  Viewer3dSettings,
} from "./types";

interface ConsentStatusResponse {
  server: string;
  region: number | null;
  remember: boolean;
  consented: boolean;
}

const viewer3dPrefsKey = ["viewer3d-preferences"] as const;

function randomRequestId(): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return crypto.randomUUID();
  }
  return "xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx".replace(/[xy]/g, (c) => {
    const r = (Math.random() * 16) | 0;
    const v = c === "x" ? r : (r & 0x3) | 0x8;
    return v.toString(16);
  });
}

type ViewerToast = {
  tone: "info" | "ok" | "warn" | "danger";
  message: keyof typeof viewerCopy | Error;
  values?: Record<string, string | number>;
};

function walkBlockedKey(
  reason: Scene3dSnapshot["capabilities"]["walk_blocked_reason"],
  locked: boolean,
): keyof typeof viewerCopy {
  if (locked) return "walkLocked";
  switch (reason) {
    case "bot_running":
      return "walkBotRunning";
    case "dead":
      return "walkDead";
    case "permission":
      return "walkPermission";
    case "unavailable":
      return "walkDisabled";
    default:
      return "walkUnavailable";
  }
}

export function World3dViewer({
  characterId,
  characterName,
  viewer,
  detached = false,
}: {
  characterId: number;
  characterName?: string;
  viewer: ReturnType<typeof useMapViewer>;
  detached?: boolean;
}) {
  const session = useSession();
  const t = useCopy(viewerCopy);
  const hud = useCopy(hudCopy);
  const shell = useCopy(shellCopy);
  const assetText = useCopy(assetCopy);
  const locale = useLocale();
  const queryClient = useQueryClient();
  const csrf = session.data?.csrf_token ?? "";
  const locked = Boolean(session.data?.user?.locked);
  const paused = viewer.paused;

  const stageRef = useRef<HTMLDivElement>(null);
  const glCanvasRef = useRef<HTMLCanvasElement>(null);
  const overlayCanvasRef = useRef<HTMLCanvasElement>(null);
  const engineRef = useRef<World3dEngine | null>(null);

  const [engineEpoch, setEngineEpoch] = useState(0);
  const [contextLost, setContextLost] = useState(false);
  const [fps, setFps] = useState(60);
  const [hoverKind, setHoverKind] = useState<"default" | "walk" | "teleport" | "entity">("default");
  const [selected, setSelected] = useState<SelectedEntity3d | null>(null);
  const [inventoryOpen, setInventoryOpen] = useState(false);
  const [petOpen, setPetOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [expanded, setExpanded] = useState(false);
  const [fullscreen, setFullscreen] = useState(false);
  const [rememberChoice, setRememberChoice] = useState(false);
  const [draftSettings, setDraftSettings] = useState<Viewer3dSettings | null>(null);
  const [draftPause, setDraftPause] = useState<number | null>(null);
  const [statusMessage, setStatusMessage] = useState<ViewerToast | null>(null);
  const [assetManager, setAssetManager] = useState<World3dAssetManager | null>(null);
  const [engineReadiness, setEngineReadiness] = useState<World3dReadiness>({ ready: false, loaded: 0, total: 1 });
  const [uiSkinsReady, setUiSkinsReady] = useState(false);
  const [initialLoaded, setInitialLoaded] = useState(false);
  const [loadingArtUrl, setLoadingArtUrl] = useState<string | null>(null);
  const [loadingGaugeUrl, setLoadingGaugeUrl] = useState<string | null>(null);
  const requestedScope = useRef<string | null>(null);

  const showToast = useCallback((tone: ViewerToast["tone"], message: ViewerToast["message"], values?: ViewerToast["values"]) => {
    setStatusMessage({ tone, message, values });
  }, []);

  useEffect(() => {
    if (!statusMessage) return;
    const timer = window.setTimeout(() => setStatusMessage(null), 5000);
    return () => window.clearTimeout(timer);
  }, [statusMessage]);

  // Cross-window sync (detached <-> embedded)
  useEffect(() => {
    return subscribeViewer3dSync((type) => {
      if (type === "settings_updated") {
        void queryClient.invalidateQueries({ queryKey: viewer3dPrefsKey });
        void queryClient.invalidateQueries({ queryKey: mapPreferencesKey });
      } else if (type === "consent_updated") {
        void queryClient.invalidateQueries({ queryKey: ["world3d-consent", characterId] });
        void queryClient.invalidateQueries({ queryKey: ["world3d-scene", characterId] });
        void queryClient.invalidateQueries({ queryKey: ["world3d-assets-status", characterId] });
      }
    });
  }, [characterId, queryClient]);

  // Viewer3d preferences
  const prefsQuery = useQuery({
    queryKey: viewer3dPrefsKey,
    queryFn: ({ signal }) => api<Viewer3dPreferencesResponse>("/api/preferences/viewer3d", { signal }),
    enabled: Boolean(session.data?.user),
  });

  const savedSettings = prefsQuery.data?.settings ?? DEFAULT_VIEWER3D_SETTINGS;
  const savedPause = prefsQuery.data?.idle?.minutes ?? viewer.preferences.data?.idle?.minutes ?? 15;
  const pauseChoices = prefsQuery.data?.idle?.choices ?? viewer.preferences.data?.idle?.choices ?? [5, 15, 30, 60];
  const activeSettings = settingsOpen && draftSettings ? draftSettings : savedSettings;

  // Scene snapshot
  const sceneQuery = useQuery({
    meta: { characterAccess: true },
    queryKey: ["world3d-scene", characterId],
    queryFn: ({ signal }) => api<Scene3dSnapshot>(`/api/characters/${characterId}/3d/scene`, { signal }),
    enabled: Boolean(session.data?.user) && !paused,
    refetchInterval: (query) => {
      const data = query.state.data;
      if (!data) return false;
      return data.consent.consented ? 1500 : 10000;
    },
    retry: false,
  });

  const currentRegion = sceneQuery.data?.character.region ?? null;
  const currentServer = sceneQuery.data?.character.server ?? null;

  // Consent status
  const consentQuery = useQuery({
    meta: { characterAccess: true },
    queryKey: ["world3d-consent", characterId, currentRegion],
    queryFn: ({ signal }) =>
      api<ConsentStatusResponse>(
        currentRegion != null
          ? `/api/characters/${characterId}/3d/consent?region=${currentRegion}`
          : `/api/characters/${characterId}/3d/consent`,
        { signal },
      ),
    enabled: Boolean(session.data?.user) && !paused,
    retry: false,
  });

  const consented =
    consentQuery.data?.consented === true ||
    (sceneQuery.data?.consent.consented === true && consentQuery.data == null);

  // Asset status (only after consent)
  const assetStatusQuery = useQuery({
    meta: { characterAccess: true },
    queryKey: ["world3d-assets-status", characterId, currentRegion],
    queryFn: ({ signal }) =>
      api<AssetStatus3d>(
        currentRegion != null
          ? `/api/characters/${characterId}/3d/assets/status?region=${currentRegion}`
          : `/api/characters/${characterId}/3d/assets/status`,
        { signal },
      ),
    enabled: Boolean(session.data?.user) && !paused && consented && currentRegion != null,
    refetchInterval: (query) => {
      const state = query.state.data?.state;
      if (state === "loading") return 400;
      if (state === "stalled") return 2500;
      return 30000;
    },
    retry: false,
  });

  const regionReady = assetStatusQuery.data?.region_ready === true;
  const assetScope = currentRegion == null ? null
    : JSON.stringify([characterId, currentServer, currentRegion, assetStatusQuery.data?.build ?? null]);

  // Region 3D geometry bundle (loaded when configured or publisher asset ready)
  const regionBundleQuery = useQuery({
    meta: { characterAccess: true },
    queryKey: ["world3d-region", characterId, currentServer, currentRegion, assetStatusQuery.data?.build ?? "static"],
    queryFn: ({ signal }) =>
      api<Region3dBundle>(`/api/characters/${characterId}/3d/assets/region/${currentRegion}`, { signal }),
    enabled: Boolean(session.data?.user) && !paused && consented && regionReady && currentRegion != null,
    staleTime: 600_000,
    retry: false,
  });

  // Mutations
  const grantConsent = useMutation({
    mutationFn: ({ region, remember }: { region: number | null; remember: boolean }) =>
      api<ConsentStatusResponse>(`/api/characters/${characterId}/3d/consent`, {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          "X-CSRF-Token": csrf,
        },
        body: JSON.stringify({ region, remember }),
      }),
    onSuccess: (next) => {
      queryClient.setQueryData(["world3d-consent", characterId, currentRegion], next);
      void queryClient.invalidateQueries({ queryKey: ["world3d-scene", characterId] });
      void queryClient.invalidateQueries({ queryKey: ["world3d-assets-status", characterId] });
      void queryClient.invalidateQueries({ queryKey: viewer3dPrefsKey });
      broadcastViewer3dSync({ type: "consent_updated" });
    },
  });

  const requestAssets = useMutation({
    mutationFn: ({ character, region, retry }: { character: number; region: number; scope: string; retry: boolean }) =>
      api<AssetRequestResponse>(`/api/characters/${character}/3d/assets/want`, {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          "X-CSRF-Token": csrf,
        },
        body: JSON.stringify(regionAssetRequest(region, retry)),
      }),
    onSettled: (_, __, { character, region }) =>
      queryClient.invalidateQueries({ queryKey: ["world3d-assets-status", character, region], exact: true }),
  });
  const loadAssets = requestAssets.mutate;

  const savePrefs = useMutation({
    mutationFn: ({
      settings,
      pauseMinutes,
    }: {
      settings: Viewer3dSettings;
      pauseMinutes?: number;
    }) =>
      api<Viewer3dPreferencesResponse>("/api/preferences/viewer3d", {
        method: "PUT",
        headers: {
          "Content-Type": "application/json",
          "X-CSRF-Token": csrf,
        },
        body: JSON.stringify({
          revision: prefsQuery.data?.revision ?? 0,
          settings,
          pause_minutes: pauseMinutes,
        }),
      }),
    onSuccess: (next) => {
      queryClient.setQueryData(viewer3dPrefsKey, next);
      void queryClient.invalidateQueries({ queryKey: mapPreferencesKey });
      broadcastViewer3dSync({ type: "settings_updated" });
    },
    onError: (err) => {
      if (err instanceof ApiError && err.status === 409) {
        void queryClient.invalidateQueries({ queryKey: viewer3dPrefsKey });
      }
    },
  });

  const sendCommand = useMutation({
    mutationFn: ({ action, parameters }: { action: "walk_to" | "use_teleport"; parameters: Record<string, unknown> }) =>
      api(`/api/characters/${characterId}/commands`, {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          "X-CSRF-Token": csrf,
        },
        body: JSON.stringify({
          request_id: randomRequestId(),
          action,
          parameters,
        }),
      }),
  });

  // Trigger publisher asset demand automatically once consented when region not ready
  useEffect(() => {
    if (!consented || assetScope == null) {
      requestedScope.current = null;
      return;
    }
    if (requestedScope.current !== assetScope) requestedScope.current = null;
    if (paused || !csrf || currentRegion == null) return;
    const status = assetStatusQuery.data;
    if (status?.source !== "publisher" || status.state !== "loading" || status.pending !== 0 || requestedScope.current === assetScope) return;
    requestedScope.current = assetScope;
    loadAssets({ character: characterId, region: currentRegion, scope: assetScope, retry: false });
  }, [assetScope, assetStatusQuery.data, characterId, consented, csrf, currentRegion, paused, loadAssets]);

  // Live 3D frame heartbeat while consented, active, and visible
  const isOnline = sceneQuery.data?.character.online === true;
  useEffect(() => {
    if (!consented || paused || !csrf || !isOnline) return;
    let activeController: AbortController | undefined;
    const beat = () => {
      if (document.hidden || activeController || !viewer.isActive()) return;
      const controller = new AbortController();
      activeController = controller;
      void api(`/api/characters/${characterId}/3d/live`, {
        method: "POST",
        headers: { "X-CSRF-Token": csrf },
        signal: controller.signal,
      })
        .catch(() => {
          // Heartbeat errors are non-fatal; scene query surfaces access loss.
        })
        .finally(() => {
          activeController = undefined;
        });
    };
    beat();
    document.addEventListener("visibilitychange", beat);
    const timer = window.setInterval(beat, 6000);
    return () => {
      activeController?.abort();
      window.clearInterval(timer);
      document.removeEventListener("visibilitychange", beat);
    };
  }, [characterId, consented, csrf, isOnline, paused, viewer]);

  // Ref-stabilized callbacks for the WebGL engine
  const latestSceneRef = useRef<Scene3dSnapshot | undefined>(sceneQuery.data);
  latestSceneRef.current = sceneQuery.data;
  const latestLockedRef = useRef(locked);
  latestLockedRef.current = locked;
  const latestCsrfRef = useRef(csrf);
  latestCsrfRef.current = csrf;

  const handleGroundClick = useCallback(
    (point: { x: number; y: number; z: number }) => {
      const snap = latestSceneRef.current;
      if (!snap) return;
      if (!snap.capabilities.can_walk || latestLockedRef.current || !latestCsrfRef.current) {
        showToast("warn", walkBlockedKey(snap.capabilities.walk_blocked_reason, latestLockedRef.current));
        return;
      }
      const rx = Number(point.x.toFixed(2));
      const ry = Number(point.y.toFixed(2));
      const rz = Number(point.z.toFixed(2));
      sendCommand.mutate(
        {
          action: "walk_to",
          parameters: {
            expected_region: snap.character.region,
            x: rx,
            y: ry,
            z: rz,
          },
        },
        {
          onSuccess: () => showToast("ok", "walkQueued", { x: Math.round(rx), y: Math.round(ry) }),
          onError: (err) => showToast("danger", err instanceof Error ? err : "walkFailed"),
        },
      );
    },
    [sendCommand, showToast],
  );

  const handleUseTeleport = useCallback(
    (teleport: Teleport3d, destination: TeleportLink3d) => {
      const snap = latestSceneRef.current;
      if (!snap) return;
      if (!snap.capabilities.can_teleport || locked || !csrf) {
        showToast("warn", locked ? "teleportLocked" : "teleportUnavailable");
        return;
      }
      sendCommand.mutate(
        {
          action: "use_teleport",
          parameters: {
            expected_region: snap.character.region,
            source_id: teleport.source_id,
            destination_id: destination.id,
            label: destination.name,
          },
        },
        {
          onSuccess: () => showToast("ok", "teleportQueued", { name: destination.name }),
          onError: (err) => showToast("danger", err instanceof Error ? err : "teleportFailed"),
        },
      );
    },
    [csrf, locked, sendCommand, showToast],
  );

  const canvasReady = consented && !sceneQuery.isPending && !consentQuery.isPending && !sceneQuery.isError;

  const assetSource = assetStatusQuery.data?.source ?? sceneQuery.data?.assets.source ?? "procedural";

  // Manage authorized native asset manager for the consented region
  useEffect(() => {
    setEngineReadiness({ ready: false, loaded: 0, total: 1 });
    setInitialLoaded(false);
    setLoadingArtUrl(null);
    setLoadingGaugeUrl(null);
    if (!consented || paused || currentRegion == null || assetSource === "procedural") {
      setAssetManager(null);
      setUiSkinsReady(true);
      setInitialLoaded(true);
      engineRef.current?.setAssetManager(null);
      return;
    }
    setUiSkinsReady(false);
    const manager = new World3dAssetManager(characterId, currentRegion, assetSource, csrf);
    setAssetManager(manager);
    engineRef.current?.setAssetManager(manager);

    // Fetch region-matched native Silkroad loading screen artwork & progress gauge immediately
    let alive = true;
    const zoneLow = (latestSceneRef.current?.character.zone ?? "").toLowerCase();
    void manager.loadDefaults().then(async (defs) => {
      if (!alive || !defs?.ui?.loading) return;
      const loading = defs.ui.loading;
      const artKey =
        (currentRegion >= 0x8000 && currentRegion <= 0x8003) ||
        (zoneLow.includes("donwhang") && isCaveRegion(currentRegion)) ||
        isCaveRegion(currentRegion)
          ? loading.donwhang_cave ?? loading.default
          : zoneLow.includes("jangan")
            ? loading.jangan ?? loading.china ?? loading.default
            : zoneLow.includes("donwhang")
              ? loading.donwhang ?? loading.china ?? loading.default
              : zoneLow.includes("hotan")
                ? loading.hotan ?? loading.default
                : zoneLow.includes("constantinople")
                  ? loading.constantinople ?? loading.europe ?? loading.default
                  : zoneLow.includes("samarkand")
                    ? loading.samarkand ?? loading.default
                    : zoneLow.includes("alexandria")
                      ? loading.alexandria ?? loading.default
                      : loading.default;
      const keys = [artKey, loading.gauge].filter((v): v is string => Boolean(v));
      const urls = await manager.ensureTexturesAvailable(keys);
      if (!alive) return;
      if (artKey && urls[artKey]) setLoadingArtUrl(urls[artKey]);
      if (loading.gauge && urls[loading.gauge]) setLoadingGaugeUrl(urls[loading.gauge]);
    });

    return () => {
      alive = false;
      engineRef.current?.setAssetManager(null);
      manager.dispose();
    };
  }, [assetSource, characterId, consented, csrf, currentRegion, paused]);

  // Mark initial full load complete ONLY once region geometry, visible rooms/actors and UI skins are all ready!
  useEffect(() => {
    if (assetSource === "procedural") {
      setInitialLoaded(true);
      return;
    }
    if (regionReady && Boolean(regionBundleQuery.data) && engineReadiness.ready && uiSkinsReady) {
      setInitialLoaded(true);
    }
  }, [assetSource, engineReadiness.ready, regionBundleQuery.data, regionReady, uiSkinsReady]);

  // Stream adjacent outdoor sectors when background sight range expands beyond the current sector
  useEffect(() => {
    if (!assetManager || !regionReady || currentRegion == null || isCaveRegion(currentRegion)) {
      engineRef.current?.updateNeighborRegions(new Map());
      return;
    }
    const wanted = neighborRegions(currentRegion, activeSettings.background_sight_range).filter(
      (id) => id !== currentRegion,
    );
    if (wanted.length === 0) {
      engineRef.current?.updateNeighborRegions(new Map());
      return;
    }
    let cancelled = false;
    const loaded = new Map<number, Region3dBundle>();
    for (const neighborId of wanted) {
      void assetManager.loadRegion(neighborId).then((bundle) => {
        if (cancelled || !bundle) return;
        loaded.set(neighborId, bundle);
        engineRef.current?.updateNeighborRegions(new Map(loaded));
      });
    }
    return () => {
      cancelled = true;
    };
  }, [activeSettings.background_sight_range, assetManager, currentRegion, regionReady]);

  // Mount & dispose World3dEngine
  useEffect(() => {
    if (!canvasReady) return;
    const glCanvas = glCanvasRef.current;
    const overlayCanvas = overlayCanvasRef.current;
    if (!glCanvas || !overlayCanvas) return;

    setContextLost(false);
    const engine = new World3dEngine(glCanvas, overlayCanvas, activeSettings, {
      onSelectEntity: (entity) => setSelected(entity),
      onGroundClick: handleGroundClick,
      onTeleportClick: () => {
        // Selecting the portal already opens its destinations in the Target HUD.
      },
      onFps: (nextFps) => setFps(nextFps),
      onContextLost: () => setContextLost(true),
      onHoverKind: (kind) => setHoverKind(kind),
      onReadinessChange: (state) => setEngineReadiness(state),
    });
    engineRef.current = engine;
    engine.setAssetManager(assetManager);
    if (latestSceneRef.current) {
      engine.updateSnapshot(latestSceneRef.current, regionBundleQuery.data ?? null);
    }

    return () => {
      engine.dispose();
      engineRef.current = null;
    };
    // Intentionally recreate engine only when canvas mounts/unmounts, character changes, or explicit reload epoch
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [characterId, canvasReady, engineEpoch]);

  // Sync engine settings, pause state, selection, and scene snapshots
  useEffect(() => {
    engineRef.current?.updateSettings(activeSettings);
  }, [activeSettings]);

  useEffect(() => {
    engineRef.current?.setPaused(paused);
  }, [paused]);

  useEffect(() => {
    engineRef.current?.setSelectedId(selected?.id ?? null);
  }, [selected]);

  useEffect(() => {
    if (sceneQuery.data) {
      engineRef.current?.updateSnapshot(sceneQuery.data, regionBundleQuery.data ?? null);
    }
  }, [sceneQuery.data, regionBundleQuery.data]);

  // Browser fullscreen state sync
  useEffect(() => {
    const onFsChange = () => {
      setFullscreen(document.fullscreenElement === stageRef.current);
    };
    document.addEventListener("fullscreenchange", onFsChange);
    return () => document.removeEventListener("fullscreenchange", onFsChange);
  }, []);

  const toggleFullscreen = useCallback(() => {
    const el = stageRef.current;
    if (!el) return;
    if (document.fullscreenElement === el) {
      void document.exitFullscreen?.();
    } else {
      void el.requestFullscreen?.().catch(() => {
        showToast("warn", "fullscreenUnavailable");
      });
    }
  }, [showToast]);

  const openSettings = useCallback(() => {
    if (settingsOpen) {
      setSettingsOpen(false);
      setDraftSettings(null);
      setDraftPause(null);
    } else {
      setDraftSettings(savedSettings);
      setDraftPause(savedPause);
      setSettingsOpen(true);
    }
  }, [savedPause, savedSettings, settingsOpen]);

  const cancelSettings = useCallback(() => {
    setSettingsOpen(false);
    setDraftSettings(null);
    setDraftPause(null);
  }, []);

  const doneSettings = useCallback(() => {
    if (!draftSettings) {
      setSettingsOpen(false);
      return;
    }
    if (locked || !csrf) {
      setSettingsOpen(false);
      setDraftSettings(null);
      setDraftPause(null);
      return;
    }
    savePrefs.mutate(
      {
        settings: draftSettings,
        pauseMinutes: draftPause ?? savedPause,
      },
      {
        onSuccess: () => {
          setSettingsOpen(false);
          setDraftSettings(null);
          setDraftPause(null);
        },
      },
    );
  }, [csrf, draftPause, draftSettings, locked, savePrefs, savedPause]);

  // Keyboard shortcuts (I, P, +/-, Arrows, Escape)
  useEffect(() => {
    if (!consented || paused) return;
    const onKeyDown = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement | null;
      if (target && ["INPUT", "SELECT", "TEXTAREA"].includes(target.tagName)) return;
      if (event.metaKey || event.ctrlKey || event.altKey) return;

      if (event.key === "i" || event.key === "I") {
        event.preventDefault();
        setInventoryOpen((open) => !open);
      } else if (event.key === "p" || event.key === "P") {
        event.preventDefault();
        setPetOpen((open) => !open);
      } else if (event.key === "+" || event.key === "=") {
        event.preventDefault();
        engineRef.current?.zoomBy(0.86);
      } else if (event.key === "-" || event.key === "_") {
        event.preventDefault();
        engineRef.current?.zoomBy(1.16);
      } else if (event.key === "ArrowLeft") {
        event.preventDefault();
        engineRef.current?.orbitBy(-0.18, 0);
      } else if (event.key === "ArrowRight") {
        event.preventDefault();
        engineRef.current?.orbitBy(0.18, 0);
      } else if (event.key === "ArrowUp") {
        event.preventDefault();
        engineRef.current?.orbitBy(0, 0.12);
      } else if (event.key === "ArrowDown") {
        event.preventDefault();
        engineRef.current?.orbitBy(0, -0.12);
      } else if (event.key === "Escape") {
        if (settingsOpen) {
          cancelSettings();
        } else if (inventoryOpen) {
          setInventoryOpen(false);
        } else if (petOpen) {
          setPetOpen(false);
        } else if (expanded) {
          setExpanded(false);
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [cancelSettings, consented, expanded, inventoryOpen, paused, petOpen, settingsOpen]);

  // Access revoked or missing character
  if (sceneQuery.isError) {
    const isGone = sceneQuery.error instanceof ApiError && (sceneQuery.error.status === 404 || sceneQuery.error.status === 403);
    return (
      <div className="world3d-state-card" role="alert">
        <ShieldAlert size={20} aria-hidden="true" />
        <div>
          <h3>{t(isGone ? "unavailable" : "loadFailed")}</h3>
          <p><RequestErrorText error={sceneQuery.error} /></p>
          {detached && (
            <div className="actions">
              <Link to="/" className="world3d-back-link">
                {shell("backToRoster")}
              </Link>
            </div>
          )}
        </div>
      </div>
    );
  }

  if (sceneQuery.isPending || consentQuery.isPending) {
    return (
      <div className="world3d-state-card" role="status">
        <p>{t("preparing")}</p>
      </div>
    );
  }

  const snapshot = sceneQuery.data;
  const resolvedName = snapshot?.character.name ?? characterName ?? t("characterFallback", { id: String(characterId) });

  // First-open consent gate (`3D-FIRST-OPEN`)
  if (!consented) {
    return (
      <section className="world3d-consent" aria-label={t("consentDialog")}>
        <div className="world3d-consent-card">
          <span className="badge" data-tone="primary">{t("firstOpen")}</span>
          <h2>{t("openCharacter", { name: resolvedName })}</h2>
          <p>{t("consentHelp")}</p>
          <p className="world3d-consent-meta">
            {snapshot?.character.server ? `${snapshot.character.server} · ` : ""}
            {snapshot?.character.zone ?? (currentRegion != null ? hud("region", { id: String(currentRegion) }) : t("currentArea"))}
            {" · "}
            {t(snapshot?.assets.source === "configured"
              ? "serverAssets"
              : snapshot?.assets.publisher_supply
                ? "phbotAssets"
                : "proceduralActive")}
          </p>
          <label className="checkbox-option">
            <input
              type="checkbox"
              checked={rememberChoice}
              disabled={locked}
              onChange={(e) => setRememberChoice(e.target.checked)}
            />
            <span>{t("remember")}{locked && <> · {t("rememberLocked")}</>}</span>
          </label>
          {grantConsent.isError && <p role="alert"><RequestErrorText error={grantConsent.error} /></p>}
          <div className="actions">
            <Button
              type="button"
              disabled={grantConsent.isPending || !csrf}
              onClick={() => grantConsent.mutate({ region: currentRegion, remember: rememberChoice })}
            >
              {t(grantConsent.isPending ? "opening" : "openView")}
            </Button>
          </div>
        </div>
      </section>
    );
  }

  const assetStatus = assetStatusQuery.data;
  const currentRequest = assetScope != null && requestAssets.variables?.scope === assetScope;
  const receipt = currentRequest ? requestAssets.data?.assets[0]?.status : undefined;
  const assetRequestPending = currentRequest && requestAssets.isPending;
  const assetTrouble = assetStatusQuery.isError || regionBundleQuery.isError
    || (!regionReady && ((currentRequest && requestAssets.isError) || receipt === "unavailable"));
  const assetMissing = !regionReady && (assetStatus?.state === "missing" || receipt === "missing");
  const assetBusy = !regionReady && receipt === "busy";
  const assetStalled = assetStatus?.state === "stalled" || (!assetRequestPending && receipt === "pending"
    && assetStatus?.state === "loading" && assetStatus.pending === 0);
  const canRetryAssets = assetTrouble || assetMissing || assetBusy || assetStalled;
  const showAssetOverlay = canRetryAssets || (!regionReady && (assetStatus?.state === "loading" || regionBundleQuery.fetchStatus === "fetching"));

  function retryAssets() {
    if (assetStatusQuery.isError) {
      requestedScope.current = null;
      void assetStatusQuery.refetch();
    } else if (regionReady) {
      void regionBundleQuery.refetch();
    } else if (currentRegion != null && assetScope != null) {
      requestedScope.current = assetScope;
      loadAssets({ character: characterId, region: currentRegion, scope: assetScope, retry: true });
    }
  }

  const isNativeScene = assetSource !== "procedural";
  const showFullLoadingScreen =
    isNativeScene &&
    !initialLoaded &&
    (showAssetOverlay || !regionReady || !regionBundleQuery.data || !engineReadiness.ready || !uiSkinsReady);

  const loadReadySteps =
    (regionReady ? 1 : 0) +
    (regionBundleQuery.data ? 1 : 0) +
    (uiSkinsReady ? 1 : 0) +
    engineReadiness.loaded +
    (assetStatus?.ready ?? 0);
  const loadTotalSteps = Math.max(
    4,
    3 + engineReadiness.total + (assetStatus?.total ?? 0),
  );
  const loadPercent = Math.min(99, Math.max(4, Math.round((loadReadySteps * 100) / loadTotalSteps)));

  return (
    <div
      ref={stageRef}
      className="world3d-stage"
      data-expanded={expanded || undefined}
      data-detached={detached || undefined}
      data-cursor={hoverKind}
    >
      <canvas ref={glCanvasRef} className="world3d-canvas" aria-label={t("canvas", { name: resolvedName })} />
      <canvas ref={overlayCanvasRef} className="world3d-overlay-canvas" aria-hidden="true" />

      {snapshot && (
        <World3dHud
          snapshot={snapshot}
          settings={activeSettings}
          assetManager={assetManager}
          fps={fps}
          selected={selected}
          inventoryOpen={inventoryOpen}
          petOpen={petOpen}
          settingsOpen={settingsOpen}
          expanded={expanded}
          fullscreen={fullscreen}
          detached={detached}
          locked={locked}
          actionBusy={sendCommand.isPending}
          statusMessage={statusMessage && {
            tone: statusMessage.tone,
            text: statusMessage.message instanceof Error ? <RequestErrorText error={statusMessage.message} /> :
              t(statusMessage.message, Object.fromEntries(Object.entries(statusMessage.values ?? {})
                .map(([key, value]) => [key, typeof value === "number" ? value.toLocaleString(locale) : value]))),
          }}
          onSelectEntity={setSelected}
          onClearSelected={() => setSelected(null)}
          onZoomIn={() => engineRef.current?.zoomBy(0.86)}
          onZoomOut={() => engineRef.current?.zoomBy(1.16)}
          onToggleInventory={() => setInventoryOpen((open) => !open)}
          onTogglePet={() => setPetOpen((open) => !open)}
          onToggleExpand={() => setExpanded((value) => !value)}
          onToggleFullscreen={toggleFullscreen}
          onToggleSettings={openSettings}
          onOpenDetached={() => {
            window.open(`/characters/${characterId}/3d`, "_blank", "noopener,noreferrer,width=1280,height=780");
          }}
          onUseTeleport={handleUseTeleport}
          onUiSkinsReady={setUiSkinsReady}
        />
      )}

      {/* Floating Native 1:1 Silkroad Inventory (I) & Pet (P) Windows */}
      {(inventoryOpen || petOpen) && (
        <div className="world3d-overlays-stack">
          {inventoryOpen && (
            <CharacterInventoryOverlay
              characterId={characterId}
              characterName={resolvedName}
              assetManager={assetManager}
              characterModel={snapshot?.character.model}
              characterRace={snapshot?.character.race}
              characterGender={snapshot?.character.gender}
              sceneEquipment={snapshot?.character.equipment}
              onClose={() => setInventoryOpen(false)}
            />
          )}
          {petOpen && (
            <PetInventoryOverlay
              characterId={characterId}
              characterName={resolvedName}
              assetManager={assetManager}
              onClose={() => setPetOpen(false)}
            />
          )}
        </div>
      )}

      {/* Bounded Settings Dialog */}
      {settingsOpen && draftSettings && (
        <Viewer3dSettingsDialog
          draft={draftSettings}
          pauseMinutes={draftPause ?? savedPause}
          pauseChoices={pauseChoices}
          canSave={!locked && Boolean(csrf)}
          saving={savePrefs.isPending}
          error={savePrefs.isError ? savePrefs.error.message : undefined}
          onChange={setDraftSettings}
          onChangePause={setDraftPause}
          onDefault={() => {
            // Draft preview already reset by Viewer3dSettingsDialog; saved when user clicks Done.
          }}
          onCancel={cancelSettings}
          onDone={doneSettings}
        />
      )}

      {/* Full-Viewport Native Silkroad Loading Screen — waits for 100% native world/actor/UI load (ZERO placeholders!) */}
      {showFullLoadingScreen && (
        <div
          className="world3d-sro-loading-screen"
          role="status"
          aria-live="polite"
          style={loadingArtUrl ? { backgroundImage: `url("${loadingArtUrl}")` } : undefined}
        >
          <div className="world3d-sro-loading-scrim">
            <div className="world3d-sro-loading-panel">
              <div className="world3d-sro-loading-head">
                <strong>
                  {assetTrouble
                    ? assetText("error")
                    : assetBusy
                      ? assetText("busy")
                      : assetMissing
                        ? assetText("missing")
                        : assetStalled
                          ? assetText("stalled")
                          : t("loadingWorld")}
                </strong>
                <span>
                  {(loadPercent / 100).toLocaleString(locale, { style: "percent" })}
                </span>
              </div>
              <div className="world3d-sro-loading-track" aria-hidden="true">
                <span
                  className="world3d-sro-loading-fill"
                  style={{
                    width: `${loadPercent}%`,
                    backgroundImage: loadingGaugeUrl ? `url("${loadingGaugeUrl}")` : undefined,
                  }}
                />
              </div>
              <p className="world3d-sro-loading-sub">
                {t("loadingDetail", {
                  ready: loadReadySteps.toLocaleString(locale),
                  total: loadTotalSteps.toLocaleString(locale),
                })}
              </p>
              {assetStatus && assetStatus.total > 0 && (
                <ul className="world3d-loading-cats">
                  {assetStatus.categories.filter((cat) => cat.total > 0).map((cat) => (
                    <li key={cat.name}>
                      <span>{assetText(assetCategory(cat.name))}</span>
                      <span>
                        {cat.ready.toLocaleString(locale)}/{cat.total.toLocaleString(locale)}
                      </span>
                    </li>
                  ))}
                </ul>
              )}
              {canRetryAssets && currentRegion != null && (
                <div className="actions">
                  <Button
                    type="button"
                    size="sm"
                    variant="outline"
                    disabled={!csrf || assetRequestPending || assetStatusQuery.isFetching || regionBundleQuery.isFetching}
                    onClick={retryAssets}
                  >
                    <RotateCcw size={13} />
                    {assetText("retry")}
                  </Button>
                </div>
              )}
            </div>
          </div>
        </div>
      )}

      {/* Subtle post-load status banner only if an error/retry occurs after initial load */}
      {!showFullLoadingScreen && showAssetOverlay && (
        <div className="world3d-loading-banner" role="status" aria-live="polite">
          <div className="world3d-loading-head">
            <strong>{assetText(assetTrouble ? "error" : assetBusy ? "busy" : assetMissing ? "missing"
              : assetStalled ? "stalled" : "loading")}</strong>
            {assetStatus && assetStatus.total > 0 && <span>{assetText("progress", {
              ready: assetStatus.ready.toLocaleString(locale), total: assetStatus.total.toLocaleString(locale),
              percent: (assetStatus.percent / 100).toLocaleString(locale, { style: "percent" }),
            })}</span>}
          </div>
          {canRetryAssets && currentRegion != null && (
            <div className="actions">
              <Button
                type="button"
                size="sm"
                variant="outline"
                disabled={!csrf || assetRequestPending || assetStatusQuery.isFetching || regionBundleQuery.isFetching}
                onClick={retryAssets}
              >
                <RotateCcw size={13} />
                {assetText("retry")}
              </Button>
            </div>
          )}
        </div>
      )}

      {/* WebGL Context Lost Recovery */}
      {contextLost && (
        <div className="world3d-context-lost" role="alert">
          <p>{t("contextLost")}</p>
          <Button type="button" size="sm" onClick={() => setEngineEpoch((e) => e + 1)}>
            {t("reload")}
          </Button>
        </div>
      )}
    </div>
  );
}

export function DetachedWorld3d({ id }: { id: string }) {
  const session = useSession(true, 5000);
  const user = session.data?.user;
  const appearance = useAppearance(Boolean(user));
  useDashboardTheme(session.data, appearance.data);
  const language = useDashboardLanguage(session.data, appearance.data);
  useLiveRoster(user ? session.data?.cache_scope ?? null : null);
  return (
    <LocaleContext.Provider value={language.locale}>
      <DetachedContent id={id} session={session} />
    </LocaleContext.Provider>
  );
}

function DetachedContent({ id, session }: { id: string; session: ReturnType<typeof useSession> }) {
  const t = useCopy(viewerCopy);
  const shell = useCopy(shellCopy);
  const viewer = useMapViewer();
  const characterId = Number(id);

  if (session.isPending) {
    return (
      <main className="world3d-detached-shell">
        <div className="world3d-state-card" role="status">
          <p>{t("checkingSession")}</p>
        </div>
      </main>
    );
  }

  if (!session.data?.user) {
    return (
      <main className="world3d-detached-shell">
        <div className="world3d-state-card">
          <div>
            <h2>{t("signInRequired")}</h2>
            <p>{t("signInDetached")}</p>
            <div className="actions">
              <a href="/auth/login" className="world3d-back-link">
                {shell("signIn")}
              </a>
            </div>
          </div>
        </div>
      </main>
    );
  }

  if (!Number.isSafeInteger(characterId) || characterId <= 0) {
    return (
      <main className="world3d-detached-shell">
        <div className="world3d-state-card" role="alert">
          <div>
            <h2>{t("invalidCharacter")}</h2>
            <Link to="/">{shell("backToRoster")}</Link>
          </div>
        </div>
      </main>
    );
  }

  return (
    <main className="world3d-detached-shell" {...viewer.activity}>
      {viewer.paused ? (
        <div className="world3d-detached-paused">
          <MapViewerSettings viewer={viewer} />
        </div>
      ) : (
        <World3dViewer characterId={characterId} viewer={viewer} detached />
      )}
    </main>
  );
}
