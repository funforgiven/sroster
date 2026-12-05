import { useEffect, useRef, useState, type PointerEvent } from "react";
import { useQuery } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { readableQueryData, api, ApiError, type Character } from "./lib/api";
import { useLiveView } from "./lib/live-views";
import { panOffset, savedAreaGeometryKey, screenToSvg, wheelDeltaY, wheelZoom } from "./lib/map-coordinates";
import { useCopy, useLocale } from "./lib/locale";
import { trainingAreaCopy, trainingCoordinate } from "./lib/training-area-copy";
import { useSession } from "./lib/session";
import { MapTerrain, type MapTerrainSource } from "./map-terrain";
import { RequestErrorText } from "./request-error-text";

type Position = { region: number; x: number; y: number; z?: number | null };
type Monster = { name: string; model?: number | null; level?: number | null };
type Sighting = Monster & Position & { in_radius: boolean | null; spawn_id?: number };
type Species = Monster & { nearby: number; in_radius: number | null };
type MonsterOverlay = {
  nearby: number; in_radius: number | null; unknown_floor?: number; total?: number;
  species: Species[]; sightings: Sighting[];
};
type Preview = {
  profile?: string;
  area: string;
  geometry_revision?: string;
  center: Position | null;
  live: Position | null;
  live_on_map?: boolean;
  radius: number | null;
  pick_radius: number | null;
  monsters: MonsterOverlay | null;
  spawn_catalog?: boolean;
  spawns?: MonsterOverlay | null;
};
type PreviewTerrain = { id: number; server: string; source: Extract<MapTerrainSource, { kind: "training" | "monster" }> };

function identity(monster: Monster, useModel = true) {
  return JSON.stringify([(useModel ? monster.model : null) ?? monster.name, monster.level ?? null]);
}

function PreviewMap({ preview, source, terrain, layerPending, layerError }: {
  preview: Preview;
  source?: "sightings" | "spawns";
  terrain?: PreviewTerrain;
  layerPending?: boolean;
  layerError?: Error | null;
}) {
  const t = useCopy(trainingAreaCopy);
  const locale = useLocale();
  const n = (value: number) => trainingCoordinate(value, locale);
  const monsterLabel = (monster: Monster) => monster.level == null ? monster.name :
    `${monster.name} · ${t("speciesLevel", { level: n(monster.level) })}`;
  const [scale, setScale] = useState(1);
  const [offset, setOffset] = useState({ x: 0, y: 0 });
  const [panning, setPanning] = useState(false);
  const [hovered, setHovered] = useState<string>();
  const [focused, setFocused] = useState<string>();
  const [selected, setSelected] = useState<string>();
  const svgRef = useRef<SVGSVGElement>(null);
  const panDrag = useRef<{
    pointer: number;
    x: number;
    y: number;
    startSvg: { x: number; y: number };
    startOffset: { x: number; y: number };
    factor: number;
    project: (x: number, y: number) => { x: number; y: number };
    captured: boolean;
  } | null>(null);
  const { area, center, live, live_on_map, radius, pick_radius: pickup, monsters } = preview;
  const reported = center && (live_on_map ?? (live?.region === center.region)) ? live : null;
  const sightings = monsters?.sightings ?? [];
  const farthest = center
    ? Math.max(35, radius ?? 0, pickup ?? 0, ...[...sightings, ...(reported ? [reported] : [])]
      .map((point) => Math.hypot(point.x - center.x, point.y - center.y)))
    : 35;
  const [fitDistance, setFitDistance] = useState(farthest);
  const baseFactor = 145 / (terrain ? fitDistance : farthest);
  const wheelState = useRef({ scale, offset, baseFactor });
  wheelState.current = { scale, offset, baseFactor };
  const hasCenter = center !== null;
  useEffect(() => {
    const svg = svgRef.current;
    if (!svg) return;
    const onWheel = (event: WheelEvent) => {
      event.preventDefault();
      if (panDrag.current) return;
      const project = screenToSvg(svg);
      if (!project) return;
      const cursor = project(event.clientX, event.clientY);
      const current = wheelState.current;
      const next = wheelZoom(
        { scale: current.scale, offset: current.offset },
        wheelDeltaY(event.deltaY, event.deltaMode),
        cursor,
        { x: 300, y: 170 },
        current.baseFactor,
        { min: 0.5, max: 8 },
      );
      if (next.scale !== current.scale || next.offset.x !== current.offset.x || next.offset.y !== current.offset.y) {
        wheelState.current = { ...current, scale: next.scale, offset: next.offset };
        setScale(next.scale);
        setOffset(next.offset);
      }
    };
    svg.addEventListener("wheel", onWheel, { passive: false });
    return () => svg.removeEventListener("wheel", onWheel);
  }, [hasCenter]);
  if (!center) return <p role="status">{t("mapEmpty")}</p>;
  const unknownFloor = monsters?.unknown_floor ?? 0;
  const species = monsters?.species ?? [];
  const hasModelGroups = species.some((row) => row.model != null);
  const highlight = [hovered, focused, selected].find((key) => key && species.some((row) => identity(row) === key));
  const labels = new Set<string>();
  const repeatedLabels = new Set<string>();
  for (const row of species) {
    const label = monsterLabel(row);
    if (labels.has(label)) repeatedLabels.add(label);
    labels.add(label);
  }
  function displayName(monster: Monster) {
    const label = monsterLabel(monster);
    return monster.model != null && repeatedLabels.has(label) ? `${label} · #${monster.model}` : label;
  }
  const factor = baseFactor * scale;
  const cx = center.x + offset.x;
  const cy = center.y + offset.y;
  const projectX = (x: number) => 300 + (x - cx) * factor;
  const projectY = (y: number) => 170 - (y - cy) * factor;
  const centerPx = projectX(center.x);
  const centerPy = projectY(center.y);

  function startPan(event: PointerEvent<SVGSVGElement>) {
    if (!event.isPrimary || event.button !== 0) return;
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

  function movePan(event: PointerEvent<SVGSVGElement>) {
    const active = panDrag.current;
    if (active?.pointer !== event.pointerId) return;
    if (event.pointerType === "mouse" && (event.buttons & 1) === 0) {
      panDrag.current = null;
      setPanning(false);
      return;
    }
    if (!active.captured) {
      if (Math.hypot(active.x - event.clientX, active.y - event.clientY) < 4) return;
      active.captured = true;
      setPanning(true);
      event.currentTarget.setPointerCapture(event.pointerId);
    }
    const point = active.project(event.clientX, event.clientY);
    setOffset(panOffset(active.startOffset, point.x - active.startSvg.x, point.y - active.startSvg.y, active.factor));
  }

  function endPan(event: PointerEvent<SVGSVGElement>) {
    if (panDrag.current?.pointer !== event.pointerId) return;
    panDrag.current = null;
    setPanning(false);
  }

  return <div className="training-area-map">
    <div className="stack">
      <div className="actions" role="group" aria-label={t("mapControls")}>
        <span>{t("regionId", { id: String(center.region) })}</span>
        <Button type="button" size="sm" variant="outline" disabled={scale >= 8}
          onClick={() => setScale((last) => Math.min(8, last * 1.5))}>{t("zoomIn")}</Button>
        <Button type="button" size="sm" variant="outline" disabled={scale <= 0.5}
          onClick={() => setScale((last) => Math.max(0.5, last / 1.5))}>{t("zoomOut")}</Button>
        <Button type="button" size="sm" variant="outline"
          disabled={scale === 1 && offset.x === 0 && offset.y === 0 && (!terrain || fitDistance === farthest)}
          onClick={() => { setFitDistance(farthest); setScale(1); setOffset({ x: 0, y: 0 }); }}>{t("fit")}</Button>
      </div>
      <div className="map-canvas">
        <svg ref={svgRef} viewBox="0 0 600 340" role="img"
          className={panning ? "map-panning" : "map-interactive"}
          onPointerDown={startPan}
          onPointerMove={movePan}
          onPointerUp={endPan}
          onPointerCancel={() => { panDrag.current = null; setPanning(false); }}
          onPointerLeave={(event) => { if (panDrag.current?.pointer === event.pointerId && !panDrag.current.captured) panDrag.current = null; }}
          onLostPointerCapture={() => { panDrag.current = null; setPanning(false); }}
          aria-label={t(source === "spawns" ? "spawnMap" : source === "sightings" ? "sightingMap" : "geometryMap", { name: area })}>
          {terrain && <MapTerrain focus={{ id: terrain.id, server: terrain.server, ...center }}
            source={terrain.source} size={[600, 340]}
            centerX={cx} centerY={cy} factor={factor} projectX={projectX} projectY={projectY} />}
          <path d={`M 0 ${centerPy} H 600 M ${centerPx} 0 V 340`} className="training-map-grid" aria-hidden="true" />
          {radius !== null && <circle className="map-ring" cx={centerPx} cy={centerPy} r={radius * factor}>
            <title>{t("radiusValue", { radius: n(radius) })}</title>
          </circle>}
          {pickup !== null && pickup > 0 && <circle className="training-map-pickup" cx={centerPx} cy={centerPy} r={pickup * factor}>
            <title>{t("pickupValue", { radius: n(pickup) })}</title>
          </circle>}
          <path className="training-map-center" d={`M ${centerPx - 4} ${centerPy} H ${centerPx + 4} M ${centerPx} ${centerPy - 4} V ${centerPy + 4}`}>
            <title>{t(terrain?.source.kind === "training" ? "savedCenter" : "selectedLocation")}</title>
          </path>
          {sightings.map((marker, index) => {
            const active = !highlight || identity(marker, hasModelGroups) === highlight;
            return <circle key={marker.spawn_id ?? index} cx={projectX(marker.x)} cy={projectY(marker.y)}
              r={highlight && active ? 5 : 3} opacity={active ? 1 : 0.25}
              className={marker.in_radius ? "training-map-inside" : "training-map-sighting"}>
              <title>{displayName(marker)}</title>
            </circle>;
          })}
          {reported && <circle cx={projectX(reported.x)} cy={projectY(reported.y)} r={5} className="training-map-live">
            <title>{t("currentPosition")}</title>
          </circle>}
        </svg>
      </div>
      <p>{t("legend")}
        {reported && <> {t("positionXY", { x: trainingCoordinate(reported.x, locale, 1), y: trainingCoordinate(reported.y, locale, 1) })}</>}</p>
    </div>
    <aside className="stack" aria-label={t(source === "spawns" ? "spawnLocations" : "sightings")}>
      <h4>{t(source === "spawns" ? "spawnLocations" : source === "sightings" ? "nearbySightings" : "monstersHere")}</h4>
      {layerPending ? <p role="status">{t("loadingSpawns")}</p>
        : layerError ? <p role="alert"><RequestErrorText error={layerError} /></p>
        : monsters === null ? <p>{t(source === "spawns" ? "noSpawns" : "noSightings")}</p> : <>
        <p>{monsters.in_radius !== null && <> {t("inRadius", { count: n(monsters.in_radius) })} · </>}
          {t(source ? "locationsShown" : "reportedNearby", { count: n(monsters.nearby) })}</p>
        {monsters.total != null && monsters.total > monsters.nearby && (
          <p>{t("nearest", { count: n(monsters.nearby), total: n(monsters.total) })}</p>
        )}
        {unknownFloor > 0 && <p>{t(source === "spawns" ? "unknownSpawnFloor" : "unknownSightingFloor", { count: n(unknownFloor) })}</p>}
        {species.length > 0 && <ul className="training-map-species">
          {species.map((row) => {
            const key = identity(row);
            return <li key={key}><Button type="button" size="sm" variant="outline" aria-pressed={selected === key}
              onPointerEnter={() => setHovered(key)} onPointerLeave={() => setHovered(undefined)}
              onFocus={() => setFocused(key)} onBlur={() => setFocused(undefined)}
              onClick={() => setSelected(selected === key ? undefined : key)}>
              {displayName(row)} · {n(row.nearby)}{row.in_radius !== null && ` (${t("inside", { count: n(row.in_radius) })})`}
            </Button></li>;
          })}
        </ul>}
      </>}
    </aside>
  </div>;
}

export function TrainingMonsterMap({ center, name, level, locations, radius, pickup, source, terrain }: {
  center: Position; name: string; level: number; locations: Position[]; radius: number | null; pickup: number | null;
  source: "sightings" | "spawns";
  terrain?: PreviewTerrain;
}) {
  const sightings = locations.map((point) => ({ ...point, name, level,
    in_radius: radius === null ? null : Math.hypot(point.x - center.x, point.y - center.y) <= radius,
  }));
  const inside = radius === null ? null : sightings.filter((point) => point.in_radius).length;
  return <PreviewMap source={source} terrain={terrain} preview={{ area: name, center, live: null, radius, pick_radius: pickup,
    monsters: { nearby: sightings.length, in_radius: inside, species: [], sightings } }} />;
}

export function TrainingAreaMap({ id, character, profile, area }: {
  id: string; character: Character; profile: string; area: string;
}) {
  const t = useCopy(trainingAreaCopy);
  const scope = useSession(false).data?.cache_scope ?? null;
  const [layer, setLayer] = useState<"sightings" | "spawns">("sightings");
  const queryKey = ["training", id, "area-map", profile, area, scope];
  const live = useLiveView({ topic: "training_area_map", character: character.id, selection: { profile, area } },
    queryKey, true);
  const path = `/api/characters/${encodeURIComponent(id)}/training/area-map`;
  const query = useQuery({
    meta: { characterAccess: true },
    queryKey,
    queryFn: ({ signal }) => api<Preview>(`${path}?${new URLSearchParams({ profile, area })}`, { signal, cacheScope: scope }),
    refetchInterval: live ? false : 5000,
  });
  const saved = readableQueryData(query);
  const geometry = saved && savedAreaGeometryKey(saved);
  const viewingSpawns = layer === "spawns";
  const showSpawns = viewingSpawns && !!saved?.center && saved.spawn_catalog === true;
  const spawnParams = new URLSearchParams({ profile, area, include_spawns: "true" });
  if (saved?.geometry_revision) spawnParams.set("geometry_revision", saved.geometry_revision);
  const spawns = useQuery({
    meta: { characterAccess: true },
    queryKey: ["training", id, "area-spawns", profile, area, scope, geometry],
    queryFn: ({ signal }) => api<Preview>(`${path}?${spawnParams}`, { signal, cacheScope: scope }),
    enabled: showSpawns,
  });
  const spawnData = readableQueryData(spawns);
  const matches = !!spawnData && spawnData.profile === profile && spawnData.area === area
    && savedAreaGeometryKey(spawnData) === geometry;
  const superseded = showSpawns && (spawns.error instanceof ApiError && spawns.error.status === 409
    || !!spawnData && !matches);
  const refresh = query.refetch;
  useEffect(() => {
    if (superseded) void refresh({ cancelRefetch: false });
  }, [geometry, refresh, superseded]);
  const serverSpawns = showSpawns && matches ? spawnData.spawns ?? null : null;
  const nearbySightings = character.online ? saved?.monsters ?? null : null;
  const display = saved && { ...saved, live: character.online ? saved.live : null,
    monsters: viewingSpawns ? serverSpawns : nearbySightings };
  return <section className="panel stack training-area-map-card" aria-label={t("savedMap")}>
    <h3>{t("onMap", { name: area })}</h3>
    {saved?.center && (saved.spawn_catalog || viewingSpawns) && <div className="actions">
      <div className="segmented" role="group" aria-label={t("monsterLayer")}>
        <button type="button" aria-pressed={!viewingSpawns} onClick={() => setLayer("sightings")}>{t("nearbySightings")}</button>
        <button type="button" aria-pressed={viewingSpawns} onClick={() => setLayer("spawns")}>{t("spawnLocations")}</button>
      </div>
    </div>}
    {!saved && query.error ? <p role="alert"><RequestErrorText error={query.error} /></p>
      : display ? <PreviewMap key={JSON.stringify([scope, id, profile, area, geometry])} preview={display}
        source={viewingSpawns ? "spawns" : undefined}
        layerPending={showSpawns && (spawns.isPending || superseded && (query.isFetching || spawns.isFetching))}
        layerError={showSpawns && !spawnData ? spawns.error : null}
        terrain={{ id: character.id, server: character.server,
          source: { kind: "training", profile, area, geometryRevision: saved?.geometry_revision } }} />
        : <p role="status">{t("loadingMap")}</p>}
  </section>;
}
