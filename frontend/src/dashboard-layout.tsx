import { useState, type ReactNode } from "react";
import { Popover } from "@base-ui/react/popover";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { ChevronDown, LayoutTemplate } from "lucide-react";
import { api } from "./lib/api";
import { Button, buttonVariants } from "./components/ui/button";
import { FlowCardsEditor, type FlowBlock } from "./flow-cards-editor";
import { useLayoutDevice } from "./lib/layout-device";
import { useSession } from "./lib/session";
import { applyLiveVisibility } from "./lib/dashboard-visibility";
import { galleryPath, useGalleryChange, type Adoptions, type RosterBoard } from "./lib/layout-gallery";
import { ShareLayout, StopUsingLayout } from "./layout-sharing";

import {
  DashboardGrid,
  GridControls,
  titles,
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
const deviceNames: Record<Device, string> = { computer: "Computer", phone: "Phone" };
const previewPanels = Object.fromEntries(
  Object.entries(titles).map(([kind, title]) => [kind, <section className="panel"><h3>{title}</h3></section>]),
) as Record<Kind, ReactNode>;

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
  const { data: session } = useSession();
  const queries = useQueryClient();
  const adoptedChoice = useGalleryChange();
  const query = useQuery({ queryKey: key, queryFn: () => api<Response>(path), refetchInterval: 30000 });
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
    onSuccess: (data) => queries.setQueryData(key, data),
  });
  if (!query.data) return query.error ? <p role="alert"><RequestErrorText error={query.error} /></p>
    : <p role="status">Loading dashboard layout…</p>;
  const { settings, preset } = query.data;
  const defaults = settings.defaults ?? { computer: settings.selected, phone: settings.selected };
  const active = settings.layouts.find((layout) => layout.id === defaults[viewport]);
  const current = settings.layouts.find((layout) => layout.id === editingId);
  const edit = !!current;
  const displayLayout = current ?? active;
  const screen = edit ? device : viewport;
  const shared = edit ? null : query.data.adoptions?.[screen];
  const blocks = shared?.board.blocks ?? (displayLayout ?? preset).devices[screen];
  const saving = !csrf || !!session?.user?.locked || change.isPending || adoptedChoice.change.isPending;
  const board = shared?.board.grid ?? (displayLayout ?? preset).grid[screen];
  const liveHidden = settings.live_hidden ?? { computer: false, phone: false };
  const layoutShowsLive = (board.mode === "advanced" ? board.blocks : blocks)
    .some((block) => block.kind === "live" && block.visible);
  const hideLive = !edit && !managing && liveHidden[viewport];
  const displayPanels = panels ?? previewPanels;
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
        ? nextName(settings.layouts, copy.name.slice(0, 72) + " (copy)")
        : "";
    if (!name) {
      let n = 1;
      while (settings.layouts.some((l) => l.name === "Layout " + n)) n++;
      name = "Layout " + n;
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
  const activeLabel = shared ? `${shared.title} · Gallery` : active?.name ?? preset.name;
  return (
    <>
      {managing ? (
        <div className="actions layout-toolbar">
          {devices.map((target) => {
            const incoming = query.data?.adoptions?.[target];
            return <label key={target}>
              {deviceNames[target]} default{" "}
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
                {incoming && <option value="gallery" disabled>{incoming.title} · Gallery</option>}
                <option value="">{preset.name}</option>
                {settings.layouts.map((l) => (
                  <option key={l.id} value={l.id}>
                    {l.name}
                  </option>
                ))}
              </select>
            </label>;
          })}
          {settings.layouts.length > 0 && <label>
            Edit layout{" "}
            <select value={current?.id ?? ""} onChange={(event) => openEditor(event.target.value || undefined)}>
              <option value="">Choose a layout</option>
              {settings.layouts.map((layout) => <option key={layout.id} value={layout.id}>{layout.name}</option>)}
            </select>
          </label>}
          <Button variant="outline" disabled={saving} onClick={() => create()}>
            New layout
          </Button>
          <Link to="/layouts" search={{ surface: "roster" }}>Layouts gallery</Link>
          {edit && <ShareLayout key={displayLayout?.id ?? "preset"}
            source={displayLayout} surface="roster" device={screen} disabled={saving || !!shared} />}
        </div>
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
              {hideLive ? "Show live panel" : "Hide live panel"}
            </Button>
          ) : <span className="badge">Live panel hidden</span>)}
          <Popover.Root open={menuOpen} onOpenChange={setMenuOpen}>
            <Popover.Trigger className={buttonVariants({ variant: "outline", size: "sm" })}>
              <LayoutTemplate aria-hidden="true" />
              Layout: {activeLabel}
              <ChevronDown aria-hidden="true" />
            </Popover.Trigger>
            <Popover.Portal>
              <Popover.Positioner className="layout-popover-position" side="bottom" align="end" sideOffset={6} collisionPadding={8}>
                <Popover.Popup className="layout-popover-popup">
                  <label>
                    {deviceNames[viewport]} layout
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
                      {shared && <option value="gallery" disabled>{shared.title} · Gallery</option>}
                      <option value="">{preset.name}</option>
                      {settings.layouts.map((l) => (
                        <option key={l.id} value={l.id}>
                          {l.name}
                        </option>
                      ))}
                    </select>
                  </label>
                  {shared && (
                    <div className="actions">
                      <StopUsingLayout id={shared.id} disabled={saving} onStop={() => setMenuOpen(false)} />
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
                        Edit layout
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
                      New layout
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
                      Share this layout
                    </Button>
                  </div>
                  <div className="layout-popover-links">
                    <Link to="/preferences" search={{ section: "appearance" }} hash="dashboard-layouts" onClick={() => setMenuOpen(false)}>
                      Manage dashboard layouts
                    </Link>
                    <Link to="/layouts" search={{ surface: "roster" }} onClick={() => setMenuOpen(false)}>
                      Layouts gallery
                    </Link>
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
      {(change.error || query.error || adoptedChoice.change.error) && (
        <p role="alert">
          <RequestErrorText error={change.error ?? query.error ?? adoptedChoice.change.error} />{" "}
          <Button
            variant="outline"
            onClick={() => {
              change.reset();
              adoptedChoice.change.reset();
              void query.refetch();
            }}
          >
            Reload latest layouts
          </Button>
        </p>
      )}
      {edit && current && (
        <section className="panel layout-editor" aria-label="Edit layout">
          <div className="row">
            <h2>Edit layout</h2>
            <Button
              variant="outline"
              onClick={() => openEditor()}
            >
              Done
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
              Layout name{" "}
              <input
                name="name"
                defaultValue={current.name}
                required
                maxLength={80}
              />
            </label>
            <Button type="submit" variant="outline" disabled={saving}>
              Rename
            </Button>
          </form>
          <div className="segmented" role="group" aria-label="Layout device">
            {devices.map((d) => (
              <Button
                key={d}
                variant={device === d ? "default" : "outline"}
                aria-pressed={device === d}
                onClick={() => setDevice(d)}
              >
                {deviceNames[d]}
              </Button>
            ))}
          </div>
          <div role="group" aria-label="Layout mode" className="segmented">
            {(["simple", "advanced"] as Mode[]).map((mode) => (
              <Button
                key={mode}
                variant={board.mode === mode ? "default" : "outline"}
                disabled={saving}
                aria-pressed={board.mode === mode}
                onClick={() => updateBoard({ ...board, mode })}
              >
                {mode === "simple" ? "Simple" : "Advanced"}
              </Button>
            ))}
          </div>
          {board.mode === "advanced" ? (
            <>
              <p>
                Drag a block by its title to move it, or its lower corner to
                resize it. You can also enter its position below.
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
              label="Dashboard blocks"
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
              Restore device defaults
            </Button>
            <Button
              variant="outline"
              disabled={saving}
              onClick={() => create(current)}
            >
              Duplicate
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
              {remove ? "Confirm deletion" : "Delete layout"}
            </Button>
            {remove && (
              <Button variant="outline" onClick={() => setRemove(false)}>
                Cancel
              </Button>
            )}
          </div>
          {remove && <p>Device defaults using this layout return to {preset.name}.</p>}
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
          aria-label={edit ? "Dashboard preview" : "Dashboard"}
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
  const { data: session } = useSession();
  return <section id="dashboard-layouts" className="panel">
    <h2>Roster dashboard layouts</h2>
    <DashboardLayout csrf={session?.csrf_token ?? ""} />
  </section>;
}
