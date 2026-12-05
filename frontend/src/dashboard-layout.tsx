import { useState, type ReactNode } from "react";
import { Popover } from "@base-ui/react/popover";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { ChevronDown, LayoutTemplate } from "lucide-react";
import { api, readableQueryData } from "./lib/api";
import { Button, buttonVariants } from "./components/ui/button";
import { FlowCardsEditor, type FlowBlock } from "./flow-cards-editor";
import { layoutCopy, layoutEditorCopy, layoutLabels, rosterBlockCopy } from "./lib/layout-copy";
import { useCopy, useLocale } from "./lib/locale";
import { useLayoutDevice } from "./lib/layout-device";
import { useLiveView } from "./lib/live-views";
import { useSession } from "./lib/session";
import { applyLiveVisibility } from "./lib/dashboard-visibility";
import { galleryPath, useGalleryChange, type Adoptions, type RosterBoard } from "./lib/layout-gallery";
import { BrowseLayouts, ShareLayout, StopUsingLayout } from "./layout-sharing";

import {
  DashboardGrid,
  GridControls,
  type Kind,
  type Device,
  type Grids,
  type Board,
  type Mode,
} from "./dashboard-grid";
import { RequestErrorText } from "./request-error-text";

type Block = FlowBlock<Kind>;
type Devices = Record<Device, Block[]>;
type Layout = { id: string; name: string; devices: Devices; grid: Grids };
type Settings = {
  revision: number;
  selected: string | null;
  defaults?: Record<Device, string | null>;
  live_hidden?: Record<Device, boolean>;
  layouts: Layout[];
};
type Response = {
  settings: Settings;
  preset: { name: string; devices: Devices; grid: Grids };
  adoptions?: Adoptions<RosterBoard>;
};
const key = ["dashboard-layouts"];
const path = "/api/roster/layouts";
const devices: Device[] = ["computer", "phone"];

function nextName(layouts: Layout[], base: string) {
  let name = base;
  for (let n = 2; layouts.some((l) => l.name === name); n++)
    name = base.slice(0, 72) + " " + n;
  return name;
}
export default function DashboardLayout({
  csrf,
  panels,
}: {
  csrf: string;
  panels?: Record<Kind, ReactNode>;
}) {
  const t = useCopy(layoutEditorCopy);
  const sharedText = useCopy(layoutCopy);
  const locale = useLocale();
  const titles = layoutLabels(rosterBlockCopy, locale);
  const { data: session } = useSession();
  const queries = useQueryClient();
  const adoptedChoice = useGalleryChange();
  const live = useLiveView({ topic: "layout_settings", surface: "roster" }, key, !!session?.user);
  const query = useQuery({
    queryKey: key, queryFn: ({ signal }) => api<Response>(path, { signal }),
    refetchInterval: live ? false : 30000, refetchOnWindowFocus: !live,
  });
  const viewport = useLayoutDevice();
  const [editingId, setEditingId] = useState<string>();
  const [device, setDevice] = useState<Device>(viewport);
  const [remove, setRemove] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);
  const [shareOpen, setShareOpen] = useState(false);
  const managing = !panels;
  const change = useMutation({
    mutationFn: (
      settings: Settings & {
        placement?: { layout: string; device: Device; kind: Kind };
      },
    ) =>
      api<Response>(path, {
        method: "PUT",
        headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf },
        body: JSON.stringify(settings),
      }),
    onSuccess: () => queries.invalidateQueries({ queryKey: key, exact: true }),
  });
  const layout = readableQueryData(query);
  if (!layout) return query.error ? <p role="alert"><RequestErrorText error={query.error} /></p>
    : <p role="status">{t("loadingRoster")}</p>;
  const { settings, preset } = layout;
  const defaults = settings.defaults ?? { computer: settings.selected, phone: settings.selected };
  const active = settings.layouts.find((layout) => layout.id === defaults[viewport]);
  const current = settings.layouts.find((layout) => layout.id === editingId);
  const edit = !!current;
  const displayLayout = current ?? active;
  const screen = edit ? device : viewport;
  const shared = edit ? null : layout.adoptions?.[screen];
  const blocks = shared?.board.blocks ?? (displayLayout ?? preset).devices[screen];
  const saving = !csrf || !!session?.user?.locked || change.isPending || adoptedChoice.change.isPending;
  const board = shared?.board.grid ?? (displayLayout ?? preset).grid[screen];
  const liveHidden = settings.live_hidden ?? { computer: false, phone: false };
  const layoutShowsLive = (board.mode === "advanced" ? board.blocks : blocks)
    .some((block) => block.kind === "live" && block.visible);
  const hideLive = !edit && !managing && liveHidden[viewport];
  const displayPanels = panels ?? Object.fromEntries(Object.entries(titles).map(([kind, title]) =>
    [kind, <section className="panel"><h3>{title}</h3></section>])) as Record<Kind, ReactNode>;
  function save(part: Partial<Settings>, anchor?: Kind, after?: () => void) {
    if (!saving)
      change.mutate({
        ...settings,
        defaults,
        ...part,
        placement:
          current && anchor
            ? { layout: current.id, device: screen, kind: anchor }
            : undefined,
      }, { onSuccess: after });
  }
  function update(part: Partial<Layout>, anchor?: Kind) {
    if (current)
      save(
        {
          layouts: settings.layouts.map((l) =>
            l.id === current.id ? { ...l, ...part } : l,
          ),
        },
        anchor,
      );
  }
  function updateBoard(next: Board, anchor?: Kind) {
    if (current) update({ grid: { ...current.grid, [screen]: next } }, anchor);
  }
  function openEditor(id?: string) {
    setEditingId(id);
    setRemove(false);
    setDevice(viewport);
  }
  function create(copy?: Layout) {
    let name =
      copy
        ? nextName(settings.layouts, t("copiedRoster", { name: copy.name.slice(0, 72) }))
        : "";
    if (!name) {
      let n = 1;
      const numbered = () => t("numbered", { number: String(n) });
      while (settings.layouts.some((l) => l.name === numbered())) n++;
      name = numbered();
    }
    const layout: Layout = {
      id: crypto.randomUUID(),
      name,
      devices: copy?.devices ?? preset.devices,
      grid: copy?.grid ?? preset.grid,
    };
    save({
      defaults: managing ? defaults : { ...defaults, [viewport]: layout.id },
      layouts: [...settings.layouts, layout],
    }, undefined, () => openEditor(layout.id));
  }
  const activeLabel = shared ? sharedText("withGallery", { name: shared.title }) : active?.name ?? t("preset");
  return (
    <>
      {managing ? (
        <>
          <div className="actions">
            {devices.map((target) => {
              const incoming = layout.adoptions?.[target];
              return <label key={target}>
                {t("sameDevice", { device: sharedText(target) })}{" "}
                <select
                  disabled={saving}
                  value={incoming ? "gallery" : defaults[target] ?? ""}
                  onChange={(e) => {
                    if (incoming && !e.target.value) {
                      adoptedChoice.change.mutate({ url: `${galleryPath}/${incoming.id}/use`, method: "DELETE" });
                      return;
                    }
                    save({ defaults: { ...defaults, [target]: e.target.value || null } });
                  }}
                >
                  {incoming && <option value="gallery" disabled>{sharedText("withGallery", { name: incoming.title })}</option>}
                  <option value="">{t("preset")}</option>
                  {settings.layouts.map((l) => (
                    <option key={l.id} value={l.id}>
                      {l.name}
                    </option>
                  ))}
                </select>
              </label>;
            })}
            <BrowseLayouts source={{ page: "preferences", surface: "roster" }} />
          </div>
          <div className="actions">
            <Button variant="outline" disabled={saving} onClick={() => create()}>
              {t("newLayout")}
            </Button>
            {settings.layouts.length > 0 && <label>
              {t("edit")}{" "}
              <select value={current?.id ?? ""} onChange={(event) => openEditor(event.target.value || undefined)}>
                <option value="">{t("choose")}</option>
                {settings.layouts.map((layout) => <option key={layout.id} value={layout.id}>{layout.name}</option>)}
              </select>
            </label>}
            {edit && <ShareLayout key={displayLayout?.id ?? "preset"}
              source={displayLayout} surface="roster" device={screen} disabled={saving || !!shared} />}
          </div>
        </>
      ) : (
        <div className="layout-bar">
          {!edit && (layoutShowsLive ? (
            <Button
              variant="outline"
              size="sm"
              disabled={saving}
              aria-expanded={!hideLive}
              aria-controls={hideLive ? undefined : "roster-live-panel"}
              onClick={() => save({ live_hidden: { ...liveHidden, [viewport]: !hideLive } })}
            >
              {t(hideLive ? "showLive" : "hideLive")}
            </Button>
          ) : <span className="badge">{t("liveHidden")}</span>)}
          <Popover.Root open={menuOpen} onOpenChange={setMenuOpen}>
            <Popover.Trigger className={buttonVariants({ variant: "outline", size: "sm" })}>
              <LayoutTemplate aria-hidden="true" />
              {t("active", { name: activeLabel })}
              <ChevronDown aria-hidden="true" />
            </Popover.Trigger>
            <Popover.Portal>
              <Popover.Positioner className="layout-popover-position" side="bottom" align="end" sideOffset={6} collisionPadding={8}>
                <Popover.Popup className="layout-popover-popup">
                  <label>
                    {t("forDevice", { device: sharedText(viewport) })}
                    <select
                      disabled={saving}
                      value={shared ? "gallery" : defaults[viewport] ?? ""}
                      onChange={(e) => {
                        if (shared && !e.target.value) {
                          adoptedChoice.change.mutate({ url: `${galleryPath}/${shared.id}/use`, method: "DELETE" });
                          return;
                        }
                        save({ defaults: { ...defaults, [viewport]: e.target.value || null } },
                          undefined, () => openEditor());
                      }}
                    >
                      {shared && <option value="gallery" disabled>{sharedText("withGallery", { name: shared.title })}</option>}
                      <option value="">{t("preset")}</option>
                      {settings.layouts.map((l) => (
                        <option key={l.id} value={l.id}>
                          {l.name}
                        </option>
                      ))}
                    </select>
                  </label>
                  {shared && (
                    <div className="actions">
                      <StopUsingLayout id={shared.id} source={{ page: "roster" }}
                        disabled={saving} onStop={() => setMenuOpen(false)} />
                    </div>
                  )}
                  <div className="actions">
                    {!edit && (
                      <Button
                        variant="outline"
                        size="sm"
                        disabled={saving || !!shared}
                        onClick={() => {
                          setMenuOpen(false);
                          if (!active) create();
                          else openEditor(active.id);
                        }}
                      >
                        {t("edit")}
                      </Button>
                    )}
                    <Button
                      variant="outline"
                      size="sm"
                      disabled={saving}
                      onClick={() => {
                        setMenuOpen(false);
                        create();
                      }}
                    >
                      {t("newLayout")}
                    </Button>
                    <Button
                      variant="outline"
                      size="sm"
                      disabled={!displayLayout || saving || !!shared}
                      onClick={() => {
                        setMenuOpen(false);
                        setShareOpen(true);
                      }}
                    >
                      {sharedText("shareTrigger")}
                    </Button>
                  </div>
                  <div className="layout-popover-links">
                    <Link to="/preferences" search={{ section: "appearance" }} hash="dashboard-layouts" onClick={() => setMenuOpen(false)}>
                      {t("manage")}
                    </Link>
                    <BrowseLayouts source={{ page: "roster" }} onClick={() => setMenuOpen(false)} />
                  </div>
                </Popover.Popup>
              </Popover.Positioner>
            </Popover.Portal>
          </Popover.Root>
          <ShareLayout
            key={displayLayout?.id ?? "preset"}
            source={displayLayout}
            surface="roster"
            device={screen}
            disabled={saving || !!shared}
            open={shareOpen}
            onOpenChange={setShareOpen}
            showTrigger={false}
          />
        </div>
      )}
      {(change.error || adoptedChoice.change.error) && (
        <p role="alert">
          <RequestErrorText error={change.error ?? adoptedChoice.change.error} />{" "}
          <Button
            variant="outline"
            onClick={() => {
              change.reset();
              adoptedChoice.change.reset();
              void query.refetch();
            }}
          >
            {t("reload")}
          </Button>
        </p>
      )}
      {edit && current && (
        <section className="panel layout-editor" aria-label={t("edit")}>
          <div className="row">
            <h2>{t("edit")}</h2>
            <Button
              variant="outline"
              onClick={() => openEditor()}
            >
              {t("done")}
            </Button>
          </div>
          <form
            className="actions"
            key={current.id + "/" + current.name}
            onSubmit={(e) => {
              e.preventDefault();
              const name = String(
                new FormData(e.currentTarget).get("name") ?? "",
              ).trim();
              if (name && name !== current.name) update({ name });
            }}
          >
            <label>
              {t("name")}{" "}
              <input
                name="name"
                defaultValue={current.name}
                required
                maxLength={80}
              />
            </label>
            <Button type="submit" variant="outline" disabled={saving}>
              {t("rename")}
            </Button>
          </form>
          <div className="segmented" role="group" aria-label={t("device")}>
            {devices.map((d) => (
              <Button
                key={d}
                variant="ghost"
                aria-pressed={device === d}
                onClick={() => setDevice(d)}
              >
                {sharedText(d)}
              </Button>
            ))}
          </div>
          <div role="group" aria-label={t("mode")} className="segmented">
            {(["simple", "advanced"] as Mode[]).map((mode) => (
              <Button
                key={mode}
                variant="ghost"
                disabled={saving}
                aria-pressed={board.mode === mode}
                onClick={() => updateBoard({ ...board, mode })}
              >
                {t(mode)}
              </Button>
            ))}
          </div>
          {board.mode === "advanced" ? (
            <>
              <p>
                {t("moveHelp")}
              </p>
              <GridControls
                board={board}
                labels={titles}
                saving={saving}
                update={updateBoard}
              />
            </>
          ) : (
            <FlowCardsEditor
              key={`${current.id}:${device}`}
              label={t("rosterBlocks")}
              titles={titles}
              blocks={blocks}
              saving={saving}
              update={(next) =>
                update({ devices: { ...current.devices, [device]: next } })
              }
            />
          )}
          <div className="actions">
            <Button
              variant="outline"
              disabled={saving}
              onClick={() =>
                board.mode === "advanced"
                  ? updateBoard({ ...preset.grid[device], mode: "advanced" })
                  : update({
                      devices: {
                        ...current.devices,
                        [device]: preset.devices[device],
                      },
                    })
              }
            >
              {t("restore")}
            </Button>
            <Button
              variant="outline"
              disabled={saving}
              onClick={() => create(current)}
            >
              {t("duplicate")}
            </Button>
            <Button
              variant="outline"
              disabled={saving}
              onClick={() => {
                if (remove) {
                  save({
                    defaults: {
                      computer: defaults.computer === current.id ? null : defaults.computer,
                      phone: defaults.phone === current.id ? null : defaults.phone,
                    },
                    layouts: settings.layouts.filter(
                      (l) => l.id !== current.id,
                    ),
                  }, undefined, () => openEditor());
                } else setRemove(true);
              }}
            >
              {t(remove ? "confirmDelete" : "delete")}
            </Button>
            {remove && (
              <Button variant="outline" onClick={() => setRemove(false)}>
                {sharedText("cancel")}
              </Button>
            )}
          </div>
          {remove && <p>{t("deleteRosterHelp", { preset: t("preset") })}</p>}
        </section>
      )}
      {(!managing || edit) && (board.mode === "advanced" ? (
        <DashboardGrid
          key={(shared?.id ?? displayLayout?.id ?? "preset") + screen}
          board={hideLive ? { ...board, blocks: applyLiveVisibility(board.blocks, true) } : board}
          labels={titles}
          panels={displayPanels}
          edit={edit}
          saving={saving}
          phone={edit && device === "phone"}
          update={updateBoard}
          placement={current ? { path: `${path}/placement-preview`, layout: current.id, device: screen,
            revision: settings.revision, csrf } : undefined}
        />
      ) : (
        <div
          className={
            "dashboard-grid" +
            (edit && device === "phone" ? " phone-preview" : "")
          }
          role="region"
          aria-label={t(edit ? "dashboardPreview" : "dashboard")}
        >
          {applyLiveVisibility(blocks, hideLive)
            .filter((b) => b.visible)
            .map((b) => (
              <div
                key={b.kind}
                data-block={b.kind}
                className={"dashboard-block width-" + b.width}
              >
                {displayPanels[b.kind]}
              </div>
            ))}
        </div>
      ))}
    </>
  );
}

export function DashboardLayoutPreferences() {
  const t = useCopy(layoutEditorCopy);
  const { data: session } = useSession();
  return <section id="dashboard-layouts" className="panel">
    <h2>{t("rosterLayouts")}</h2>
    <DashboardLayout csrf={session?.csrf_token ?? ""} />
  </section>;
}
