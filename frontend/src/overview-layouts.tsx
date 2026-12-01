import { useState, type ReactNode } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { Button } from "./components/ui/button";
import { DashboardGrid, GridControls, type Board, type Grids } from "./dashboard-grid";
import { FlowCardsEditor } from "./flow-cards-editor";
import { api, type Character } from "./lib/api";
import { display } from "./measurements";
import { levelDuration } from "./lib/history-events";
import { goldAmount, useTodayGold } from "./lib/gold";
import { displayPercent, useOverviewMetrics, type ObservedMetric, type OverviewMetrics } from "./lib/overview-metrics";
import { galleryPath, useGalleryChange, type Adoptions, type OverviewBoard } from "./lib/layout-gallery";
import { ShareLayout, StopUsingLayout } from "./layout-sharing";
import { useSession } from "./lib/session";
import { useLayoutDevice } from "./lib/layout-device";
import {
  activeLayout, deleteLayout, deviceNames, devices, fallbackBoard, isMetric, metricTitles,
  overrideFor, placement, placeMetric, setOverride, tileGroups, tileTitles, titles,
  type Card, type Device, type Devices, type FixedCard, type Layout, type Metric, type OverviewBlock,
  type Settings, type Tile, type TileGroup, type TileKind,
} from "./lib/overview-layouts";

type Response = {
  settings: Settings;
  preset: { name: string; devices: Devices; grid: Grids<Card> };
  adoptions?: Adoptions<OverviewBoard>;
};
const path = "/api/preferences/overview-layouts";
const key = ["overview-layouts"];
const asItComes = "preset";
const inherited = "inherited";
const previewPanels = Object.fromEntries(
  Object.entries(titles).map(([kind, title]) => [kind, <section className="panel"><h3>{title}</h3></section>]),
) as Record<Card, ReactNode>;

function useOverviewLayouts() {
  const session = useSession();
  const cache = useQueryClient();
  const query = useQuery({
    queryKey: key, queryFn: () => api<Response>(path),
    meta: { characterAccess: true }, refetchInterval: 30000,
  });
  const save = useMutation({
    mutationFn: (settings: Settings) => api<Response>(path, {
      method: "PUT",
      headers: { "Content-Type": "application/json", "X-CSRF-Token": session.data?.csrf_token ?? "" },
      body: JSON.stringify(settings),
    }),
    onSuccess: (next) => cache.setQueryData(key, next),
  });
  return { query, save, disabled: !session.data?.csrf_token || !!session.data?.user?.locked || save.isPending };
}

function Choices({ data }: { data: Response }) {
  return <>
    <option value={asItComes}>{data.preset.name}</option>
    {data.settings.layouts.map((layout) => <option key={layout.id} value={layout.id}>{layout.name}</option>)}
  </>;
}

function ReloadLayouts({ message, reload }: { message: string; reload: () => void }) {
  return <div className="actions">
    <p role="alert">{message}</p>
    <Button variant="outline" onClick={reload}>Reload latest layouts</Button>
  </div>;
}

function TilesEditor({ group, tiles, disabled, update }: {
  group: TileGroup; tiles: Tile[]; disabled: boolean; update: (tiles: Tile[]) => void;
}) {
  function move(index: number, offset: number) {
    const next = tiles.slice();
    const other = index + offset;
    [next[index], next[other]] = [next[other], next[index]];
    update(next);
  }
  return <details className="panel">
    <summary>{titles[group]} tiles</summary>
    <ol className="layout-blocks" aria-label={`${titles[group]} tiles`}>
      {tiles.map((tile, index) => <li key={tile.kind}>
        <strong>{tileTitles[tile.kind]}</strong>
        <div className="actions">
          <Button variant="outline" aria-label={`Move ${tileTitles[tile.kind]} up`}
            disabled={disabled || index === 0} onClick={() => move(index, -1)}>↑</Button>
          <Button variant="outline" aria-label={`Move ${tileTitles[tile.kind]} down`}
            disabled={disabled || index === tiles.length - 1} onClick={() => move(index, 1)}>↓</Button>
          <Button variant="outline" disabled={disabled} onClick={() => update(tiles.map((part) =>
            part.kind === tile.kind ? { ...part, visible: !part.visible } : part,
          ))}>{tile.visible ? "Hide" : "Show"} {tileTitles[tile.kind]}</Button>
        </div>
      </li>)}
    </ol>
  </details>;
}

export function OverviewLayoutPreferences() {
  const { query, save, disabled } = useOverviewLayouts();
  const adoptedChoice = useGalleryChange();
  const screen = useLayoutDevice();
  const [selected, setSelected] = useState("");
  const [device, setDevice] = useState<Device>(screen);
  const [confirm, setConfirm] = useState(false);
  const data = query.data;
  if (!data) return <section id="overview-layouts" className="panel">
    <h2>Character Overview layouts</h2>
    {query.error ? <ReloadLayouts message={query.error.message} reload={() => void query.refetch()} />
      : <p role="status">Loading Overview layouts…</p>}
  </section>;
  const { settings, preset } = data;
  const editing = settings.layouts.find((layout) => layout.id === selected);
  const board = editing?.devices[device];
  const grid = editing ? (editing.grid ?? preset.grid)[device] : undefined;

  function update(layout: Layout, anchor?: Card) {
    if (disabled) return;
    save.mutate({ ...settings,
      layouts: settings.layouts.map((existing) => existing.id === layout.id ? layout : existing),
      placement: anchor ? { layout: layout.id, device, kind: anchor } : undefined,
    });
  }

  function updateBoard(blocks: OverviewBlock[]) {
    if (!editing || !board) return;
    const revealed = blocks.find((block) => block.visible && !board.some((old) => old.kind === block.kind && old.visible));
    update({ ...editing, devices: { ...editing.devices, [device]: blocks } }, revealed?.kind);
  }

  function updateGrid(next: Board<Card>, anchor?: Card) {
    if (!editing || !board) return;
    const shown = new Set(next.blocks.filter(({ visible }) => visible).map(({ kind }) => kind));
    const arranged = anchor && isMetric(anchor) && shown.has(anchor) && placement(board, anchor) !== "card"
      ? placeMetric(board, anchor, "card") : board;
    const blocks = arranged.map((block) => ({ ...block, visible: shown.has(block.kind) }));
    update({ ...editing, devices: { ...editing.devices, [device]: blocks },
      grid: { ...(editing.grid ?? preset.grid), [device]: next },
    }, anchor);
  }

  function create(copy?: Layout) {
    if (disabled || !data) return;
    const base = copy ? `${copy.name.slice(0, 64)} copy` : "Overview layout";
    let name = base;
    for (let i = 2; settings.layouts.some((layout) => layout.name === name); i++) name = `${base} ${i}`;
    const layout = { id: crypto.randomUUID(), name, devices: copy?.devices ?? preset.devices, grid: copy?.grid ?? preset.grid };
    save.mutate({ ...settings, layouts: [...settings.layouts, layout] }, {
      onSuccess: () => { setSelected(layout.id); setDevice(screen); setConfirm(false); },
    });
  }
  return <section id="overview-layouts" className="panel layout-editor">
    <h2>Character Overview layouts</h2>
    <div className="actions">
      {devices.map((device) => {
        const incoming = data.adoptions?.[device];
        return <label key={device}>
        {deviceNames[device]} default{" "}
        <select disabled={disabled || adoptedChoice.change.isPending} value={incoming ? "gallery" : settings.defaults[device] ?? asItComes}
          onChange={(event) => {
            const selection = event.target.value;
            if (incoming && selection === asItComes) {
              adoptedChoice.change.mutate({ url: `${galleryPath}/${incoming.id}/use`, method: "DELETE" });
            } else {
              save.mutate({ ...settings, defaults: { ...settings.defaults, [device]: selection === asItComes ? null : selection } });
            }
          }}>
          {incoming && <option value="gallery" disabled>{incoming.title} · Gallery</option>}
          <Choices data={data} />
        </select>
      </label>;
      })}
      <Link to="/layouts" search={{ surface: "overview" }}>Layouts gallery</Link>
    </div>
    <div className="actions">
      <Button variant="outline" disabled={disabled} onClick={() => create()}>New Overview layout</Button>
      {!!settings.layouts.length && <label>
        Edit layout{" "}
        <select value={editing?.id ?? ""} onChange={(event) => { setSelected(event.target.value); setConfirm(false); }}>
          <option value="">Choose a layout</option>
          {settings.layouts.map((layout) => <option key={layout.id} value={layout.id}>{layout.name}</option>)}
        </select>
      </label>}
    </div>
    {editing && board && grid && <>
      <form key={`${editing.id}/${editing.name}`} className="actions" onSubmit={(event) => {
        event.preventDefault();
        const name = String(new FormData(event.currentTarget).get("name") ?? "").trim();
        if (!disabled && name && name !== editing.name) update({ ...editing, name });
      }}>
        <label>Layout name <input name="name" defaultValue={editing.name} required maxLength={80} /></label>
        <Button type="submit" variant="outline" disabled={disabled}>Rename</Button>
      </form>
      <div className="actions" role="group" aria-label="Edit Overview device layout">
        {devices.map((value) => <Button key={value} variant="outline" aria-pressed={device === value}
          onClick={() => setDevice(value)}>{deviceNames[value]}</Button>)}
      </div>
      <div className="actions" role="group" aria-label="Overview layout mode">
        {(["simple", "advanced"] as const).map((mode) => <Button key={mode}
          variant={grid.mode === mode ? "default" : "outline"} aria-pressed={grid.mode === mode}
          disabled={disabled} onClick={() => updateGrid({ ...grid, mode })}>
          {mode === "simple" ? "Simple" : "Advanced"}
        </Button>)}
      </div>
      {grid.mode === "advanced" ? <>
        <GridControls key={`${editing.id}:${device}`} board={grid} labels={titles} saving={disabled} update={updateGrid} />
        <DashboardGrid key={`${editing.id}:${device}`} board={grid} labels={titles} panels={previewPanels}
          regionLabel="Overview grid preview" edit saving={disabled} phone={device === "phone"} update={updateGrid} />
      </> : <FlowCardsEditor blocks={board} titles={titles} label={`${deviceNames[device]} Overview cards`}
        saving={disabled} update={updateBoard} visibilityControl={({ kind }) => {
          if (!isMetric(kind)) return null;
          return <MetricPlacement board={board} kind={kind} disabled={disabled} update={updateBoard} />;
        }} />}
      {grid.mode === "advanced" && <details className="panel">
        <summary>Extra metrics</summary>
        <div className="actions">{(Object.keys(metricTitles) as Metric[]).map((kind) => <label key={kind}>
          {metricTitles[kind]} <MetricPlacement board={board} kind={kind} disabled={disabled} update={updateBoard} />
        </label>)}</div>
      </details>}
      {tileGroups.map((group) => <TilesEditor key={`${editing.id}:${device}:${group}`} group={group}
        tiles={board.find((block) => block.kind === group)?.tiles ?? []} disabled={disabled}
        update={(tiles) => updateBoard(board.map((block) => block.kind === group ? { ...block, tiles } : block))} />)}
      <div className="actions">
        <ShareLayout key={editing.id} source={editing} surface="overview" device={device} disabled={disabled} />
        <Button variant="outline" disabled={disabled} onClick={() => update({ ...editing,
          devices: { ...editing.devices, [device]: preset.devices[device] },
          grid: { ...(editing.grid ?? preset.grid), [device]: { ...preset.grid[device], mode: grid.mode } },
        })}>Restore this device</Button>
        <Button variant="outline" disabled={disabled} onClick={() => create(editing)}>Duplicate</Button>
        <Button variant="outline" disabled={disabled} onClick={() => {
          if (confirm) save.mutate(deleteLayout(settings, editing.id), { onSuccess: () => { setSelected(""); setConfirm(false); } });
          else setConfirm(true);
        }}>{confirm ? "Confirm delete layout" : "Delete layout"}</Button>
        {confirm && <Button variant="outline" onClick={() => setConfirm(false)}>Cancel</Button>}
      </div>
      {confirm && <p>Characters using this layout revert to their account defaults.</p>}
    </>}
    {save.error && <ReloadLayouts message={save.error.message} reload={() => { save.reset(); void query.refetch(); }} />}
    {adoptedChoice.change.error && <p role="alert">{adoptedChoice.change.error.message}</p>}
  </section>;
}

function MetricPlacement({ board, kind, disabled, update }: {
  board: OverviewBlock[]; kind: Metric; disabled: boolean; update: (blocks: OverviewBlock[]) => void;
}) {
  return <select aria-label={`Placement for ${metricTitles[kind]}`} disabled={disabled} value={placement(board, kind)}
    onChange={(event) => update(placeMetric(board, kind, event.target.value))}>
    <option value="hidden">Hidden</option>
    <option value="card">Standalone card</option>
    <option value="now">Tile in Now</option>
    <option value="pace">Tile in Pace</option>
  </select>;
}

function needsMetrics(kind: TileKind | OverviewBlock["kind"]): kind is ObservedMetric {
  return isMetric(kind) && kind !== "sp_per_hour";
}

function tileValue(
  kind: TileKind, character: Character, sample: OverviewMetrics | undefined, waiting: boolean,
) {
  if (kind === "session_deaths") return display(character.session_events?.deaths);
  if (kind === "hp_vitals") return `${display(character.hp)} / ${display(character.hp_max)}`;
  if (kind === "mp_vitals") return `${display(character.mp)} / ${display(character.mp_max)}`;
  if (kind === "job") return display(character.job_type);
  if (!needsMetrics(kind)) {
    const current = character[kind];
    if (typeof current === "number") {
      if (kind === "xp_percent" || kind === "xp_percent_per_hour") return displayPercent(current);
      if (kind === "level_eta_seconds" || kind === "botting_seconds") return levelDuration(current);
    }
    return display(current);
  }
  if (waiting) return "Loading…";
  const value = sample?.values?.[kind];
  if (kind === "xp_gained") return displayPercent(sample?.values?.xp_percent_gained);
  if (kind === "job_xp_gained") return displayPercent(sample?.values?.job_xp_percent_gained);
  if (kind === "job_xp_per_hour") return displayPercent(sample?.values?.job_xp_percent_per_hour);
  if (value == null) return "Unavailable";
  if (kind === "in_game_time") return levelDuration(value);
  if (kind === "loot_count") return `${display(value)} · ${display(sample?.values?.rare_drops)} rare`;
  return display(value);
}

function TodayGoldValue({ id }: { id: number }) {
  const today = useTodayGold(id);
  return today.isError ? "Unavailable" : goldAmount(today.data?.change);
}

export function OverviewLayout({ character, cards }: { character: Character; cards: Record<FixedCard, ReactNode> }) {
  const { query, save, disabled } = useOverviewLayouts();
  const device = useLayoutDevice();
  const { id } = character;
  const data = query.data;
  const active = data && activeLayout(data.settings, id, device);
  const selected = data && overrideFor(data.settings, id, device);
  const defaultId = data?.settings.defaults[device];
  const defaultAdoption = data?.adoptions?.[device];
  const adopted = selected ? null : defaultAdoption;
  const inheritedName = defaultAdoption?.title ?? data?.settings.layouts.find((layout) => layout.id === defaultId)?.name ?? "As it comes";
  const personal = data?.settings.layouts.find((layout) => layout.id === active);
  const board = adopted?.board.blocks ?? (personal?.devices ?? data?.preset.devices)?.[device] ?? fallbackBoard(device);
  const grid = adopted ? adopted.board.grid : personal?.grid?.[device];
  const visible = board.filter((block) => block.visible);
  const measure = visible.some((block) => needsMetrics(block.kind)
    || block.tiles?.some((tile) => tile.visible && needsMetrics(tile.kind)));
  const measurements = useOverviewMetrics(id, measure);
  const failure = save.error ?? query.error;
  if (query.isPending) return <p role="status">Loading Overview layout…</p>;
  const sample = measurements.error ? undefined : measurements.data;
  function content(block: OverviewBlock) {
    const { kind, tiles } = block;
    const title = titles[kind];
    if (isMetric(kind)) return <section className="panel">
      <h2>{title}</h2>
      <p>{tileValue(kind, character, sample, measurements.isPending)}</p>
    </section>;
    if (kind === "now" || kind === "pace") {
      const shown = tiles?.filter((tile) => tile.visible) ?? [];
      return <section className="panel">
        <h2>{title}</h2>
        {shown.length > 0 ? <dl>{shown.map((tile) => <div key={tile.kind}>
          <dt>{tileTitles[tile.kind]}</dt>
          <dd>{tile.kind === "gold_today" ? <TodayGoldValue id={id} />
            : tileValue(tile.kind, character, sample, measurements.isPending)}</dd>
        </div>)}</dl> : <p>All tiles are hidden.</p>}
      </section>;
    }
    return cards[kind];
  }
  return <>
    <div className="actions layout-toolbar">
      {data && <label>{deviceNames[device]} Overview layout{" "}
        <select disabled={disabled} value={selected ? selected.layout ?? asItComes : inherited}
          onChange={(event) => save.mutate(setOverride(data.settings, id, device,
            event.target.value === inherited ? undefined : event.target.value === asItComes ? null : event.target.value,
          ))}>
          <option value={inherited}>Account default · {inheritedName}</option>
          <Choices data={data} />
        </select>
      </label>}
      <Link to="/preferences" search={{ section: "appearance" }} hash="overview-layouts">Manage Overview layouts</Link>
      <Link to="/layouts" search={{ surface: "overview" }}>Layouts gallery</Link>
      {adopted && <StopUsingLayout id={adopted.id} disabled={disabled} />}
      <ShareLayout key={personal?.id ?? "preset"} source={personal} surface="overview" device={device} disabled={disabled || !!adopted} />
    </div>
    {failure && <ReloadLayouts message={failure.message}
      reload={() => { save.reset(); void query.refetch(); }} />}
    {measure && measurements.error && <p role="alert">{measurements.error.message}</p>}
    {measure && sample?.start != null && <p>
      Observed since {new Date(sample.start * 1000).toLocaleString()}
      {!sample.fresh && ` · Last report ${new Date(sample.at * 1000).toLocaleString()}`}
    </p>}
    {visible.length === 0 ? <p>This Overview layout has every card hidden.</p> : grid?.mode === "advanced" ? <DashboardGrid
      board={grid} labels={titles} regionLabel="Character Overview" edit={false} saving={disabled} phone={false}
      panels={Object.fromEntries(visible.map((block) => [block.kind, content(block)]))} /> : <div className="dashboard-grid">
      {visible.map((block) => <section className={`dashboard-block width-${block.width}`} aria-label={titles[block.kind]}
        key={block.kind}>{content(block)}</section>)}
    </div>}
  </>;
}
