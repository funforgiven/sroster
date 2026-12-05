import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { readableQueryData, api, type Character } from "./lib/api";
import { copyFor, useCopy, useLocale, type Locale } from "./lib/locale";
import { trainingAreaCopy, trainingCoordinate } from "./lib/training-area-copy";
import { profileLabel } from "./native-selection";
import type { TrainingAreaTarget } from "./training-area-edit";
import { inMapArea } from "./lib/map-coordinates";
import type { MonsterTerrain } from "./map-terrain";
import { TrainingMonsterMap } from "./training-area-map";
import { RequestErrorText } from "./request-error-text";

type Location = {
  region: number; x: number; y: number; z: number | null; zone: string | null; seen_at: number | null;
  floor?: [min: number, max: number] | null;
  spawn_id?: number;
  sighting_id?: string;
};
type Source = "sightings" | "spawns";
type Species = { model: number; name: string; area_count: number };
type Catalog = { status: "ready" | "unavailable"; monsters: Species[]; areas: Location[];
  previous_offset: number | null; next_offset: number | null; source?: Source; spawn_catalog?: boolean };
export type MonsterAreaTarget = TrainingAreaTarget & { area: NonNullable<TrainingAreaTarget["area"]> };

function locationKey(area: Location) {
  return JSON.stringify([area.spawn_id ?? area.sighting_id, area.region, area.x, area.y, area.z, area.seen_at]);
}

function locationLabel(area: Location, locale: Locale) {
  const t = copyFor(trainingAreaCopy, locale);
  const region = area.zone ? `${area.zone} (${area.region})` : t("regionId", { id: String(area.region) });
  const height = area.region < 0x8000 ? "" : ` · ${area.z == null ? t("unknownHeight") : `Z ${trainingCoordinate(area.z, locale)}`}`;
  const spawn = area.spawn_id == null ? "" : ` · #${area.spawn_id}`;
  const n = (value: number) => value.toLocaleString(locale, { minimumFractionDigits: 1, maximumFractionDigits: 1 });
  return `${region} · X ${n(area.x)} · Y ${n(area.y)}${height}${spawn}`;
}

function previewLocations(selected: Location, areas: Location[]) {
  if (selected.region < 0x8000) return areas.filter((area) => inMapArea(selected, area));
  const floor = selected.floor;
  if (!floor) return [selected];
  return areas.filter((area) => area.region === selected.region && area.floor?.[0] === floor[0] && area.floor?.[1] === floor[1]);
}

export function TrainingMonsterPicker({ id, character, target, current, onPick, onClose }: {
  id: string; character: Character; target: MonsterAreaTarget; current: boolean;
  onPick: (target: TrainingAreaTarget) => void; onClose: () => void;
}) {
  const t = useCopy(trainingAreaCopy);
  const locale = useLocale();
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
  const data = current ? readableQueryData(query) : undefined;
  const activeSource = source ?? data?.source ?? "sightings";
  const monsters = data?.monsters ?? [];
  const areas = query.isPlaceholderData ? [] : data?.areas ?? [];
  const monster = monsters.find((entry) => String(entry.model) === model);
  const selected = areas.find((entry) => locationKey(entry) === area);
  const terrainSource: MonsterTerrain | undefined = selected && monster
    ? activeSource === "spawns" && selected.spawn_id != null
      ? { kind: "monster", source: "spawns", level: numericLevel, model: monster.model, location: String(selected.spawn_id) }
      : activeSource === "sightings" && selected.sighting_id && selected.seen_at != null
        ? { kind: "monster", source: "sightings", level: numericLevel, model: monster.model,
          location: selected.sighting_id, seenAt: selected.seen_at }
        : undefined
    : undefined;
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

  return <section className="stack" aria-label={t("pickLocation")}>
    <h3>{t("monsterFor", { name: target.area.name })}</h3>
    <p>{profileLabel(target.profile, locale)} · {character.name}</p>
    <div className="actions">
      <label>{t("level")} <input type="number" min={1} max={255} step={1} value={level} autoFocus disabled={!current}
        onChange={(event) => changeLevel(event.target.value)} /></label>
      <Button type="button" variant="outline" disabled={!current || numericLevel === character.level}
        onClick={() => changeLevel(String(character.level))}>{t("currentLevel")}</Button>
      {(source || data?.spawn_catalog) && <label>{t("locations")} <select value={activeSource} disabled={!current}
        onChange={(event) => {
          setSource(event.target.value === "spawns" ? "spawns" : "sightings");
          setModel("");
          changePage(0);
        }}>
        <option value="spawns">{t("spawnLocations")}</option>
        <option value="sightings">{t("sightings")}</option>
      </select></label>}
      <label>{t("monster")} <select disabled={!monsters.length} value={monster ? model : ""} onChange={(event) => {
        setModel(event.target.value);
        changePage(0);
      }}>
        <option value="">{t("chooseMonster")}</option>
        {monsters.map((entry) => <option key={entry.model} value={entry.model}>
          {entry.name} · #{entry.model} · {t(entry.area_count === 1 ? "oneArea" : "manyAreas", { count: entry.area_count.toLocaleString(locale) })}
        </option>)}
      </select></label>
      <label>{t("area")} <select disabled={!monster || !areas.length} value={selected ? area : ""} onChange={(event) => setArea(event.target.value)}>
        <option value="">{t("chooseLocation")}</option>
        {areas.map((entry) => <option key={locationKey(entry)} value={locationKey(entry)}>{locationLabel(entry, locale)}</option>)}
      </select></label>
    </div>
    {monster && (offset > 0 || data?.next_offset != null) && <nav className="actions" aria-label={t("pages")}>
      <Button type="button" variant="outline" disabled={data?.previous_offset == null || query.isPlaceholderData}
        onClick={() => { if (data?.previous_offset != null) changePage(data.previous_offset); }}>{t("previousAreas")}</Button>
      <Button type="button" variant="outline" disabled={data?.next_offset == null || query.isPlaceholderData}
        onClick={() => { if (data?.next_offset != null) changePage(data.next_offset); }}>{t("nextAreas")}</Button>
    </nav>}
    {!current ? <p role="status">{t("staleArea")}</p>
      : !validLevel ? <p>{t("invalidLevel")}</p>
      : !data && query.error ? <p role="alert"><RequestErrorText error={query.error} /></p>
      : query.isPending || query.isPlaceholderData ? <p role="status">{t("loadingLocations")}</p>
      : data?.status === "unavailable" ? <p>{t(activeSource === "spawns" ? "noSpawnCatalog" : "noLocationSource")}</p>
      : !model && monsters.length === 0 ? <p>{t(activeSource === "spawns" ? "noSpawnsLevel" : "noSightingsLevel", { level: numericLevel.toLocaleString(locale) })}</p>
      : monster && areas.length === 0 ? <p>{t(activeSource === "spawns" ? "noSpawnPage" : "noSightingPage")}</p> : null}
    {monster && selected && <>
      <p>{locationLabel(selected, locale)}
        {selected.seen_at != null && ` · ${t("seen", { time: new Date(selected.seen_at * 1000).toLocaleString(locale) })}`}</p>
      <TrainingMonsterMap key={locationKey(selected)} center={selected} name={monster.name} level={numericLevel}
        source={activeSource} locations={previewLocations(selected, areas)} radius={target.area.radius} pickup={target.area.pick_radius}
        terrain={terrainSource ? { id: character.id, server: character.server, source: terrainSource } : undefined} />
      {useHeight == null && <p>{t("missingHeight")}</p>}
    </>}
    <div className="actions">
      <Button type="button" disabled={!current || !selected || !monster} onClick={() => {
        if (current && selected && monster) onPick({ ...target, position: {
          region: selected.region, x: selected.x, y: selected.y, z: useHeight,
        } });
      }}>{t("useLocation")}</Button>
      <Button type="button" variant="outline" onClick={onClose}>{t("cancel")}</Button>
    </div>
  </section>;
}
