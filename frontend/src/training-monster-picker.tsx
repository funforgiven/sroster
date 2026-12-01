import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api, type Character } from "./lib/api";
import { profileLabel } from "./native-selection";
import type { TrainingAreaTarget } from "./training-area-edit";
import { TrainingMonsterMap } from "./training-area-map";
import { RequestErrorText } from "./request-error-text";

type Location = {
  region: number; x: number; y: number; z: number | null; zone: string | null; seen_at: number | null;
  floor?: [min: number, max: number] | null;
  spawn_id?: number;
};
type Source = "sightings" | "spawns";
type Species = { model: number; name: string; area_count: number };
type Catalog = { status: "ready" | "unavailable"; monsters: Species[]; areas: Location[];
  previous_offset: number | null; next_offset: number | null; source?: Source; spawn_catalog?: boolean };
export type MonsterAreaTarget = TrainingAreaTarget & { area: NonNullable<TrainingAreaTarget["area"]> };

function locationKey(area: Location) {
  if (area.spawn_id != null) return `spawn-${area.spawn_id}`;
  return JSON.stringify([area.region, area.x, area.y, area.z, area.seen_at]);
}

function locationLabel(area: Location) {
  const region = area.zone ? `${area.zone} (${area.region})` : `Region ${area.region}`;
  const height = area.region < 0x8000 ? "" : area.z == null ? " · Height unavailable" : ` · Z ${area.z}`;
  const spawn = area.spawn_id == null ? "" : ` · #${area.spawn_id}`;
  return `${region} · ${area.x.toFixed(1)}, ${area.y.toFixed(1)}${height}${spawn}`;
}

function previewLocations(selected: Location, areas: Location[]) {
  if (selected.region < 0x8000) return areas.filter((area) => area.region === selected.region);
  const floor = selected.floor;
  if (!floor) return [selected];
  return areas.filter((area) => area.region === selected.region && area.floor?.[0] === floor[0] && area.floor?.[1] === floor[1]);
}

export function TrainingMonsterPicker({ id, character, target, current, onPick, onClose }: {
  id: string; character: Character; target: MonsterAreaTarget; current: boolean;
  onPick: (target: TrainingAreaTarget) => void; onClose: () => void;
}) {
  const [level, setLevel] = useState(String(character.level));
  const [model, setModel] = useState("");
  const [area, setArea] = useState("");
  const [offset, setOffset] = useState(0);
  const [source, setSource] = useState<Source>();
  const numericLevel = Number(level);
  const validLevel = Number.isInteger(numericLevel) && numericLevel >= 1 && numericLevel <= 255;
  const requestedSource = source ?? "preferred";
  const filter = new URLSearchParams({ level: String(numericLevel), source: requestedSource });
  if (model) filter.set("model", model);
  if (offset) filter.set("offset", String(offset));
  const query = useQuery({
    queryKey: ["training", id, "monster-areas", numericLevel, model, offset, requestedSource],
    meta: { characterAccess: true },
    enabled: validLevel && current,
    queryFn: ({ signal }) => api<Catalog>(`/api/characters/${encodeURIComponent(id)}/training/monster-areas?${filter}`, { signal }),
    placeholderData: (previous, request) => request?.queryKey[1] === id && request.queryKey[3] === numericLevel
      && request.queryKey[6] === requestedSource
      ? previous : undefined,
  });
  const data = query.error || !current ? undefined : query.data;
  const activeSource = source ?? data?.source ?? "sightings";
  const monsters = data?.monsters ?? [];
  const areas = query.isPlaceholderData ? [] : data?.areas ?? [];
  const monster = monsters.find((entry) => String(entry.model) === model);
  const selected = areas.find((entry) => locationKey(entry) === area);
  const useHeight = selected?.z
    ?? (selected && selected.region < 0x8000 && selected.region === target.area.region ? target.area.z : null);

  function changeLevel(value: string) {
    setLevel(value);
    setModel("");
    changePage(0);
  }

  function changePage(value: number) {
    setOffset(value);
    setArea("");
  }

  return <section className="stack" aria-label="Choose a monster location">
    <h3>Choose monster for {target.area.name}</h3>
    <p>{profileLabel(target.profile)} · {character.name}</p>
    <div className="actions">
      <label>Level <input type="number" min={1} max={255} step={1} value={level} autoFocus disabled={!current}
        onChange={(event) => changeLevel(event.target.value)} /></label>
      <Button type="button" variant="outline" disabled={!current || numericLevel === character.level}
        onClick={() => changeLevel(String(character.level))}>Current level</Button>
      {(source || data?.spawn_catalog) && <label>Locations <select value={activeSource} disabled={!current}
        onChange={(event) => {
          setSource(event.target.value === "spawns" ? "spawns" : "sightings");
          setModel("");
          changePage(0);
        }}>
        <option value="spawns">Server spawn locations</option>
        <option value="sightings">Observed sightings</option>
      </select></label>}
      <label>Monster <select disabled={!monsters.length} value={monster ? model : ""} onChange={(event) => {
        setModel(event.target.value);
        changePage(0);
      }}>
        <option value="">Choose a monster</option>
        {monsters.map((entry) => <option key={entry.model} value={entry.model}>
          {entry.name} · #{entry.model} · {entry.area_count} {entry.area_count === 1 ? "area" : "areas"}
        </option>)}
      </select></label>
      <label>Area <select disabled={!monster || !areas.length} value={selected ? area : ""} onChange={(event) => setArea(event.target.value)}>
        <option value="">Choose a location</option>
        {areas.map((entry) => <option key={locationKey(entry)} value={locationKey(entry)}>{locationLabel(entry)}</option>)}
      </select></label>
    </div>
    {monster && (offset > 0 || data?.next_offset != null) && <nav className="actions" aria-label="Observed location pages">
      <Button type="button" variant="outline" disabled={data?.previous_offset == null || query.isPlaceholderData}
        onClick={() => { if (data?.previous_offset != null) changePage(data.previous_offset); }}>Previous areas</Button>
      <Button type="button" variant="outline" disabled={data?.next_offset == null || query.isPlaceholderData}
        onClick={() => { if (data?.next_offset != null) changePage(data.next_offset); }}>Next areas</Button>
    </nav>}
    {!current ? <p role="status">The active profile or area changed. Choose the saved area again.</p>
      : !validLevel ? <p>Enter a whole level from 1 to 255.</p>
      : query.error ? <p role="alert"><RequestErrorText error={query.error} /></p>
      : query.isPending || query.isPlaceholderData ? <p role="status">Loading monster locations…</p>
      : data?.status === "unavailable" ? <p>{activeSource === "spawns" ? "The server spawn catalog is unavailable."
        : "Monster locations are unavailable from the scoped phBot reporters."}</p>
      : !model && monsters.length === 0 ? <p>{activeSource === "spawns" ? `No spawn locations for monsters at level ${numericLevel}.`
        : `No locations observed for monsters at level ${numericLevel}.`}</p>
      : monster && areas.length === 0 ? <p>{activeSource === "spawns" ? "No spawn locations on this page."
        : "This monster has no recent locations in the available reports."}</p> : null}
    {monster && selected && <>
      <p>{locationLabel(selected)}
        {selected.seen_at != null && ` · Seen ${new Date(selected.seen_at * 1000).toLocaleString()}`}</p>
      <TrainingMonsterMap key={locationKey(selected)} center={selected} name={monster.name} level={numericLevel}
        source={activeSource} locations={previewLocations(selected, areas)} radius={target.area.radius} pickup={target.area.pick_radius} />
      {useHeight == null && <p>phBot did not report a height here. Enter Z in the area editor before saving.</p>}
    </>}
    <div className="actions">
      <Button type="button" disabled={!current || !selected || !monster} onClick={() => {
        if (current && selected && monster) onPick({ ...target, position: {
          region: selected.region, x: selected.x, y: selected.y, z: useHeight,
        } });
      }}>Use location</Button>
      <Button type="button" variant="outline" onClick={onClose}>Cancel</Button>
    </div>
  </section>;
}
