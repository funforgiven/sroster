import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api, type Character } from "./lib/api";
import { MapTerrain } from "./map-terrain";

type Position = { region: number; x: number; y: number; z?: number | null };
type Monster = { name: string; model?: number | null; level?: number | null };
type Sighting = Monster & Position & { in_radius: boolean | null; spawn_id?: number };
type Species = Monster & { nearby: number; in_radius: number | null };
type MonsterOverlay = {
  nearby: number; in_radius: number | null; unknown_floor?: number; total?: number;
  species: Species[]; sightings: Sighting[];
};
type Preview = {
  area: string;
  center: Position | null;
  live: Position | null;
  live_on_map?: boolean;
  radius: number | null;
  pick_radius: number | null;
  monsters: MonsterOverlay | null;
  spawn_catalog?: boolean;
  spawns?: MonsterOverlay | null;
};

function identity(monster: Monster, useModel = true) {
  return JSON.stringify([(useModel ? monster.model : null) ?? monster.name, monster.level ?? null]);
}

function monsterLabel(monster: Monster) {
  return monster.level == null ? monster.name : `${monster.name} · Level ${monster.level}`;
}

function PreviewMap({ preview, source, terrain }: {
  preview: Preview;
  source?: "sightings" | "spawns";
  terrain?: { id: number; server: string; profile: string };
}) {
  const [scale, setScale] = useState(1);
  const [hovered, setHovered] = useState<string>();
  const [focused, setFocused] = useState<string>();
  const [selected, setSelected] = useState<string>();
  const { area, center, live, live_on_map, radius, pick_radius: pickup, monsters } = preview;
  if (!center) return <p role="status">This area has no saved map position.</p>;
  const reported = (live_on_map ?? (live?.region === center.region)) ? live : null;
  const sightings = monsters?.sightings ?? [];
  const unknownFloor = monsters?.unknown_floor ?? 0;
  const floorLabel = source === "spawns" ? "spawn location" : "sighting";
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
  const farthest = Math.max(35, radius ?? 0, pickup ?? 0, ...[...sightings, ...(reported ? [reported] : [])]
    .map((point) => Math.hypot(point.x - center.x, point.y - center.y)));
  const factor = (145 / farthest) * scale;
  const projectX = (x: number) => 300 + (x - center.x) * factor;
  const projectY = (y: number) => 170 - (y - center.y) * factor;

  return <div className="training-area-map">
    <div className="stack">
      <div className="actions" role="group" aria-label="Training map controls">
        <span>Region {center.region}</span>
        <Button type="button" size="sm" variant="outline" disabled={scale >= 8}
          onClick={() => setScale((last) => Math.min(8, last * 1.5))}>Zoom in</Button>
        <Button type="button" size="sm" variant="outline" disabled={scale <= 0.5}
          onClick={() => setScale((last) => Math.max(0.5, last / 1.5))}>Zoom out</Button>
        <Button type="button" size="sm" variant="outline" disabled={scale === 1}
          onClick={() => setScale(1)}>Fit area</Button>
      </div>
      <div className="map-canvas">
        <svg viewBox="0 0 600 340" role="img" aria-label={source === "spawns" ? `Server spawn locations for ${area}`
          : source === "sightings" ? `Observed positions near ${area}` : `Saved geometry and live sightings around ${area}`}>
          {terrain && <MapTerrain focus={{ id: terrain.id, server: terrain.server, ...center }}
            source={{ kind: "training", profile: terrain.profile, area }} size={[600, 340]}
            centerX={center.x} centerY={center.y} factor={factor} projectX={projectX} projectY={projectY} />}
          <path d="M 0 170 H 600 M 300 0 V 340" className="training-map-grid" aria-hidden="true" />
          {radius !== null && <circle className="map-ring" cx={300} cy={170} r={radius * factor}>
            <title>Attack radius {radius}</title>
          </circle>}
          {pickup !== null && pickup > 0 && <circle className="training-map-pickup" cx={300} cy={170} r={pickup * factor}>
            <title>Pickup radius {pickup}</title>
          </circle>}
          <path className="training-map-center" d="M 296 170 H 304 M 300 166 V 174">
            <title>{terrain ? "Saved area center" : "Selected location"}</title>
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
            <title>Current character position</title>
          </circle>}
        </svg>
      </div>
      <p>Solid ring is the attack radius. Dashed ring is the pickup radius.
        {reported && ` Character position ${reported.x.toFixed(1)}, ${reported.y.toFixed(1)}.`}</p>
    </div>
    <aside className="stack" aria-label={source === "spawns" ? "Spawn locations" : "Monster sightings"}>
      <h4>{source === "spawns" ? "Server spawn locations" : source === "sightings" ? "Recent sightings" : "Monsters here"}</h4>
      {monsters === null ? <p>{source === "spawns" ? "Spawn locations are unavailable for this area."
        : "Fresh sightings are unavailable for this area."}</p> : <>
        <p>{monsters.in_radius !== null && `${monsters.in_radius} in attack radius · `}
          {monsters.nearby} {source ? "locations shown on this map" : "reported nearby"}</p>
        {monsters.total != null && monsters.total > monsters.nearby && (
          <p>Showing the nearest {monsters.nearby} of {monsters.total} spawn locations.</p>
        )}
        {unknownFloor > 0 && <p>{unknownFloor} {floorLabel}{unknownFloor === 1 ? "" : "s"} with an unknown floor.</p>}
        {species.length > 0 && <ul className="training-map-species">
          {species.map((row) => {
            const key = identity(row);
            return <li key={key}><Button type="button" size="sm" variant="outline" aria-pressed={selected === key}
              onPointerEnter={() => setHovered(key)} onPointerLeave={() => setHovered(undefined)}
              onFocus={() => setFocused(key)} onBlur={() => setFocused(undefined)}
              onClick={() => setSelected(selected === key ? undefined : key)}>
              {displayName(row)} · {row.nearby}{row.in_radius !== null && ` (${row.in_radius} inside)`}
            </Button></li>;
          })}
        </ul>}
      </>}
    </aside>
  </div>;
}

export function TrainingMonsterMap({ center, name, level, locations, radius, pickup, source }: {
  center: Position; name: string; level: number; locations: Position[]; radius: number | null; pickup: number | null;
  source: "sightings" | "spawns";
}) {
  const sightings = locations.filter((point) => point.region === center.region).map((point) => ({ ...point, name, level,
    in_radius: radius === null ? null : Math.hypot(point.x - center.x, point.y - center.y) <= radius,
  }));
  const inside = radius === null ? null : sightings.filter((point) => point.in_radius).length;
  return <PreviewMap source={source} preview={{ area: name, center, live: null, radius, pick_radius: pickup,
    monsters: { nearby: sightings.length, in_radius: inside, species: [], sightings } }} />;
}

export function TrainingAreaMap({ id, character, profile, area, sampledAt }: {
  id: string; character: Character; profile: string; area: string; sampledAt: number | null;
}) {
  const [layer, setLayer] = useState<"sightings" | "spawns">("sightings");
  const query = useQuery({
    meta: { characterAccess: true },
    queryKey: ["training", id, "area-map", profile, area, sampledAt, character.online],
    queryFn: ({ signal }) => api<Preview>(
      `/api/characters/${encodeURIComponent(id)}/training/area-map?${new URLSearchParams({
        profile, area, include_spawns: "true",
      })}`, { signal }),
    refetchInterval: character.online ? 5000 : false,
  });
  const showSpawns = layer === "spawns" && query.data?.spawn_catalog;
  const display = query.data && { ...query.data, live: character.online ? query.data.live : null,
    monsters: showSpawns ? query.data.spawns ?? null : character.online ? query.data.monsters : null };
  return <section className="stack" aria-label="Saved training area map">
    <h3>{area} on the map</h3>
    {query.data?.spawn_catalog && !query.error && (
      <label>Monster layer <select value={layer} onChange={(event) => setLayer(event.target.value === "spawns" ? "spawns" : "sightings")}>
        <option value="sightings">Nearby sightings</option>
        <option value="spawns">Server spawn locations</option>
      </select></label>
    )}
    {query.error ? <p role="alert">{query.error.message}</p>
      : display ? <PreviewMap key={JSON.stringify([profile, area])} preview={display}
        source={showSpawns ? "spawns" : undefined}
        terrain={{ id: character.id, server: character.server, profile }} />
        : <p role="status">Loading area map…</p>}
  </section>;
}
