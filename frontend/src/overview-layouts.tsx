import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Popover } from "@base-ui/react/popover";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { ChevronDown, LayoutTemplate } from "lucide-react";
import { Button, buttonVariants } from "./components/ui/button";
import { DashboardGrid, GridControls, type Board, type Grids } from "./dashboard-grid";
import { FlowCardsEditor } from "./flow-cards-editor";
import { readableQueryData, api, type Character } from "./lib/api";
import { display } from "./measurements";
import { levelDuration } from "./lib/history-events";
import { goldAmount, useTodayGold } from "./lib/gold";
import { useOverviewMetrics, type ObservedMetric, type OverviewMetrics } from "./lib/overview-metrics";
import { galleryPath, useGalleryChange, type Adoptions, type OverviewBoard } from "./lib/layout-gallery";
import { BrowseLayouts, ShareLayout, StopUsingLayout } from "./layout-sharing";
import { layoutCopy, layoutEditorCopy, layoutLabels, overviewBlockCopy, overviewTileCopy } from "./lib/layout-copy";
import { characterCopy } from "./lib/character-copy";
import { copyFor, useCopy, useLocale, type Locale } from "./lib/locale";
import { formatStatistics } from "./lib/statistics-format";
import { useSession } from "./lib/session";
import { useLayoutDevice } from "./lib/layout-device";
import { useLiveView } from "./lib/live-views";
import {
  activeLayout, addOverviewLayout, deleteLayout, devices, fallbackBoard, isMetric, metricKinds,
  newOverviewLayout, overrideFor, placement, placeMetric, setOverride, tileGroups,
  type Card, type Device, type Devices, type FixedCard, type Layout, type Metric, type OverviewBlock,
  type Settings, type Tile, type TileGroup, type TileKind,
} from "./lib/overview-layouts";
import { RequestErrorText } from "./request-error-text";

type Response = {
  settings: Settings;
  preset: { name: string; devices: Devices; grid: Grids<Card> };
  adoptions?: Adoptions<OverviewBoard>;
};
type SaveOverview = (settings: Settings, onSuccess?: () => void) => void;
const path = "/api/preferences/overview-layouts";
const key = ["overview-layouts"];
const asItComes = "preset";
const inherited = "inherited";

function useOverviewLayouts() {
  const session = useSession();
  const cache = useQueryClient();
  const live = useLiveView({ topic: "layout_settings", surface: "overview" }, key, !!session.data?.user);
  const query = useQuery({
    queryKey: key, queryFn: ({ signal }) => api<Response>(path, { signal }),
    meta: { characterAccess: true }, refetchInterval: live ? false : 30000, refetchOnWindowFocus: !live,
  });
  const save = useMutation({
    mutationFn: (settings: Settings) => api<Response>(path, {
      method: "PUT",
      headers: { "Content-Type": "application/json", "X-CSRF-Token": session.data?.csrf_token ?? "" },
      body: JSON.stringify(settings),
    }),
    onSuccess: () => cache.invalidateQueries({ queryKey: key, exact: true }),
  });
  const commit: SaveOverview = (settings, onSuccess) => save.mutate(settings, { onSuccess });
  return { query, save, commit, disabled: !session.data?.csrf_token || !!session.data?.user?.locked || save.isPending };
}

function Choices({ data }: { data: Response }) {
  const t = useCopy(layoutEditorCopy);
  return <>
    <option value={asItComes}>{t("preset")}</option>
    {data.settings.layouts.map((layout) => <option key={layout.id} value={layout.id}>{layout.name}</option>)}
  </>;
}

function OverviewDefaultPicker({ data, device, label, disabled, commit }: {
  data: Response; device: Device; label: string; disabled: boolean; commit: SaveOverview;
}) {
  const sharedText = useCopy(layoutCopy);
  const { change, locked } = useGalleryChange();
  const { settings } = data;
  const incoming = data.adoptions?.[device];
  return <>
    <label>{label}{" "}
      <select disabled={disabled || locked || change.isPending} value={incoming ? "gallery" : settings.defaults[device] ?? asItComes}
        onChange={(event) => {
          const selection = event.target.value;
          if (incoming && selection === asItComes) {
            change.mutate({ url: `${galleryPath}/${incoming.id}/use`, method: "DELETE" });
          } else {
            commit({ ...settings, defaults: { ...settings.defaults, [device]: selection === asItComes ? null : selection } });
          }
        }}>
        {incoming && <option value="gallery" disabled>{sharedText("withGallery", { name: incoming.title })}</option>}
        <Choices data={data} />
      </select>
    </label>
    {change.error && <p role="alert"><RequestErrorText error={change.error} /></p>}
  </>;
}

function ReloadLayouts({ error, reload }: { error: Error; reload: () => void }) {
  const t = useCopy(layoutEditorCopy);
  return <div className="actions">
    <p role="alert"><RequestErrorText error={error} /></p>
    <Button variant="outline" onClick={reload}>{t("reload")}</Button>
  </div>;
}

function TilesEditor({ group, tiles, disabled, update }: {
  group: TileGroup; tiles: Tile[]; disabled: boolean; update: (tiles: Tile[]) => void;
}) {
  const t = useCopy(layoutEditorCopy);
  const tileText = useCopy(overviewTileCopy);
  const name = t("tileGroup", { name: tileText(group) });
  function move(index: number, offset: number) {
    const next = tiles.slice();
    const other = index + offset;
    [next[index], next[other]] = [next[other], next[index]];
    update(next);
  }
  return <details className="panel">
    <summary>{name}</summary>
    <ol className="layout-blocks" aria-label={name}>
      {tiles.map((tile, index) => <li key={tile.kind}>
        <strong>{tileText(tile.kind)}</strong>
        <div className="actions">
          <Button variant="outline" aria-label={t("up", { name: tileText(tile.kind) })}
            disabled={disabled || index === 0} onClick={() => move(index, -1)}>↑</Button>
          <Button variant="outline" aria-label={t("down", { name: tileText(tile.kind) })}
            disabled={disabled || index === tiles.length - 1} onClick={() => move(index, 1)}>↓</Button>
          <Button variant="outline" disabled={disabled} onClick={() => update(tiles.map((part) =>
            part.kind === tile.kind ? { ...part, visible: !part.visible } : part,
          ))}>{t(tile.visible ? "hide" : "show", { name: tileText(tile.kind) })}</Button>
        </div>
      </li>)}
    </ol>
  </details>;
}

export function OverviewLayoutPreferences() {
  const t = useCopy(layoutEditorCopy);
  const sharedText = useCopy(layoutCopy);
  const locale = useLocale();
  const { query, save, commit, disabled } = useOverviewLayouts();
  const screen = useLayoutDevice();
  const [selected, setSelected] = useState("");
  const [device, setDevice] = useState<Device>(screen);
  const data = readableQueryData(query);
  if (!data) return <section id="overview-layouts" className="panel">
    <h2>{t("overviewLayouts")}</h2>
    {!data && query.error ? <ReloadLayouts error={query.error} reload={() => void query.refetch()} />
      : <p role="status">{t("loadingOverviews")}</p>}
  </section>;
  const { settings, preset } = data;
  const editing = settings.layouts.find((layout) => layout.id === selected);
  function create() {
    if (disabled) return;
    const layout = newOverviewLayout(settings, crypto.randomUUID(), preset, undefined, locale);
    commit(addOverviewLayout(settings, layout), () => { setSelected(layout.id); setDevice(screen); });
  }
  return <section id="overview-layouts" className="panel layout-editor">
    <h2>{t("overviewLayouts")}</h2>
    <div className="actions">
      {devices.map((device) => <OverviewDefaultPicker key={device} data={data} device={device}
        label={t("sameDevice", { device: sharedText(device) })} disabled={disabled} commit={commit} />)}
      <BrowseLayouts source={{ page: "preferences", surface: "overview" }} />
    </div>
    <div className="actions">
      <Button variant="outline" disabled={disabled} onClick={create}>{t("newOverview")}</Button>
      {!!settings.layouts.length && <label>
        {t("edit")}{" "}
        <select value={editing?.id ?? ""} onChange={(event) => setSelected(event.target.value)}>
          <option value="">{t("choose")}</option>
          {settings.layouts.map((layout) => <option key={layout.id} value={layout.id}>{layout.name}</option>)}
        </select>
      </label>}
    </div>
    {editing && <OverviewLayoutEditor key={editing.id} data={data} editing={editing} device={device}
      disabled={disabled} commit={commit} onDeviceChange={setDevice}
      onSelect={(layout) => { setSelected(layout); if (layout) setDevice(screen); }} />}
    {save.error && <ReloadLayouts error={save.error} reload={() => { save.reset(); void query.refetch(); }} />}
  </section>;
}

function OverviewLayoutEditor({ data, editing, device, disabled, commit, onDeviceChange, onSelect, onDone }: {
  data: Response; editing: Layout; device: Device; disabled: boolean; commit: SaveOverview;
  onDeviceChange: (device: Device) => void; onSelect: (layout: string) => void; onDone?: () => void;
}) {
  const t = useCopy(layoutEditorCopy);
  const sharedText = useCopy(layoutCopy);
  const locale = useLocale();
  const titles = layoutLabels(overviewBlockCopy, locale);
  const previewPanels = Object.fromEntries(Object.entries(titles).map(([kind, title]) =>
    [kind, <section className="panel"><h3>{title}</h3></section>]));
  const { settings, preset } = data;
  const { data: session } = useSession();
  const [confirm, setConfirm] = useState(false);
  const heading = useRef<HTMLHeadingElement>(null);
  const focusOnOpen = !!onDone;
  useEffect(() => {
    if (focusOnOpen) heading.current?.focus();
  }, [focusOnOpen]);
  const board = editing.devices[device];
  const grid = (editing.grid ?? preset.grid)[device];

  function update(layout: Layout, anchor?: Card) {
    if (disabled) return;
    commit({ ...settings,
      layouts: settings.layouts.map((existing) => existing.id === layout.id ? layout : existing),
      placement: anchor ? { layout: layout.id, device, kind: anchor } : undefined,
    });
  }

  function updateBoard(blocks: OverviewBlock[]) {
    const revealed = blocks.find((block) => block.visible && !board.some((old) => old.kind === block.kind && old.visible));
    update({ ...editing, devices: { ...editing.devices, [device]: blocks } }, revealed?.kind);
  }

  function updateGrid(next: Board<Card>, anchor?: Card) {
    const shown = new Set(next.blocks.filter(({ visible }) => visible).map(({ kind }) => kind));
    const arranged = anchor && isMetric(anchor) && shown.has(anchor) && placement(board, anchor) !== "card"
      ? placeMetric(board, anchor, "card") : board;
    const blocks = arranged.map((block) => ({ ...block, visible: shown.has(block.kind) }));
    update({ ...editing, devices: { ...editing.devices, [device]: blocks },
      grid: { ...(editing.grid ?? preset.grid), [device]: next },
    }, anchor);
  }

  function duplicate() {
    if (disabled) return;
    const layout = newOverviewLayout(settings, crypto.randomUUID(), preset, editing, locale);
    commit(addOverviewLayout(settings, layout), () => onSelect(layout.id));
  }
  return <section id={onDone ? "character-overview-editor" : undefined}
    className={onDone ? "panel layout-editor" : "layout-editor"} aria-label={t("editNamed", { name: editing.name })}>
      {onDone && <div className="actions">
        <h2 ref={heading} tabIndex={-1}>{t("editNamed", { name: editing.name })}</h2>
        <Button variant="outline" onClick={onDone}>{t("done")}</Button>
      </div>}
      <form key={`${editing.id}/${editing.name}`} className="actions" onSubmit={(event) => {
        event.preventDefault();
        const name = String(new FormData(event.currentTarget).get("name") ?? "").trim();
        if (!disabled && name && name !== editing.name) update({ ...editing, name });
      }}>
        <label>{t("name")} <input name="name" defaultValue={editing.name} required maxLength={80} /></label>
        <Button type="submit" variant="outline" disabled={disabled}>{t("rename")}</Button>
      </form>
      <div className="segmented" role="group" aria-label={t("device")}>
        {devices.map((value) => <Button key={value} variant="ghost" aria-pressed={device === value}
          onClick={() => onDeviceChange(value)}>{sharedText(value)}</Button>)}
      </div>
      <div className="segmented" role="group" aria-label={t("mode")}>
        {(["simple", "advanced"] as const).map((mode) => <Button key={mode}
          variant="ghost" aria-pressed={grid.mode === mode}
          disabled={disabled} onClick={() => updateGrid({ ...grid, mode })}>
          {t(mode)}
        </Button>)}
      </div>
      {grid.mode === "advanced" ? <>
        <GridControls key={`${editing.id}:${device}`} board={grid} labels={titles} saving={disabled} update={updateGrid} />
        <DashboardGrid key={`${editing.id}:${device}`} board={grid} labels={titles} panels={previewPanels}
          regionLabel={t("overviewPreview")} edit saving={disabled} phone={device === "phone"} update={updateGrid}
          placement={{ path: `${path}/placement-preview`, layout: editing.id, device, revision: settings.revision,
            csrf: session?.csrf_token ?? "" }} />
      </> : <FlowCardsEditor key={`${editing.id}:${device}`} blocks={board} titles={titles} label={t("overviewCards", { device: sharedText(device) })}
        saving={disabled} update={updateBoard} visibilityControl={({ kind }) => {
          if (!isMetric(kind)) return null;
          return <MetricPlacement board={board} kind={kind} disabled={disabled} update={updateBoard} />;
        }} />}
      {grid.mode === "advanced" && <details className="panel">
        <summary>{t("extraMetrics")}</summary>
        <div className="actions">{metricKinds.map((kind) => <label key={kind}>
          {titles[kind]} <MetricPlacement board={board} kind={kind} disabled={disabled} update={updateBoard} />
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
        })}>{t("restore")}</Button>
        <Button variant="outline" disabled={disabled} onClick={duplicate}>{t("duplicate")}</Button>
        <Button variant="outline" disabled={disabled} onClick={() => {
          if (confirm) commit(deleteLayout(settings, editing.id), () => onSelect(""));
          else setConfirm(true);
        }}>{t(confirm ? "confirmDelete" : "delete")}</Button>
        {confirm && <Button variant="outline" onClick={() => setConfirm(false)}>{sharedText("cancel")}</Button>}
      </div>
      {confirm && <p>{t("deleteOverviewHelp")}</p>}
  </section>;
}

function MetricPlacement({ board, kind, disabled, update }: {
  board: OverviewBlock[]; kind: Metric; disabled: boolean; update: (blocks: OverviewBlock[]) => void;
}) {
  const t = useCopy(layoutEditorCopy);
  const blockText = useCopy(overviewBlockCopy);
  return <select aria-label={t("placement", { name: blockText(kind) })} disabled={disabled} value={placement(board, kind)}
    onChange={(event) => update(placeMetric(board, kind, event.target.value))}>
    <option value="hidden">{t("hidden")}</option>
    <option value="card">{t("card")}</option>
    <option value="now">{t("tileNow")}</option>
    <option value="pace">{t("tilePace")}</option>
  </select>;
}

function needsMetrics(kind: TileKind | OverviewBlock["kind"]): kind is ObservedMetric {
  return isMetric(kind) && kind !== "sp_per_hour";
}

function tileValue(
  kind: TileKind, character: Character, sample: OverviewMetrics | undefined, waiting: boolean,
  locale: Locale, displayPercent: ReturnType<typeof formatStatistics>["percent"],
) {
  const t = copyFor(layoutEditorCopy, locale);
  if (kind === "session_deaths") return display(character.session_events?.deaths, locale);
  if (kind === "hp_vitals") return `${display(character.hp, locale)} / ${display(character.hp_max, locale)}`;
  if (kind === "mp_vitals") return `${display(character.mp, locale)} / ${display(character.mp_max, locale)}`;
  if (kind === "job") return display(character.job_type, locale);
  if (!needsMetrics(kind)) {
    const current = character[kind];
    if (typeof current === "number") {
      if (kind === "xp_percent" || kind === "xp_percent_per_hour") return displayPercent(current);
      if (kind === "level_eta_seconds" || kind === "botting_seconds") return levelDuration(current, locale);
    }
    return display(current, locale);
  }
  if (waiting) return t("loadingValue");
  const value = sample?.values?.[kind];
  if (kind === "xp_gained") return displayPercent(sample?.values?.xp_percent_gained);
  if (kind === "job_xp_gained") return displayPercent(sample?.values?.job_xp_percent_gained);
  if (kind === "job_xp_per_hour") return displayPercent(sample?.values?.job_xp_percent_per_hour);
  if (value == null) return t("valueGone");
  if (kind === "in_game_time") return levelDuration(value, locale);
  if (kind === "loot_count") return t("rareDrops", { count: display(value, locale), rare: display(sample?.values?.rare_drops, locale) });
  return display(value, locale);
}

function TodayGoldValue({ id }: { id: number }) {
  const t = useCopy(layoutEditorCopy);
  const locale = useLocale();
  const today = useTodayGold(id);
  const data = readableQueryData(today);
  return !data && today.isError ? t("valueGone") : goldAmount(data?.change, locale);
}

const defaultLeftCards = new Set<Card>(["map", "pace", "drops", "deaths", "party", "stall", "pets"]);

function vitalProgress(kind: TileKind, character: Character): { vital: "hp" | "mp" | "xp"; percent: number } | null {
  if (kind === "hp_vitals" && typeof character.hp === "number" && typeof character.hp_max === "number" && character.hp_max > 0) {
    return { vital: "hp", percent: Math.max(0, Math.min(100, (character.hp / character.hp_max) * 100)) };
  }
  if (kind === "mp_vitals" && typeof character.mp === "number" && typeof character.mp_max === "number" && character.mp_max > 0) {
    return { vital: "mp", percent: Math.max(0, Math.min(100, (character.mp / character.mp_max) * 100)) };
  }
  if (kind === "xp_percent" && typeof character.xp_percent === "number") {
    return { vital: "xp", percent: Math.max(0, Math.min(100, character.xp_percent)) };
  }
  return null;
}

function tileTone(kind: TileKind, character: Character): "warn" | "danger" | "ok" | undefined {
  if (kind === "gold" || kind === "gold_per_hour" || kind === "gold_today") return "warn";
  if (kind === "session_deaths" && (character.session_events?.deaths ?? 0) > 0) return "danger";
  if (kind === "xp_percent_per_hour") return "ok";
  return undefined;
}

export function OverviewLayout({ character, cards }: { character: Character; cards: Record<FixedCard, ReactNode> }) {
  const t = useCopy(layoutEditorCopy);
  const sharedText = useCopy(layoutCopy);
  const locale = useLocale();
  const { query, save, commit, disabled } = useOverviewLayouts();
  const titles = layoutLabels(overviewBlockCopy, locale);
  const tileText = useCopy(overviewTileCopy);
  const characterText = useCopy(characterCopy);
  const { percent } = useMemo(() => formatStatistics(locale), [locale]);
  const device = useLayoutDevice();
  const [editor, setEditor] = useState<{ layout: string; screen: Device } | null>(null);
  const [menuOpen, setMenuOpen] = useState(false);
  const [shareOpen, setShareOpen] = useState(false);
  const layoutMenuButton = useRef<HTMLButtonElement>(null);
  const editButton = useRef<HTMLButtonElement>(null);
  const newButton = useRef<HTMLButtonElement>(null);
  const { id } = character;
  const data = readableQueryData(query);
  const active = data && activeLayout(data.settings, id, device);
  const selected = data && overrideFor(data.settings, id, device);
  const defaultId = data?.settings.defaults[device];
  const defaultAdoption = data?.adoptions?.[device];
  const adopted = selected ? null : defaultAdoption;
  const inheritedName = defaultAdoption?.title ?? data?.settings.layouts.find((layout) => layout.id === defaultId)?.name ?? t("preset");
  const personal = data?.settings.layouts.find((layout) => layout.id === active);
  const activeName = adopted ? sharedText("withGallery", { name: adopted.title }) : personal?.name ?? t("preset");
  const editing = data?.settings.layouts.find((layout) => layout.id === editor?.layout);
  const board = adopted?.board.blocks ?? (personal?.devices ?? data?.preset.devices)?.[device] ?? fallbackBoard(device);
  const grid = adopted ? adopted.board.grid : personal?.grid?.[device];
  const visible = board.filter((block) => block.visible);
  const measure = visible.some((block) => needsMetrics(block.kind)
    || block.tiles?.some((tile) => tile.visible && needsMetrics(tile.kind)));
  const measurements = useOverviewMetrics(id, measure, character.online);
  const failure = save.error ?? (!data && query.error);
  if (query.isPending) return <p role="status">{t("loadingOverview")}</p>;
  const sample = readableQueryData(measurements);
  function create() {
    if (disabled || !data) return;
    const layout = newOverviewLayout(data.settings, crypto.randomUUID(), data.preset, undefined, locale);
    const activation = { device, characterId: selected ? id : undefined };
    commit(addOverviewLayout(data.settings, layout, activation), () => setEditor({ layout: layout.id, screen: device }));
  }

  function closeEditor() {
    setEditor(null);
    const button = editButton.current && !editButton.current.disabled
      ? editButton.current
      : newButton.current ?? layoutMenuButton.current;
    button?.focus();
  }

  function renderTiles(tiles: Tile[]) {
    return (
      <dl className="kpi-grid">
        {tiles.map((tile) => {
          const vital = vitalProgress(tile.kind, character);
          const tone = tileTone(tile.kind, character);
          return (
            <div className="kpi" key={tile.kind} data-tone={tone}>
              <dt className="kpi-label">{tileText(tile.kind)}</dt>
              <dd className="kpi-value">
                {tile.kind === "gold_today"
                  ? <TodayGoldValue id={id} />
                  : tileValue(tile.kind, character, sample, measurements.isPending, locale, percent)}
              </dd>
              {vital && (
                <div className="vital-bar" data-vital={vital.vital} aria-hidden="true">
                  <span style={{ width: `${vital.percent}%` }} />
                </div>
              )}
            </div>
          );
        })}
      </dl>
    );
  }

  function content(block: OverviewBlock) {
    const { kind, tiles } = block;
    const title = titles[kind];
    if (isMetric(kind)) return <section className="panel">
      <h2 className="card-label">{title}</h2>
      <p className="kpi-value">{tileValue(kind, character, sample, measurements.isPending, locale, percent)}</p>
    </section>;
    if (kind === "now") {
      const shown = tiles?.filter((tile) => tile.visible) ?? [];
      return shown.length > 0 ? renderTiles(shown) : <section className="panel">
        <h2 className="card-label">{title}</h2>
        <p>{t("hiddenTiles")}</p>
      </section>;
    }
    if (kind === "pace") {
      const shown = tiles?.filter((tile) => tile.visible) ?? [];
      return <section className="panel">
        <h2 className="card-label">{title}</h2>
        {shown.length > 0 ? renderTiles(shown) : <p>{t("hiddenTiles")}</p>}
      </section>;
    }
    return cards[kind];
  }

  const useAsymmetricDefault = !personal && !adopted && grid?.mode !== "advanced";
  const nowBlock = visible.find((block) => block.kind === "now");
  const consoleBlock = visible.find((block) => block.kind === "console");
  const bodyBlocks = visible.filter((block) => block.kind !== "now" && block.kind !== "console");
  const leftBlocks = bodyBlocks.filter((block) => defaultLeftCards.has(block.kind));
  const rightBlocks = bodyBlocks.filter((block) => !defaultLeftCards.has(block.kind));

  return <>
    <div className="layout-bar">
      {measure && sample?.start != null && (
        <span className="summary" style={{ marginInlineEnd: "auto", fontSize: "0.82rem", color: "var(--soft)" }}>
          {t("observedSince", { time: new Date(sample.start * 1000).toLocaleString(locale) })}
          {!sample.fresh && ` · ${characterText("lastReport", { time: new Date(sample.at * 1000).toLocaleString(locale) })}`}
        </span>
      )}
      <Popover.Root open={menuOpen} onOpenChange={setMenuOpen}>
        <Popover.Trigger ref={layoutMenuButton} className={buttonVariants({ variant: "outline", size: "sm" })}>
          <LayoutTemplate aria-hidden="true" />
          {t("active", { name: activeName })}
          <ChevronDown aria-hidden="true" />
        </Popover.Trigger>
        <Popover.Portal>
          <Popover.Positioner className="layout-popover-position" side="bottom" align="end" sideOffset={6} collisionPadding={8}>
            <Popover.Popup className="layout-popover-popup">
              {data && <OverviewDefaultPicker data={data} device={device} label={t("everyCharacter", { device: sharedText(device) })}
                disabled={disabled} commit={commit} />}
              {data && <label>{t("justCharacter", { name: character.name })}{" "}
                <select disabled={disabled} value={selected ? selected.layout ?? asItComes : inherited}
                  onChange={(event) => commit(setOverride(data.settings, id, device,
                    event.target.value === inherited ? undefined : event.target.value === asItComes ? null : event.target.value,
                  ))}>
                  <option value={inherited}>{t("inherited", { name: inheritedName })}</option>
                  <Choices data={data} />
                </select>
              </label>}
              {adopted && (
                <div className="actions">
                  <StopUsingLayout id={adopted.id} source={{ page: "overview", characterId: id }}
                    disabled={disabled} onStop={() => setMenuOpen(false)} />
                </div>
              )}
              <div className="actions">
                <Button ref={editButton} variant="outline" size="sm" disabled={disabled || !personal} aria-expanded={!!editing}
                  aria-controls={editing ? "character-overview-editor" : undefined}
                  onClick={() => {
                    if (personal) {
                      setMenuOpen(false);
                      setEditor({ layout: personal.id, screen: device });
                    }
                  }}>{t("edit")}</Button>
                <Button ref={newButton} variant="outline" size="sm" disabled={disabled || !data}
                  title={selected ? t("applyCharacter", { name: character.name }) : t("applyDevice", { device: sharedText(device) })} onClick={() => {
                    setMenuOpen(false);
                    create();
                  }}>{t(selected ? "newCharacter" : "newLayout")}</Button>
                {!editing && (
                  <Button variant="outline" size="sm" disabled={disabled || !!adopted || !personal}
                    onClick={() => {
                      setMenuOpen(false);
                      setShareOpen(true);
                    }}>
                    {sharedText("shareTrigger")}
                  </Button>
                )}
              </div>
              <div className="layout-popover-links">
                <Link to="/preferences" search={{ section: "appearance" }} hash="overview-layouts" onClick={() => setMenuOpen(false)}>
                  {t("manage")}
                </Link>
                <BrowseLayouts source={{ page: "overview", characterId: id }} onClick={() => setMenuOpen(false)} />
              </div>
            </Popover.Popup>
          </Popover.Positioner>
        </Popover.Portal>
      </Popover.Root>
      {!editing && <ShareLayout key={personal?.id ?? "preset"} source={personal} surface="overview" device={device}
        disabled={disabled || !!adopted} open={shareOpen} onOpenChange={setShareOpen} showTrigger={false} />}
    </div>
    {data && editing && editor && <OverviewLayoutEditor key={editing.id} data={data} editing={editing}
      device={editor.screen} disabled={disabled} commit={commit} onDone={closeEditor}
      onDeviceChange={(screen) => setEditor({ ...editor, screen })}
      onSelect={(layout) => { if (layout) setEditor({ ...editor, layout }); else closeEditor(); }} />}
    {failure && <ReloadLayouts error={failure}
      reload={() => { save.reset(); void query.refetch(); }} />}
    {measure && !sample && measurements.error && <p role="alert"><RequestErrorText error={measurements.error} /></p>}
    {visible.length === 0 ? <p>{t("hiddenOverview")}</p> : grid?.mode === "advanced" ? <DashboardGrid
      board={grid} labels={titles} regionLabel={sharedText("overview")} edit={false} saving={disabled} phone={false}
      panels={Object.fromEntries(visible.map((block) => [block.kind, content(block)]))} /> : useAsymmetricDefault ? (
      <div className="overview-default">
        {nowBlock && <section aria-label={titles.now}>{content(nowBlock)}</section>}
        <div className="workspace-main-side">
          <div className="stack">
            {leftBlocks.map((block) => <section aria-label={titles[block.kind]} key={block.kind}>{content(block)}</section>)}
          </div>
          <div className="stack">
            {rightBlocks.map((block) => <section aria-label={titles[block.kind]} key={block.kind}>{content(block)}</section>)}
          </div>
        </div>
        {consoleBlock && <section aria-label={titles.console}>{content(consoleBlock)}</section>}
      </div>
    ) : <div className="dashboard-grid">
      {visible.map((block) => <section className={`dashboard-block width-${block.width}`} aria-label={titles[block.kind]}
        key={block.kind}>{content(block)}</section>)}
    </div>}
  </>;
}
