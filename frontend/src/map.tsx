import { lazy, Suspense, useEffect, useMemo, useRef, useState, type Dispatch, type MouseEvent, type PointerEvent, type SetStateAction } from "react";
import { useMutation, useQuery } from "@tanstack/react-query";
import { Menu } from "@base-ui/react/menu";
import { Popover } from "@base-ui/react/popover";
import { Layers as LayersIcon, Route as RouteIcon } from "lucide-react";
import { useSession } from "./lib/session";
import { Link } from "@tanstack/react-router";
import { api, ApiError, readableQueryData, type Character } from "./lib/api";
import { useParty } from "./lib/party";
import { Button } from "./components/ui/button";
import type { RoutePreview } from "./route-preview";
import { RoutePlanner } from "./route-planner";
import { Gameplay } from "./gameplay";
import { coordinates, maxStops, orderedPoints, useWaypointPlan, type CaveChoice, type Coordinates, type Placement,
  type MapScriptDraft, type WaypointDraft, type WaypointPlan, type WaypointStyle } from "./lib/route-draft";
import { EventFilters, MapEventList, MapEventPins, useMapEvents, type EventMarker, type MapEventSettings } from "./map-events";
import { canPerform } from "./lib/grant-permissions";
import { currentMapFloor, heightInRange, inMapArea, itineraryArea, onMapFloor, outdoorRegion,
  panOffset, routeArrivalLeg, routeLegOnFloor, routePointArea, routeTerrainAnchor, screenToSvg, wheelDeltaY, wheelZoom,
  type CaveMapScope } from "./lib/map-coordinates";
import { MapTerrain } from "./map-terrain";
import { useCopy, useLocale } from "./lib/locale";
import { mapCopy, mapPointFormatter, mapWaypointLabel } from "./lib/map-copy";
import { characterCopy } from "./lib/character-copy";
import { overviewTileCopy } from "./lib/layout-copy";
import { formatStatistics } from "./lib/statistics-format";
import { matchingLiveMapFrame, useLiveMeasurements } from "./lib/live-measurements";
import { useLiveView } from "./lib/live-views";
import { formatRouteDuration, routeCopy } from "./lib/route-copy";
import { distinctMapActors, suppressedActorNames, useMapPositions } from "./lib/map-positions";
import { useRosterOrganization, type Organization } from "./lib/roster-organization";
import { characterSections } from "./lib/roster-grouping";
import { rosterTableCopy } from "./lib/roster-table-copy";
import { MapViewerSettings, useMapViewer, type LocalMapLayer as Layer, type MapLayer, type MapPreferences } from "./map-viewer-settings";
import { RequestErrorText } from "./request-error-text";
import { CharacterRowGroups, GroupedCharacterChoices, GroupedCharacterSelect } from "./roster-character-choices";

type Point = { x: number; y: number };
type Marker = Point & { name: string; region: number; z?: number; plus?: number; blue?: boolean; can_pick?: boolean; estimated?: boolean; reporter?: string };
type Located = Character & Point & { region: number };
type RouteCapabilities = {
  job_ferries: boolean;
  outdoor_walking: boolean;
  outdoor_teleports: boolean;
  cave_walking: boolean;
  regional_teleports: boolean;
  cave_regions: CaveChoice[];
};
type Layers = Record<Layer, Marker[] | null>;
type MapFit = "focus" | "party" | "route" | "waypoints" | "event";
type RouteView = "outdoors" | number;
type Frame = {
  at: number | null;
  layers: Layers | null;
  cave?: CaveMapScope;
};
type GroupRadar = {
  server: string;
  region: number | null;
  floor_calibrated?: boolean;
  height_range?: [number, number] | null;
  reporters: { id: number; name: string; at: number; layers: Layers }[];
  truncated: boolean;
};
type RadarSelection = {
  groups: Organization["groups"];
  selected: string;
  select: (id: string) => void;
  sampling: boolean;
  setSampling: (enabled: boolean) => void;
};
type RoutePlannerControl = {
  open: boolean;
  chooseReporter: boolean;
  setOpen: (open: boolean) => void;
};
const layerKeys = ["party", "players", "monsters", "npcs", "drops"] as const satisfies readonly Layer[];
const dropCopy = {
  blue: ["Blue attributes", "Mavi özellikler", "Blaue Attribute", "Atributos azules", "Atributos azuis"],
  pickable: ["Can pick up", "Alınabilir", "Kann aufgehoben werden", "Se puede recoger", "Pode ser recolhido"],
  unavailable: ["Pickup unavailable", "Alınamıyor", "Kann nicht aufgehoben werden", "No se puede recoger", "Coleta indisponível"],
} as const;
const radarCopy = {
  radar: ["Radar", "Radar", "Radar", "Radar", "Radar"],
  source: ["Radar source", "Radar kaynağı", "Radarquelle", "Fuente del radar", "Fonte do radar"],
  focus: ["Focused character", "Odaktaki karakter", "Ausgewählte Figur", "Personaje enfocado", "Personagem em foco"],
  loading: ["Loading group observations…", "Grup gözlemleri yükleniyor…", "Gruppenbeobachtungen werden geladen…", "Cargando observaciones del grupo…", "Carregando observações do grupo…"],
  empty: ["No recent group reports in this region.", "Bu bölgede güncel grup raporu yok.", "Keine aktuellen Gruppenmeldungen in dieser Region.", "No hay informes recientes del grupo en esta región.", "Sem relatórios recentes do grupo nesta região."],
  recent: ["Reporting characters", "Rapor gönderen karakterler", "Meldende Figuren", "Personajes que informan", "Personagens que enviam dados"],
  limited: ["Showing the 16 latest reporters.", "En yeni raporu gönderen 16 karakter gösteriliyor.", "Die 16 zuletzt meldenden Figuren werden angezeigt.", "Se muestran los 16 informantes más recientes.", "Exibindo os 16 relatores mais recentes."],
  reportedBy: ["Reported by {name}", "Raporlayan: {name}", "Gemeldet von {name}", "Informado por {name}", "Informado por {name}"],
  estimated: ["Estimated position", "Tahmini konum", "Geschätzte Position", "Posición estimada", "Posição estimada"],
  sample: ["Request live radar", "Canlı radar iste", "Live-Radar anfordern", "Solicitar radar en directo", "Solicitar radar ao vivo"],
  unavailable: ["Live radar is unavailable for this source.", "Bu kaynak için canlı radar kullanılamıyor.", "Für diese Quelle ist kein Live-Radar verfügbar.", "Esta fuente no ofrece radar en directo.", "O radar ao vivo está indisponível para esta fonte."],
} as const;

function located(c: Character): c is Located {
  return (
    typeof c.x === "number" &&
    typeof c.y === "number" &&
    typeof c.region === "number"
  );
}

function camp(c: Located, focus: Located) {
  if (
    typeof c.camp_region !== "number" ||
    typeof c.camp_x !== "number" ||
    typeof c.camp_y !== "number" ||
    typeof c.radius !== "number" ||
    c.radius <= 0
  )
    return null;
  if (!inMapArea(focus, { region: c.camp_region, x: c.camp_x, y: c.camp_y })) return null;
  return { x: c.camp_x, y: c.camp_y, r: c.radius };
}

function Scene({
  focus: reportedFocus,
  members: reportedMembers,
  at,
  draft,
  onDraft,
  worldEvents = false,
  radar,
  viewer,
  routePlanner,
}: {
  focus: Located;
  members: Located[];
  at: number;
  draft: MapScriptDraft;
  onDraft: (change: Partial<MapScriptDraft>) => void;
  worldEvents?: boolean;
  radar?: RadarSelection;
  viewer: ReturnType<typeof useMapViewer>;
  routePlanner?: RoutePlannerControl;
}) {
  const session = useSession();
  const { preferences, paused, isActive } = viewer;
  const cacheScope = session.data?.cache_scope ?? null;
  const svgRef = useRef<SVGSVGElement>(null);
  const [canvasVisible, setCanvasVisible] = useState(() => typeof IntersectionObserver === "undefined");
  useEffect(() => {
    if (!svgRef.current || typeof IntersectionObserver === "undefined") return;
    const observer = new IntersectionObserver(([entry]) => setCanvasVisible(entry.isIntersecting), { rootMargin: "128px" });
    observer.observe(svgRef.current);
    return () => observer.disconnect();
  }, []);
  const reports = useMemo(() => [reportedFocus, ...reportedMembers], [reportedFocus, reportedMembers]);
  const positions = useMapPositions(reportedFocus.server, cacheScope, !paused, reports, canvasVisible);
  const latestFocus = reportedFocus.online ? positions.targets.get(reportedFocus.id) : undefined;
  const focus: Located = latestFocus ? {
    ...reportedFocus,
    ...latestFocus,
    zone: inMapArea(reportedFocus, latestFocus) ? reportedFocus.zone : undefined,
  } : reportedFocus;
  const terrainFocus = focus.region >= 0x8000 || outdoorRegion(focus.x, focus.y) === focus.region ? focus : reportedFocus;
  const members: Located[] = reportedMembers.map((member) => member.online
    ? { ...member, ...positions.targets.get(member.id) } : member);
  const visual = (member: Located) => member.online ? positions.visual(member.id) ?? member : member;
  const locale = useLocale();
  const t = useCopy(mapCopy);
  const routeText = useCopy(routeCopy);
  const coordinatesLabel = useMemo(() => mapPointFormatter(locale), [locale]);
  const portalCoordinates = useMemo(() => mapPointFormatter(locale, true), [locale]);
  const relativeTime = useMemo(() => new Intl.RelativeTimeFormat(locale, { numeric: "always", style: "short" }), [locale]);
  const dropText = useCopy(dropCopy);
  const radarText = useCopy(radarCopy);
  const [scale, setScale] = useState(1);
  const [fit, setFit] = useState<MapFit>("focus");
  const [selectedEvent, setSelectedEvent] = useState<number>();
  const [preview, setPreview] = useState<{ route: RoutePreview; source?: WaypointPlan } | null>(null);
  const [areaSelection, setAreaSelection] = useState<{ route: RoutePreview; view: RouteView } | null>(null);
  const routeAreaSelect = useRef<HTMLSelectElement>(null);
  const [clickTarget, setClickTarget] = useState<Placement>("destination");
  const [localPlanning, setLocalPlanning] = useState(false);
  const planning = routePlanner?.open ?? localPlanning;
  const setPlanningOpen = routePlanner?.setOpen ?? setLocalPlanning;
  const origin = { x: focus.x, y: focus.y, z: typeof focus.z === "number" ? focus.z : 0 };
  const editor = useWaypointPlan(origin);
  const route = preview && (!preview.source || preview.source === editor.current) ? preview.route : null;
  const routeLegs = route?.legs ?? [];
  const liveArea = itineraryArea(focus.region);
  const caveLegs = routeLegs.flatMap(([start], leg) => {
    if (!start) return [];
    const area = routePointArea(start);
    return area != null && area >= 0x8000 && Number.isFinite(start.z) ? [{ area, leg, height: start.z }] : [];
  });
  const hasOutdoorLegs = routeLegs.some(([start]) => start && routePointArea(start) === 0);
  const selectedView = areaSelection?.route === route ? areaSelection?.view : undefined;
  const inspectedCave = caveLegs.find(({ leg }) => leg === selectedView);
  const inspectedArea = selectedView === "outdoors" && hasOutdoorLegs ? 0 : inspectedCave?.area ?? null;
  const showLive = inspectedArea === null;
  const canInspectOutdoors = hasOutdoorLegs && (liveArea !== 0 || inspectedArea === 0);
  const [context, setContext] = useState<{ point: Coordinates; id?: string } | null>(null);
  const [dragPoint, setDragPoint] = useState<Coordinates | null>(null);
  const drag = useRef<{ pointer: number; before?: string; point?: WaypointDraft;
    world: (x: number, y: number) => Coordinates; x: number; y: number } | null>(null);
  const panDrag = useRef<{ pointer: number; x: number; y: number; startSvg: Point;
    startOffset: Point; factor: number; project: (x: number, y: number) => Point; captured: boolean } | null>(null);
  const [panning, setPanning] = useState(false);
  const moved = useRef(false);
  const canInspectRoutes =
    focus.online && !!session.data?.user && !session.data.user.locked &&
    (focus.region >= 0x8000 || outdoorRegion(focus.x, focus.y) === focus.region) && typeof focus.z === "number";
  const routeCapabilities = useQuery({
    queryKey: ["route-capabilities", focus.id, focus.server, focus.region],
    enabled: !paused && canInspectRoutes,
    queryFn: ({ signal }) => api<RouteCapabilities>(`/api/characters/${focus.id}/routes/capabilities`, { signal }),
    meta: { characterAccess: true },
    staleTime: 30_000,
    retry: false,
  });
  const modes = canInspectRoutes && !routeCapabilities.isError ? routeCapabilities.data : undefined;
  const jobFerries = modes?.job_ferries === true;
  const waypointWalking = modes?.outdoor_walking === true || modes?.cave_walking === true;
  const caveChoices = modes?.regional_teleports === true ? modes.cave_regions : null;
  const allowTeleports = modes?.outdoor_teleports === true || caveChoices !== null;
  const [preferredWaypointStyle, setPreferredWaypointStyle] = useState<WaypointStyle | null>(null);
  const waypointStyle = preferredWaypointStyle === "manual" || preferredWaypointStyle === "walking" && waypointWalking
    || preferredWaypointStyle === "job_ferries" && jobFerries
    || preferredWaypointStyle === "allow_teleports" && allowTeleports
    ? preferredWaypointStyle : allowTeleports ? "allow_teleports" : waypointWalking ? "walking"
      : jobFerries ? "job_ferries" : "manual";
  function placeWaypoint(target: Placement, point: Coordinates, before?: string) {
    editor.place(target, point, before, waypointStyle !== "manual");
  }
  function setWaypointStyle(style: WaypointStyle) {
    setPreferredWaypointStyle(style);
    setPreview((current) => current?.source ? null : current);
  }
  const [hidden, setHidden] = useState<number[]>([]);
  const updateLayer = useMutation({
    mutationFn: ({ layer, visible }: { layer: MapLayer; visible: boolean }) =>
      api<MapPreferences>("/api/map/preferences/" + layer, {
        method: "PUT",
        headers: {
          "Content-Type": "application/json",
          "X-CSRF-Token": session.data?.csrf_token ?? "",
        },
        body: JSON.stringify({ visible }),
      }),
    onSettled: viewer.refreshPreferences,
  });
  const eventSettings = worldEvents ? preferences.data?.events : undefined;
  const updateEvents = useMutation({
    mutationFn: (change: Partial<MapEventSettings>) => api<MapPreferences>("/api/map/preferences/events", {
      method: "PUT",
      headers: { "Content-Type": "application/json", "X-CSRF-Token": session.data?.csrf_token ?? "" },
      body: JSON.stringify(change),
    }),
    onSettled: viewer.refreshPreferences,
  });
  const eventFeed = useMapEvents(focus.id, focus.region, focus.server, eventSettings, !paused && showLive);
  const eventFrame = eventSettings?.visible ? readableQueryData(eventFeed) : undefined;
  const eventMarkers = eventFrame?.server === focus.server && eventFrame.region === focus.region
    && (eventFrame.floor_calibrated !== true || heightInRange(focus.z, eventFrame.height_range))
    ? eventFrame.markers.filter((marker) => !hidden.includes(marker.character_id)
      && marker.at >= Math.max(eventFrame.now, at) - (eventSettings?.hours ?? 1) * 3600)
    : [];
  const activeEvent = eventMarkers.find((marker) => marker.id === selectedEvent);
  function centerEvent(marker: EventMarker) {
    setSelectedEvent(marker.id);
    center("event");
  }
  const shown = (layer: MapLayer) => !preferences.data?.hidden.includes(layer);
  const showCharacters = shown("characters");
  const rings = shown("training_radius");
  const labels = shown("names");
  const visibleLayers = layerKeys.filter(shown);
  const group = radar?.selected ?? "";
  const observeNearby = canvasVisible && !paused && showLive && !group && focus.online && visibleLayers.some((kind) => kind !== "party");
  const actorFrames = useLiveMeasurements(observeNearby ? session.data?.cache_scope ?? null : null, focus.id);
  const actorFrame = matchingLiveMapFrame(reportedFocus, actorFrames.get(focus.id));
  const groupMembers = radar?.groups.find(({ id }) => id === group)?.members ?? [];
  const canSample = group
    ? members.some((member) => member.online && member.radar_sampling === true
      && inMapArea(focus, member) && groupMembers.includes(member.id))
    : focus.online && focus.radar_sampling === true;
  const sampling = !paused && showLive && radar?.sampling === true && canSample;
  const csrf = session.data?.csrf_token;
  const [radarRequestError, setRadarRequestError] = useState<string>();
  useEffect(() => {
    if (!sampling || !csrf) return;
    let request: AbortController | undefined;
    const refresh = () => {
      if (document.hidden || request || !isActive()) return;
      const current = new AbortController();
      request = current;
      void api(`/api/characters/${focus.id}/map/radar/request`, {
        method: "POST",
        headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf },
        body: JSON.stringify({ group: group || null }),
        signal: current.signal,
      }).then(() => setRadarRequestError(undefined), (error: Error) => {
        if (!current.signal.aborted) setRadarRequestError(error.message);
      }).finally(() => { request = undefined; });
    };
    refresh();
    document.addEventListener("visibilitychange", refresh);
    const timer = window.setInterval(refresh, 10000);
    return () => {
      request?.abort();
      window.clearInterval(timer);
      document.removeEventListener("visibilitychange", refresh);
    };
  }, [focus.id, group, sampling, csrf, isActive]);
  const [offset, setOffset] = useState<Point>({ x: 0, y: 0 });
  const nearbyKey = ["nearby", focus.id];
  const radarKey = ["map-radar", focus.id, group];
  const showNearby = !paused && showLive && ((!group && focus.online) || focus.region >= 0x8000);
  const showRadar = !paused && showLive && Boolean(group);
  const nearbyLive = useLiveView({ topic: "nearby", character: focus.id }, nearbyKey, showNearby);
  const radarLive = useLiveView({ topic: "radar", character: focus.id, group }, radarKey, showRadar);
  const frame = useQuery({
    meta: { characterAccess: true },
    queryKey: nearbyKey,
    queryFn: ({ signal }) => api<Frame>(`/api/characters/${focus.id}/nearby`, { signal }),
    enabled: showNearby,
    refetchInterval: nearbyLive ? false : worldEvents && !sampling ? 10000 : 5000,
    refetchOnWindowFocus: !nearbyLive,
    gcTime: 15000,
  });
  const groupRadar = useQuery({
    meta: { characterAccess: true },
    queryKey: radarKey,
    queryFn: ({ signal }) => api<GroupRadar>(`/api/characters/${focus.id}/map/radar/${group}`, { signal }),
    enabled: showRadar,
    refetchInterval: radarLive ? false : sampling ? 5000 : 10000,
    refetchOnWindowFocus: !radarLive,
    gcTime: 15000,
    retry: false,
  });
  const nearby = readableQueryData(frame);
  const radarData = readableQueryData(groupRadar);
  const mapFloor = currentMapFloor(nearby?.cave, focus);
  const visible = members.filter((member) => !hidden.includes(member.id) && inMapArea(focus, member)
    && (member.id === focus.id || onMapFloor(mapFloor, member.z)));
  const areas = visible.flatMap((m) => {
    const a = camp(m, focus);
    return a && onMapFloor(mapFloor, m.camp_z) ? [{ ...a, id: m.id, name: m.name }] : [];
  });
  const inRouteArea = (point: Point & { region?: number }) => routePointArea(point) === (inspectedArea ?? liveArea);
  const routeFloor = showLive && liveArea >= 0x8000 ? mapFloor : null;
  const plottedLegs = routeLegs.flatMap((leg, index) => {
    if (!leg[0] || !inRouteArea(leg[0]) || inspectedCave && inspectedCave.leg !== index) return [];
    return routeLegOnFloor(leg, routeFloor).map((points) => ({ index, points }));
  });
  const terrainSource = !showLive ? route?.terrain_source : undefined;
  const terrainAnchor = terrainSource && route && inspectedArea !== null
    ? routeTerrainAnchor(routeLegs, inspectedArea, inspectedCave?.leg) : null;
  const routeTerrain = terrainSource && terrainAnchor
    ? { focus: { id: focus.id, server: focus.server, ...terrainAnchor.position },
      source: { ...terrainSource, kind: "route" as const, leg: terrainAnchor.leg, waypoint: 0 } }
    : null;
  const beforeCrossing = inspectedCave ? routeLegs[inspectedCave.leg]?.at(-1) : undefined;
  const afterCrossing = inspectedCave ? routeLegs[inspectedCave.leg + 1]?.[0] : undefined;
  const plottedTriggers = route?.teleport_steps?.flatMap(({ line, source, fare, walk_on_trigger: point }) => {
    if (!point || !inRouteArea(point) || routeFloor && !onMapFloor(routeFloor, point.z)) return [];
    if (inspectedCave && (!beforeCrossing || !afterCrossing || line <= beforeCrossing.line || line > afterCrossing.line)) return [];
    return [{ line, point, name: fare?.source_name ?? source }];
  }) ?? [];
  const plottedArrivals = route?.teleport_steps?.flatMap(({ line, destination, fare, walk_on_arrival: point }) => {
    if (!point || !inRouteArea(point) || routeFloor && !onMapFloor(routeFloor, point.z)) return [];
    if (inspectedCave && routeArrivalLeg(routeLegs, point) !== inspectedCave.leg) return [];
    return [{ line, point, name: fare?.destination_name ?? destination }];
  }) ?? [];
  const points = planning && showLive ? orderedPoints(editor.current).flatMap((point, index) => {
    if (itineraryArea(focus.region, point.area) !== itineraryArea(focus.region)) return [];
    const position = coordinates(waypointStyle !== "manual" && !point.z.trim() ? { ...point, z: "0" } : point);
    return position ? [{ ...position, draft: point, index }] : [];
  }) : [];
  const anchors: Point[] =
    fit === "route" && plottedLegs.length
      ? [...plottedLegs.flatMap(({ points }) => points), ...plottedTriggers.map(({ point }) => point),
        ...plottedArrivals.map(({ point }) => point)]
      : (fit === "waypoints" || fit === "route") && points.length
        ? [...points]
      : fit === "party" && visible.length
        ? visible.map(visual)
        : fit === "event" && activeEvent ? [activeEvent] : [visual(focus)];
  if (fit === "party" && rings) {
    for (const a of areas)
      anchors.push(
        { x: a.x - a.r, y: a.y - a.r },
        { x: a.x + a.r, y: a.y + a.r },
      );
  }
  const terminal = route?.legs.at(-1)?.at(-1);
  const circle = terminal && plottedLegs.some(({ points }) => points.at(-1) === terminal) ? route?.training : undefined;
  if (fit === "route" && circle && circle.radius != null) {
    anchors.push({ x: circle.x - circle.radius, y: circle.y - circle.radius },
      { x: circle.x + circle.radius, y: circle.y + circle.radius });
  }
  const xs = anchors.map((p) => p.x),
    ys = anchors.map((p) => p.y);
  const left = Math.min(...xs),
    right = Math.max(...xs),
    bottom = Math.min(...ys),
    top = Math.max(...ys);
  const cx = (left + right) / 2 + offset.x,
    cy = (top + bottom) / 2 + offset.y;
  // One uniform scale preserves game distances and the circular training radius.
  const baseFactor = Math.min(
    680 / Math.max(160, right - left),
    320 / Math.max(80, top - bottom),
  );
  const factor = baseFactor * scale;
  const wheelState = useRef({ scale, offset, baseFactor });
  wheelState.current = { scale, offset, baseFactor };
  useEffect(() => {
    const svg = svgRef.current;
    if (!svg) return;
    const onWheel = (event: WheelEvent) => {
      event.preventDefault();
      if (drag.current || panDrag.current) return;
      const project = screenToSvg(svg);
      if (!project) return;
      const cursor = project(event.clientX, event.clientY);
      const current = wheelState.current;
      const next = wheelZoom(
        { scale: current.scale, offset: current.offset },
        wheelDeltaY(event.deltaY, event.deltaMode),
        cursor,
        { x: 400, y: 200 },
        current.baseFactor,
        { min: 0.125, max: 16 },
      );
      if (next.scale !== current.scale || next.offset.x !== current.offset.x || next.offset.y !== current.offset.y) {
        wheelState.current = { ...current, scale: next.scale, offset: next.offset };
        setScale(next.scale);
        setOffset(next.offset);
      }
    };
    svg.addEventListener("wheel", onWheel, { passive: false });
    return () => svg.removeEventListener("wheel", onWheel);
  }, []);
  const projectX = (x: number) => 400 + (x - cx) * factor,
    projectY = (y: number) => 200 - (y - cy) * factor;
  function mapper(svg: SVGSVGElement) {
    const project = screenToSvg(svg);
    if (!project) return null;
    return (clientX: number, clientY: number): Coordinates => {
      const { x, y } = project(clientX, clientY);
      return { x:Number((cx + (x - 400) / factor).toFixed(2)), y:Number((cy + (200 - y) / factor).toFixed(2)), z:origin.z };
    };
  }
  function choosePoint(event: MouseEvent<SVGSVGElement>) {
    if (!showLive || moved.current || !planning) return;
    if (event.target instanceof Element && event.target.closest(".map-waypoints")) return;
    if (clickTarget === "stop" && editor.current.stops.length >= maxStops) return;
    const world = mapper(event.currentTarget);
    if (!world) return;
    const point = world(event.clientX, event.clientY);
    placeWaypoint(clickTarget, point);
    setContext(null);
  }
  function startDrag(event: PointerEvent<SVGElement>, point?: WaypointDraft, before?: string) {
    if (event.button !== 0) return;
    const svg = event.currentTarget.ownerSVGElement;
    const world = svg && mapper(svg);
    if (!svg || !world) return;
    event.stopPropagation();
    moved.current = false;
    drag.current = { pointer: event.pointerId, point, before, world, x: event.clientX, y: event.clientY };
    svg.setPointerCapture(event.pointerId);
    setContext(null);
  }
  function startPan(event: PointerEvent<SVGSVGElement>) {
    moved.current = false;
    if (!event.isPrimary || event.button !== 0 || drag.current) return;
    const project = screenToSvg(event.currentTarget);
    if (!project) return;
    panDrag.current = {
      pointer: event.pointerId,
      x: event.clientX,
      y: event.clientY,
      startSvg: project(event.clientX, event.clientY),
      startOffset: offset,
      factor,
      project,
      captured: false,
    };
  }
  function moveDrag(event: PointerEvent<SVGSVGElement>) {
    const active = drag.current;
    if (active?.pointer === event.pointerId) {
      moved.current ||= Math.hypot(active.x - event.clientX, active.y - event.clientY) >= 4;
      if (moved.current) setDragPoint(active.world(event.clientX, event.clientY));
      return;
    }
    const activePan = panDrag.current;
    if (activePan?.pointer !== event.pointerId) return;
    if (event.pointerType === "mouse" && (event.buttons & 1) === 0) {
      panDrag.current = null;
      setPanning(false);
      return;
    }
    if (!activePan.captured) {
      if (Math.hypot(activePan.x - event.clientX, activePan.y - event.clientY) < 4) return;
      activePan.captured = true;
      moved.current = true;
      setPanning(true);
      setContext(null);
      event.currentTarget.setPointerCapture(event.pointerId);
    }
    const point = activePan.project(event.clientX, event.clientY);
    setOffset(panOffset(activePan.startOffset, point.x - activePan.startSvg.x, point.y - activePan.startSvg.y, activePan.factor));
  }
  function endDrag(event: PointerEvent<SVGSVGElement>) {
    const active = drag.current;
    if (active?.pointer === event.pointerId) {
      if (moved.current) {
        const point = active.world(event.clientX, event.clientY);
        if (active.point) editor.update({ ...active.point, x: String(point.x), y: String(point.y) });
        else placeWaypoint("stop", point, active.before);
      }
      drag.current = null;
      setDragPoint(null);
      return;
    }
    if (panDrag.current?.pointer === event.pointerId) {
      panDrag.current = null;
      setPanning(false);
    }
  }
  function pickFromMenu(event: MouseEvent<SVGSVGElement>) {
    if (!showLive || !planning) return;
    event.preventDefault();
    const world = mapper(event.currentTarget);
    if (!world) return;
    const target = event.target instanceof Element ? event.target.closest<SVGElement>("[data-route-point]") : null;
    setContext({ point: world(event.clientX, event.clientY), id: target?.dataset.routePoint });
  }
  const step = 10 ** Math.floor(Math.log10(100 / factor));
  const tick =
    100 / factor / step >= 5
      ? 5 * step
      : 100 / factor / step >= 2
        ? 2 * step
        : step;
  const ticks = (start: number, end: number) =>
    Array.from(
      { length: Math.ceil((end - start) / tick) + 1 },
      (_, i) => (Math.ceil(start / tick) + i) * tick,
    ).filter((v) => v <= end);
  const plotLayers = focus.online && mapFloor !== undefined ? nearby?.layers : null;
  const layerAccessLost = frame.error instanceof ApiError && [401, 403, 404].includes(frame.error.status);
  function capturedOnFloor(observer?: { region: number; z: number }) {
    return mapFloor === null || observer?.region === focus.region && onMapFloor(mapFloor, observer.z);
  }
  const partyFrame = positions.frame(focus.id);
  const liveParty = !layerAccessLost && capturedOnFloor(partyFrame?.map_observer) ? partyFrame?.party : undefined;
  const actorMotion = actorFrame?.position?.motion;
  const liveLayerAccess = !layerAccessLost && capturedOnFloor(actorFrame?.map_observer)
    && (!latestFocus?.motion || !actorMotion || latestFocus.motion === actorMotion);
  const liveNearby = liveLayerAccess && actorFrame?.nearby && inMapArea(focus, actorFrame.nearby) ? actorFrame.nearby : undefined;
  const liveObjects = liveLayerAccess && actorFrame?.position && inMapArea(focus, actorFrame.position)
    ? actorFrame.nearby_objects : undefined;
  const radarSnapshot = group && radarData?.server === focus.server && radarData.region === focus.region
    && (radarData.floor_calibrated !== true || heightInRange(focus.z, radarData.height_range))
    ? radarData : null;
  const radarReporters = radarSnapshot?.reporters.filter((row) =>
    groupMembers.includes(row.id) && members.some((member) => member.id === row.id && member.online)
  ) ?? [];
  const plottedReporters = radarReporters.filter(({ id }) => !hidden.includes(id));
  const rosterNames = suppressedActorNames(members, showCharacters ? visible : [], hidden);
  function layerMarkers(kind: Layer): Marker[] | undefined {
    const reports = group ? plottedReporters.flatMap(({ layers, name }) => {
      const markers = layers[kind];
      return markers ? [markers.map((marker) => ({ ...marker, reporter: name }))] : [];
    }) : null;
    const live = kind === "party" ? liveParty : kind === "players" || kind === "monsters" ? liveNearby?.[kind] : liveObjects?.[kind];
    const focused = live ?? plotLayers?.[kind];
    const markers: Marker[] | null | undefined = reports ? (reports.length ? reports.flat() : null) : focused;
    const inView = markers?.filter((marker) => inMapArea(focus, marker) &&
      (group || marker.z == null || onMapFloor(mapFloor, marker.z)));
    // Group frames arrive newest first. Keep that sighting's reporter on a shared actor.
    return inView && (kind === "players" || kind === "party") ? distinctMapActors(inView, rosterNames) : inView;
  }
  function markerTitle(kind: Layer, marker: Marker) {
    const enhancement = kind === "drops" && marker.plus ? ` +${marker.plus.toLocaleString(locale)}` : "";
    const title = `${t(kind)} · ${marker.name}${enhancement} · ${coordinatesLabel(marker)}`;
    const info = [title];
    if (kind === "drops") {
      if (marker.blue === true) info.push(dropText("blue"));
      if (marker.can_pick != null) info.push(dropText(marker.can_pick ? "pickable" : "unavailable"));
    }
    if (marker.reporter) info.push(radarText("reportedBy", { name: marker.reporter }));
    if (marker.estimated) info.push(radarText("estimated"));
    return info.join(" · ");
  }
  function center(target: MapFit) {
    setFit(target);
    if (target !== "route") setAreaSelection(null);
    setScale(1);
    setOffset({ x: 0, y: 0 });
  }
  function inspectRouteArea(view: RouteView | null) {
    setAreaSelection(route && view !== null ? { route, view } : null);
    setContext(null);
    center("route");
  }
  function pan(dx: number, dy: number) {
    setOffset((v) => ({
      x: v.x + (dx * 80) / factor,
      y: v.y + (dy * 80) / factor,
    }));
  }
  function routeAreaLabel(area: number) {
    if (area === 0) return t("outdoorArea");
    const name = caveChoices?.find((choice) => choice.region === area)?.name;
    return name ? `${name} (${area})` : t("region", { id: String(area) });
  }
  function routeCaveLegLabel({ area, leg, height }: (typeof caveLegs)[number]) {
    return t("routeCaveLeg", { area: routeAreaLabel(area), leg: (leg + 1).toLocaleString(locale),
      height: height.toLocaleString(locale, { maximumFractionDigits: 2 }) });
  }
  const inspectedLabel = inspectedCave ? routeCaveLegLabel(inspectedCave)
    : inspectedArea === 0 ? routeAreaLabel(0) : undefined;
  const layerControls = (
    <>
      <fieldset
        disabled={
          !preferences.data ||
          updateLayer.isPending ||
          updateEvents.isPending ||
          !!session.data?.user?.locked
        }
      >
        <legend>{t("layers")}</legend>
        <label>
          <input
            type="checkbox"
            checked={shown("characters")}
            onChange={(e) =>
              updateLayer.mutate({
                layer: "characters",
                visible: e.target.checked,
              })
            }
          />{" "}
          {t("partyPositions")}
        </label>
        <label>
          <input
            type="checkbox"
            checked={rings}
            onChange={(e) =>
              updateLayer.mutate({
                layer: "training_radius",
                visible: e.target.checked,
              })
            }
          />{" "}
          {t("trainingRadius")}
        </label>
        <label>
          <input
            type="checkbox"
            checked={labels}
            onChange={(e) =>
              updateLayer.mutate({
                layer: "names",
                visible: e.target.checked,
              })
            }
          />{" "}
          {t("names")}
        </label>
        {layerKeys.map((k) => (
          <label key={k}>
            <input
              type="checkbox"
              checked={visibleLayers.includes(k)}
              onChange={(e) =>
                updateLayer.mutate({ layer: k, visible: e.target.checked })
              }
            />
            <span className={`map-key ${k}`}>{t(k)}</span>
            <small>
              {layerMarkers(k)?.length.toLocaleString(locale) ?? t("unavailable")}
            </small>
          </label>
        ))}
      </fieldset>
      {eventSettings?.visible && <EventFilters settings={eventSettings}
        update={updateEvents.mutate} disabled={updateEvents.isPending || updateLayer.isPending || !!session.data?.user?.locked} />}
      {radar && <fieldset>
        <legend>{radarText("radar")}</legend>
        {radar.groups.length > 0 && <label>{radarText("source")}
          <select value={group} onChange={(event) => radar.select(event.target.value)}>
            <option value="">{radarText("focus")}</option>
            {radar.groups.map(({ id, name }) => <option key={id} value={id}>{name}</option>)}
          </select>
        </label>}
        <label title={!canSample ? radarText("unavailable") : undefined}>
          <input type="checkbox" checked={sampling} disabled={!canSample || !csrf}
            onChange={(event) => radar.setSampling(event.target.checked)} />
          {radarText("sample")}
        </label>
        {radar.sampling && !canSample && <p>{radarText("unavailable")}</p>}
        {sampling && radarRequestError && <p role="alert"><RequestErrorText error={radarRequestError} /></p>}
        {group && (!radarData && groupRadar.isError ? <p role="alert"><RequestErrorText error={groupRadar.error} /></p>
          : groupRadar.isPending ? <p role="status">{radarText("loading")}</p>
          : radarReporters.length ? <details>
            <summary>{radarText("recent")} ({radarReporters.length.toLocaleString(locale)})</summary>
            <ul>{radarReporters.map(({ id, name, at }) => <li key={id}>
              {name} · <time dateTime={new Date(at * 1000).toISOString()}>
                {new Date(at * 1000).toLocaleTimeString(locale)}
              </time>
            </li>)}</ul>
          </details> : <p>{radarText("empty")}</p>)}
        {radarSnapshot?.truncated && <p>{radarText("limited")}</p>}
      </fieldset>}
      <fieldset>
        <legend>{t("characters")}</legend>
        <GroupedCharacterChoices characters={members} render={(c) => (
          <label key={c.id}>
            <input
              type="checkbox"
              checked={!hidden.includes(c.id)}
              onChange={(e) =>
                setHidden((v) =>
                  e.target.checked
                    ? v.filter((id) => id !== c.id)
                    : [...v, c.id],
                )
              }
            />
            {c.name}
          </label>
        )} />
      </fieldset>
    </>
  );
  function togglePlanner(nextOpen: boolean) {
    setPlanningOpen(nextOpen);
    setContext(null);
    if (nextOpen) setClickTarget("destination");
    else if (fit === "waypoints") center(route ? "route" : "focus");
  }
  return (
    <>
      <div className="map-heading">
        <div>
          <h2>
            {inspectedLabel ?? (typeof focus.zone === "string"
              ? focus.zone
              : t("region", { id: String(focus.region) }))}
          </h2>
          <p>
            {focus.server} · {showLive
              ? `${t("region", { id: String(focus.region) })} · ${t(focus.online ? "live" : "lastPosition")}`
              : t("routeAreaPreview")}
          </p>
        </div>
        <div className="actions">
          <Button variant="outline" onClick={() => center("focus")}>
            {t("recenter")}
          </Button>
          {showLive && worldEvents && <Button variant="outline" aria-pressed={eventSettings?.visible ?? false}
            disabled={!eventSettings || updateLayer.isPending || updateEvents.isPending || !!session.data?.user?.locked}
            onClick={() => updateEvents.mutate({ visible: !eventSettings?.visible })}>{t("events")}</Button>}
          {showLive && planning && (
            <Popover.Root>
              <Popover.Trigger render={<Button variant="outline" />}>
                <LayersIcon aria-hidden="true" />
                {t("layers")}
              </Popover.Trigger>
              <Popover.Portal>
                <Popover.Positioner className="layout-popover-position" sideOffset={6} align="end">
                  <Popover.Popup className="layout-popover-popup map-layers-popover">
                    <div className="map-controls">{layerControls}</div>
                  </Popover.Popup>
                </Popover.Positioner>
              </Popover.Portal>
            </Popover.Root>
          )}
          {(planning || !routePlanner?.chooseReporter) && (
            <Button
              variant={planning ? "default" : "outline"}
              aria-expanded={planning}
              onClick={() => togglePlanner(!planning)}
            >
              <RouteIcon aria-hidden="true" />
              {t(planning ? "closePlanner" : "planRoute")}
            </Button>
          )}
          <Button
            variant="outline"
            onClick={() => {
              setHidden([]);
              center("party");
            }}
          >
            {t("showAll")}
          </Button>
          <Button
            variant="outline"
            aria-label={t("zoomOut")}
            disabled={scale <= 0.125}
            onClick={() => setScale((v) => Math.max(v / 2, 0.125))}
          >
            −
          </Button>
          <output aria-label={t("zoom")}>{scale.toLocaleString(locale, { maximumFractionDigits: 2 })}×</output>
          <Button
            variant="outline"
            aria-label={t("zoomIn")}
            disabled={scale >= 16}
            onClick={() => setScale((v) => Math.min(v * 2, 16))}
          >
            +
          </Button>
        </div>
      </div>
      {route && (canInspectOutdoors || caveLegs.length > 0) && <label>{t("routeArea")}{" "}
        <select ref={routeAreaSelect} value={inspectedArea === null ? "" : selectedView} onChange={(event) => {
          const value = event.target.value;
          inspectRouteArea(value === "" ? null : value === "outdoors" ? value : Number(value));
        }}>
          <option value="">{t("reporterArea")}</option>
          {canInspectOutdoors && <option value="outdoors">{routeAreaLabel(0)}</option>}
          {caveLegs.map((leg) => <option key={leg.leg} value={leg.leg}>{routeCaveLegLabel(leg)}</option>)}
        </select>
      </label>}
      {showLive && planning && context && <div className="actions map-context-bar" role="group" aria-label={t("waypointActions")} onKeyDown={(event) => {
        if (event.key === "Escape") setContext(null);
      }}>
        <Button size="sm" variant="outline" onClick={() => { placeWaypoint("start", context.point); setContext(null); }}>{t("startHere")}</Button>
        <Button size="sm" variant="outline" disabled={editor.current.stops.length >= maxStops} onClick={() => {
          placeWaypoint("stop", context.point, context.id); setContext(null);
        }}>{t("stopHere")}</Button>
        <Button size="sm" variant="outline" onClick={() => {
          placeWaypoint("destination", context.point); setContext(null);
        }}>{t("endHere")}</Button>
        {context.id && context.id !== "start" && <Button size="sm" variant="outline" onClick={() => {
          editor.remove(context.id!); setContext(null);
        }}>{t("removeWaypoint")}</Button>}
        <Button size="sm" variant="ghost" onClick={() => setContext(null)}>{t("closeWaypointActions")}</Button>
      </div>}
      <div className={planning ? "map-grid map-grid-planning" : showLive ? "map-grid" : "map-grid map-grid-full"}>
        <div className="map-main-col">
          <div className="map-canvas">
            <svg
            ref={svgRef}
            viewBox="0 0 800 400"
            role="img"
            className={
              panning ? "map-panning" : planning && showLive ? "map-picking-destination" : "map-interactive"
            }
            onClick={choosePoint}
            onContextMenu={pickFromMenu}
            onPointerDown={startPan}
            onPointerMove={moveDrag}
            onPointerUp={endDrag}
            onPointerCancel={() => { drag.current = null; setDragPoint(null); panDrag.current = null; setPanning(false); }}
            onPointerLeave={(event) => { if (panDrag.current?.pointer === event.pointerId && !panDrag.current.captured) panDrag.current = null; }}
            onLostPointerCapture={() => { drag.current = null; setDragPoint(null); panDrag.current = null; setPanning(false); }}
            aria-label={inspectedLabel ?? t("mapLabel", { region: String(focus.region), name: focus.name })}
          >
            <rect width="800" height="400" fill="var(--map-background)" />
            {!paused && showLive && <MapTerrain focus={terrainFocus} centerX={cx} centerY={cy} factor={factor}
              projectX={projectX} projectY={projectY} />}
            {!paused && routeTerrain && <MapTerrain {...routeTerrain} centerX={cx} centerY={cy} factor={factor}
              projectX={projectX} projectY={projectY} />}
            {ticks(cx - 400 / factor, cx + 400 / factor).map((x) => (
              <g key={x} className="map-gridline">
                <line x1={projectX(x)} y1="0" x2={projectX(x)} y2="400" />
                <text x={projectX(x) + 4} y="392">
                  {x.toLocaleString(locale)}
                </text>
              </g>
            ))}
            {ticks(cy - 200 / factor, cy + 200 / factor).map((y) => (
              <g key={y} className="map-gridline">
                <line x1="0" y1={projectY(y)} x2="800" y2={projectY(y)} />
                <text x="4" y={projectY(y) - 4}>
                  {y.toLocaleString(locale)}
                </text>
              </g>
            ))}
            {showLive && rings &&
              areas.map((a) => (
                <circle
                  key={a.id}
                  className="map-ring"
                  cx={projectX(a.x)}
                  cy={projectY(a.y)}
                  r={a.r * factor}
                >
                  <title>
                    {t("memberRadius", { name: a.name, radius: a.r.toLocaleString(locale) })}
                  </title>
                </circle>
              ))}
            {plottedLegs.map(({ points: leg, index }) => (
              <g
                key={leg[0].line}
                className="map-route"
                aria-label={route?.preview_only
                  ? t("plannedLeg", { number: (index + 1).toLocaleString(locale) })
                  : t("routeLeg", { line: leg[0].line.toLocaleString(locale) })}
              >
                <polyline
                  points={leg
                    .map((p) => `${projectX(p.x)},${projectY(p.y)}`)
                    .join(" ")}
                />
                {leg.map((p) => (
                  <circle
                    key={p.line}
                    cx={projectX(p.x)}
                    cy={projectY(p.y)}
                    r="3"
                  >
                    <title>
                      {!route?.preview_only && `${t("scriptLine", { line: p.line.toLocaleString(locale) })} · `}
                      {coordinatesLabel(p)}
                    </title>
                  </circle>
                ))}
              </g>
            ))}
            {plottedTriggers.map(({ line, point, name }) => (
              <path key={line} className="map-route-trigger" d="M 0 -6 L 6 0 L 0 6 L -6 0 Z"
                transform={`translate(${projectX(point.x)} ${projectY(point.y)})`}>
                <title>{t("walkOnPortalAt", { name, point: portalCoordinates(point) })}</title>
              </path>
            ))}
            {plottedArrivals.map(({ line, point, name }) => (
              <circle key={line} className="map-route-arrival" cx={projectX(point.x)} cy={projectY(point.y)} r="8">
                <title>{t("portalLanding", { name, point: portalCoordinates(point) })}</title>
              </circle>
            ))}
            {circle && circle.radius != null && circle.radius > 0 && <circle className="map-training-target"
              cx={projectX(circle.x)} cy={projectY(circle.y)} r={circle.radius * factor}>
              <title>{t("trainingDestinationRadius", { radius: circle.radius.toLocaleString(locale) })}</title>
            </circle>}
            {showLive && visibleLayers.flatMap((kind) =>
              (layerMarkers(kind) ?? [])
                .map((m, i) => (
                  <g
                    key={kind + i}
                    transform={`translate(${projectX(m.x)} ${projectY(m.y)})`}
                    className={`map-marker ${kind}`}
                    data-blue={kind === "drops" && m.blue === true || undefined}
                    data-estimated={kind === "players" && m.estimated === true || undefined}
                  >
                    <title>{markerTitle(kind, m)}</title>
                    {kind === "drops" ? (
                      <path d="M0 -4L4 0 0 4 -4 0Z" />
                    ) : kind === "npcs" ? (
                      <rect x="-3" y="-3" width="6" height="6" />
                    ) : kind === "party" ? (
                      <circle r="4.5" fill="none" stroke="currentColor" strokeWidth="1.5" />
                    ) : (
                      <circle r="3" />
                    )}
                    {labels && (kind === "players" || kind === "party") && (
                      <text className="map-actor-label" x="8" y="-7">{m.name}</text>
                    )}
                  </g>
                )),
            )}
            {showLive && showCharacters &&
              visible.map((m) => (
                <g
                  key={m.id}
                  transform={`translate(${projectX(visual(m).x)} ${projectY(visual(m).y)})`}
                  className={
                    m.online ? "map-character" : "map-character offline"
                  }
                >
                  <title>
                    {m.name} · {coordinatesLabel(m)}
                  </title>
                  {m.id === focus.id && <circle r="9" className="map-focus" />}
                  <circle r="4.5" />
                  {labels && (
                    <text x="8" y="-7">
                      {m.name}
                    </text>
                  )}
                </g>
              ))}
            {showLive && <MapEventPins markers={eventMarkers} selected={activeEvent} projectX={projectX} projectY={projectY}
              focus={planning ? null : centerEvent} />}
            <g className="map-waypoints" data-solved={plottedLegs.length > 0 || undefined}>
              {points.slice(1).map((point, i) => point.index === points[i].index + 1 && <line key={point.draft.id}
                x1={projectX(points[i].x)} y1={projectY(points[i].y)} x2={projectX(point.x)} y2={projectY(point.y)}
                onPointerDown={editor.current.stops.length < maxStops ? (event) => startDrag(event, undefined, point.draft.id) : undefined} />)}
              {points.map(({ x, y, draft, index }) => {
                const kind = draft.id === "start" ? "start" : draft.id === "destination" ? "destination" : "stop";
                const px = projectX(x);
                const py = projectY(y);
                return (
                  <g key={draft.id} className="map-waypoint-pin" data-kind={kind} data-route-point={draft.id}
                    transform={`translate(${px} ${py})`}
                    onPointerDown={(event) => startDrag(event, draft)}>
                    <title>{mapWaypointLabel(draft.id, index, locale)} · {coordinatesLabel({ x, y })}</title>
                    <circle r={kind === "stop" ? 8 : 7.5} />
                    {kind === "stop" && (
                      <text textAnchor="middle" dominantBaseline="central" aria-hidden="true">{index}</text>
                    )}
                  </g>
                );
              })}
              {dragPoint && <circle className="map-drag-point" cx={projectX(dragPoint.x)} cy={projectY(dragPoint.y)} r={8} />}
            </g>
            </svg>
          </div>
          {((!readableQueryData(preferences) && preferences.error) || updateLayer.error) && (
            <p role="alert"><RequestErrorText error={preferences.error || updateLayer.error} /></p>
          )}
          {showLive && !group && !nearby && frame.isError && <p role="alert"><RequestErrorText error={frame.error} /></p>}
          {updateEvents.error && <p role="alert"><RequestErrorText error={updateEvents.error} /></p>}
          <div className="actions map-pan">
            {(
              [
                ["west", -1, 0],
                ["north", 0, 1],
                ["south", 0, -1],
                ["east", 1, 0],
              ] as const
            ).map(([name, x, y]) => (
              <Button
                variant="outline"
                size="sm"
                aria-label={t("pan", { direction: t(name) })}
                key={name}
                onClick={() => pan(x, y)}
              >
                {t(name)}
              </Button>
            ))}
            <span>
              {t("centerGrid", { point: coordinatesLabel({ x: cx, y: cy }), step: tick.toLocaleString(locale) })}
            </span>
          </div>
          {showLive && eventSettings?.visible && (!eventFrame && eventFeed.error ? <p role="alert"><RequestErrorText error={eventFeed.error} /></p>
            : <MapEventList markers={eventMarkers} selected={activeEvent} focus={centerEvent}
              loading={eventFeed.isLoading} truncated={!!eventFrame?.truncated} />)}
        </div>
        {planning ? (
          <RoutePlanner
            character={focus.id}
            reporter={focus.name}
            region={focus.region}
            active={!paused}
            isActive={isActive}
            origin={origin}
            editor={editor}
            style={waypointStyle}
            setStyle={setWaypointStyle}
            walking={waypointWalking}
            allowTeleports={allowTeleports}
            caveChoices={caveChoices}
            jobFerries={jobFerries}
            clickTarget={clickTarget}
            setClickTarget={setClickTarget}
            draft={draft}
            onDraft={onDraft}
            route={route}
            fromWaypoints={preview?.source != null}
            onPreview={(next, source) => {
              setPreview(next ? { route: next, source } : null);
              setAreaSelection(null);
              if (!source && next) center("route");
            }}
            onViewArrival={(leg) => {
              inspectRouteArea(leg);
              requestAnimationFrame(() => routeAreaSelect.current?.focus());
            }}
            onFit={() => center("route")}
            onFitWaypoints={() => center("waypoints")}
            onClear={() => {
              editor.clear();
              setPreview(null);
              setAreaSelection(null);
              onDraft({ applied: "" });
              setContext(null);
            }}
            onClose={() => togglePlanner(false)}
          />
        ) : showLive ? (
          <aside className="map-controls">{layerControls}</aside>
        ) : null}
        <div className="map-below stack">
          {!planning && route && (
            <div className="row planner-closed-bar" role="status">
              <span>
                {routeText("distance", { number: Math.round(route.distance).toLocaleString(locale) })}
                {" · "}
                {formatRouteDuration(route.estimated_seconds, locale)}
                {" · "}
                {routeText(route.teleports === 1 ? "teleport" : "teleports", { number: route.teleports.toLocaleString(locale) })}
              </span>
              <div className="actions">
                <Button size="sm" variant="outline" onClick={() => center("route")}>{routeText("fit")}</Button>
                <Button size="sm" variant="outline" onClick={() => togglePlanner(true)}>
                  <RouteIcon aria-hidden="true" />
                  {routeText("routePlanner")}
                </Button>
                <Button size="sm" variant="ghost" onClick={() => { setPreview(null); setAreaSelection(null); }}>
                  {routeText("clear")}
                </Button>
              </div>
            </div>
          )}
          <div className="table-scroll">
            <table>
              <thead>
                <tr>
                  <th>{t("character")}</th>
                  <th>{t("position")}</th>
                  <th>{t("trainingCenter")}</th>
                  <th className="num">{t("radius")}</th>
                  <th>{t("updated")}</th>
                </tr>
              </thead>
              <CharacterRowGroups characters={members} columns={5} render={(c) => {
                const a = camp(c, focus);
                return (
                  <tr key={c.id}>
                    <td>
                      <Link to="/characters/$id" params={{ id: String(c.id) }}>
                        {c.name}
                      </Link>
                    </td>
                    <td className="nowrap">
                      {coordinatesLabel(c)}
                    </td>
                    <td className="nowrap">{a ? coordinatesLabel(a) : "—"}</td>
                    <td className="num">{a?.r.toLocaleString(locale) ?? "—"}</td>
                    <td className="nowrap">{relativeTime.format(-Math.max(0, at - c.received_at), "second")}</td>
                  </tr>
                );
              }} />
            </table>
          </div>
        </div>
      </div>
    </>
  );
}

const LazyWorld3dViewer = lazy(() =>
  import("./world3d/viewer").then((mod) => ({ default: mod.World3dViewer })),
);

export function CharacterMap({ member, draft, onDraft }: {
  member: Character;
  draft: MapScriptDraft;
  onDraft: (change: Partial<MapScriptDraft>) => void;
}) {
  const t = useCopy(mapCopy);
  const viewer = useMapViewer();
  const [mode, setMode] = useState<"2d" | "3d">("2d");
  const roster = useParty({ enabled: !viewer.paused && mode === "2d", refetchInterval: 10000 });
  if (!located(member)) return <p>{t("noPosition")}</p>;
  const party = readableQueryData(roster);
  const members = (party?.members ?? []).filter(located).filter((candidate) =>
    candidate.id !== member.id && candidate.server === member.server,
  );
  return (
    <div className="panel" {...viewer.activity}>
      <div className="row world3d-mode-bar">
        <div className="segmented" role="tablist" aria-label={t("viewMode")}>
          <button
            type="button"
            role="tab"
            aria-selected={mode === "2d"}
            data-selected={mode === "2d" || undefined}
            onClick={() => setMode("2d")}
          >
            {t("mapTab")}
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={mode === "3d"}
            data-selected={mode === "3d" || undefined}
            onClick={() => setMode("3d")}
          >
            {t("world3dTab")}
          </button>
        </div>
        <MapViewerSettings viewer={viewer} />
      </div>
      <div hidden={viewer.paused}>
        {mode === "2d" ? (
          <Scene key={`${member.id}/${member.server}`} focus={member}
            members={[member, ...members]} at={party?.now ?? Math.floor(Date.now() / 1000)}
            draft={draft} onDraft={onDraft} viewer={viewer} />
        ) : (
          <Suspense fallback={<p role="status">{t("loading3d")}</p>}>
            <LazyWorld3dViewer
              key={member.id}
              characterId={member.id}
              characterName={member.name}
              viewer={viewer}
            />
          </Suspense>
        )}
      </div>
    </div>
  );
}

export type MapWorkspace = {
  selected?: number;
  radarGroup?: string;
  radarSampling?: boolean;
  drafts: Record<number, MapScriptDraft>;
};

type MapWorkspaceProps = {
  workspace: MapWorkspace;
  setWorkspace: Dispatch<SetStateAction<MapWorkspace>>;
};

function RosterFocusVitals({ character }: { character: Character }) {
  const locale = useLocale();
  const t = useCopy(mapCopy);
  const stats = useCopy(overviewTileCopy);
  const labels = useCopy(characterCopy);
  const { percent } = formatStatistics(locale);
  const num = (value: unknown) => typeof value === "number" ? value.toLocaleString(locale, { maximumFractionDigits: 1 }) : "—";
  const pct = (value: unknown, max: unknown) =>
    typeof value === "number" && typeof max === "number" && max > 0 ? Math.max(0, Math.min(100, (value / max) * 100)) : 0;
  const xpPct = typeof character.xp_percent === "number" ? Math.max(0, Math.min(100, character.xp_percent)) : 0;
  return (
    <section className="roster-focus-vitals" aria-label={t("liveVitals", { name: character.name })}>
      <div className="card-label">{character.name} · {labels("levelBadge", { level: character.level.toLocaleString(locale) })}</div>
      <div className="roster-vital-bars">
        <div className="roster-vital-row">
          <span>{stats("hp_vitals")}</span>
          <div className="stat-meter" data-kind="hp">
            <span className="stat-meter-fill" style={{ width: `${pct(character.hp, character.hp_max)}%` }} aria-hidden="true" />
            <span className="stat-meter-text">{num(character.hp)} / {num(character.hp_max)}</span>
          </div>
        </div>
        <div className="roster-vital-row">
          <span>{stats("mp_vitals")}</span>
          <div className="stat-meter" data-kind="mp">
            <span className="stat-meter-fill" style={{ width: `${pct(character.mp, character.mp_max)}%` }} aria-hidden="true" />
            <span className="stat-meter-text">{num(character.mp)} / {num(character.mp_max)}</span>
          </div>
        </div>
        <div className="roster-vital-row">
          <span>{stats("xp_percent")}</span>
          <div className="stat-meter" data-kind="xp">
            <span className="stat-meter-fill" style={{ width: `${xpPct}%` }} aria-hidden="true" />
            <span className="stat-meter-text">
              {percent(character.xp_percent)}
            </span>
          </div>
        </div>
      </div>
      <dl className="kpi-grid">
        <div className="kpi" data-tone="ok">
          <dt className="kpi-label">{stats("xp_percent_per_hour")}</dt>
          <dd className="kpi-value">
            {percent(character.xp_percent_per_hour)}
          </dd>
        </div>
        <div className="kpi" data-tone="warn">
          <dt className="kpi-label">{stats("gold_per_hour")}</dt>
          <dd className="kpi-value">{num(character.gold_per_hour)}</dd>
        </div>
        <div className="kpi">
          <dt className="kpi-label">{stats("kills_per_hour")}</dt>
          <dd className="kpi-value">{num(character.kills_per_hour)}</dd>
        </div>
      </dl>
    </section>
  );
}

export function WorldMap({ character }: { character?: number }) {
  const [workspace, setWorkspace] = useState<MapWorkspace>({ selected: character, drafts: {} });
  return <FleetMap workspace={workspace} setWorkspace={setWorkspace} />;
}

export function RosterLiveMap(props: MapWorkspaceProps) {
  return <FleetMap {...props} embedded />;
}

function FleetMap({
  workspace,
  setWorkspace,
  embedded = false,
}: MapWorkspaceProps & {
  embedded?: boolean;
}) {
  const t = useCopy(mapCopy);
  const rosterText = useCopy(rosterTableCopy);
  const session = useSession();
  const { selected, drafts } = workspace;
  const [planningFor, setPlanningFor] = useState<number>();
  const viewer = useMapViewer();
  const roster = useParty({ enabled: !viewer.paused, refetchInterval: 10000 });
  const { query: organization } = useRosterOrganization(!viewer.paused);
  const party = readableQueryData(roster);
  if (!party && roster.isError && !viewer.paused) return <p role="alert"><RequestErrorText error={roster.error} /></p>;
  if (!party) return viewer.paused
    ? <div className="panel"><MapViewerSettings viewer={viewer} /></div>
    : <p role="status">{t("loading")}</p>;
  const positions = party.members.filter(located);
  const routeReporters = positions.filter((member) => member.online);
  const focus =
    selected == null ? positions[0] : positions.find((c) => c.id === selected);
  const organized = readableQueryData(organization);
  const groups = organized?.groups ?? [];
  const reporterSections = characterSections(routeReporters, organized);
  const radarGroup = groups.find(({ id }) => id === workspace.radarGroup)?.id ?? "";
  return (
    <>
      {embedded ? <h2>{t("livePanel")}</h2> : <>
        <div className="page-header">
          <div>
            <h1>{t("worldMap")}</h1>
          </div>
        </div>
      </>}
      <div className="panel" {...viewer.activity}>
        <div className="row map-toolbar-top">
          {!viewer.paused && (
            <div className="actions">
              <label className="map-inline-field">
                <span>{t(embedded ? "liveCharacter" : "focusCharacter")}</span>
                <GroupedCharacterSelect characters={positions}
                  value={focus?.id ?? ""}
                  onChange={(event) => {
                    const value = event.target.value;
                    setPlanningFor(undefined);
                    setWorkspace((previous) => ({ ...previous, selected: value ? Number(value) : undefined }));
                  }}
                >
                  {!focus && <option value="">{t("chooseCharacter")}</option>}
                </GroupedCharacterSelect>
              </label>
              {!planningFor && routeReporters.length > 1 && (
                <Menu.Root>
                  <Menu.Trigger render={<Button variant="outline" />}>
                    <RouteIcon aria-hidden="true" />
                    {t("planRoute")}
                  </Menu.Trigger>
                  <Menu.Portal>
                    <Menu.Positioner sideOffset={6} className="theme-positioner">
                      <Menu.Popup className="theme-menu" aria-label={t("planRoute")}>
                        {reporterSections.map(({ group, members }) => <Menu.Group key={group?.id ?? "ungrouped"}>
                          {(group || reporterSections.length > 1) && <Menu.GroupLabel className="character-group-label">
                            {group?.name ?? rosterText("ungrouped")}
                          </Menu.GroupLabel>}
                          {members.map(({ id, name, server }) => <Menu.Item key={id} className="theme-menu-item"
                            onClick={() => {
                              setPlanningFor(id);
                              setWorkspace((previous) => ({ ...previous, selected: id }));
                            }}>{server} · {name}</Menu.Item>)}
                        </Menu.Group>)}
                      </Menu.Popup>
                    </Menu.Positioner>
                  </Menu.Portal>
                </Menu.Root>
              )}
              {embedded && focus && (
                <>
                  <Link to="/characters/$id" params={{ id: String(focus.id) }}>
                    {t("openCharacter", { name: focus.name })}
                  </Link>
                  {canPerform(focus, "run_bot") &&
                    focus.bot_controls === true &&
                    session.data?.csrf_token &&
                    !session.data.user?.locked && (
                      <Gameplay
                        key={focus.id}
                        id={String(focus.id)}
                        character={focus}
                        csrf={session.data.csrf_token}
                        canWrite
                        variant="compact"
                      />
                    )}
                </>
              )}
            </div>
          )}
          <MapViewerSettings viewer={viewer} />
        </div>
        <div hidden={viewer.paused} className="stack">
          {focus ? (
            <>
              <Scene
                key={`${focus.id}/${focus.server}`}
                focus={focus}
                draft={drafts[focus.id] ?? { applied: "" }}
                onDraft={(change) =>
                  setWorkspace((previous) => ({
                    ...previous,
                    drafts: {
                      ...previous.drafts,
                      [focus.id]: { ...(previous.drafts[focus.id] ?? { applied: "" }), ...change },
                    },
                  }))
                }
                members={positions.filter((c) => c.server === focus.server)}
                at={party.now}
                worldEvents={!embedded}
                viewer={viewer}
                routePlanner={{ open: planningFor === focus.id, chooseReporter: routeReporters.length > 1,
                  setOpen: (open) => setPlanningFor(open ? focus.id : undefined) }}
                radar={embedded ? undefined : {
                  groups, selected: radarGroup, sampling: workspace.radarSampling === true,
                  select: (group) => setWorkspace((previous) => ({ ...previous, radarGroup: group })),
                  setSampling: (enabled) => setWorkspace((previous) => ({ ...previous, radarSampling: enabled })),
                }}
              />
              {embedded && <RosterFocusVitals character={focus} />}
            </>
          ) : (
            <p>
              {t(selected ? "noPosition" : "waiting")}
            </p>
          )}
          {Object.entries(drafts)
            .map(([id, draft]) => ({ id, text: draft.pasted || draft.applied }))
            .filter(({ id, text }) => text && !positions.some((c) => c.id === Number(id)))
            .map(({ id, text }) => (
              <details className="route-script" key={id}>
                <summary>{t("recoverDraft")}</summary>
                <label>
                  {t("draftText")}
                  <textarea readOnly value={text} rows={5} />
                </label>
              </details>
            ))}
        </div>
      </div>
    </>
  );
}
