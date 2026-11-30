import { useState, useSyncExternalStore, type ReactNode } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { api } from "./lib/api";
import { Button } from "./components/ui/button";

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

type Block = { kind: Kind; width: 1 | 2; visible: boolean };
type Devices = Record<Device, Block[]>;
type Layout = { id: string; name: string; devices: Devices; grid: Grids };
type Settings = {
  revision: number;
  selected: string | null;
  layouts: Layout[];
};
type Response = {
  settings: Settings;
  preset: { name: string; devices: Devices; grid: Grids };
};
const key = ["dashboard-layouts"];
const path = "/api/roster/layouts";
const phone = window.matchMedia("(max-width: 760px)");
function watchPhone(changed: () => void) {
  phone.addEventListener("change", changed);
  return () => phone.removeEventListener("change", changed);
}
function nextName(layouts: Layout[], base: string) {
  let name = base;
  for (let n = 2; layouts.some((l) => l.name === name); n++)
    name = base.slice(0, 72) + " " + n;
  return name;
}
function MoveBlocks({
  blocks,
  update,
  saving,
}: {
  blocks: Block[];
  update: (blocks: Block[]) => void;
  saving: boolean;
}) {
  const [drag, setDrag] = useState<Kind | null>(null);
  function move(from: Kind, to: Kind) {
    if (saving || from === to) return;
    const next = [...blocks];
    const index = next.findIndex((b) => b.kind === from);
    const target = next.findIndex((b) => b.kind === to);
    if (index < 0 || target < 0) return;
    const [block] = next.splice(index, 1);
    next.splice(target, 0, block);
    update(next);
  }
  function change(kind: Kind, patch: Partial<Block>) {
    update(blocks.map((b) => (b.kind === kind ? { ...b, ...patch } : b)));
  }
  return (
    <ol className="layout-blocks" aria-label="Dashboard blocks">
      {blocks.map((b, i) => (
        <li
          key={b.kind}
          draggable={!saving}
          onDragStart={(e) => {
            setDrag(b.kind);
            e.dataTransfer.setData("text/plain", b.kind);
            e.dataTransfer.effectAllowed = "move";
          }}
          onDragEnd={() => setDrag(null)}
          onDragOver={(e) => {
            if (drag) e.preventDefault();
          }}
          onDrop={(e) => {
            e.preventDefault();
            if (drag) move(drag, b.kind);
            setDrag(null);
          }}
        >
          <strong>{titles[b.kind]}</strong>
          <div className="actions">
            <Button
              variant="outline"
              disabled={saving || i === 0}
              aria-label={"Move " + titles[b.kind] + " up"}
              onClick={() => move(b.kind, blocks[i - 1].kind)}
            >
              ↑
            </Button>
            <Button
              variant="outline"
              disabled={saving || i === blocks.length - 1}
              aria-label={"Move " + titles[b.kind] + " down"}
              onClick={() => move(b.kind, blocks[i + 1].kind)}
            >
              ↓
            </Button>
            <Button
              variant="outline"
              disabled={saving}
              aria-label={
                titles[b.kind] + ": " + b.width + " of 2 columns wide"
              }
              onClick={() => change(b.kind, { width: b.width === 2 ? 1 : 2 })}
            >
              {b.width}/2
            </Button>
            <Button
              variant="outline"
              disabled={saving}
              onClick={() => change(b.kind, { visible: !b.visible })}
            >
              {(b.visible ? "Hide " : "Show ") + titles[b.kind]}
            </Button>
          </div>
        </li>
      ))}
    </ol>
  );
}

export default function DashboardLayout({
  csrf,
  panels,
}: {
  csrf: string;
  panels: Record<Kind, ReactNode>;
}) {
  const queries = useQueryClient();
  const query = useQuery({ queryKey: key, queryFn: () => api<Response>(path) });
  const [edit, setEdit] = useState(false);
  const [device, setDevice] = useState<Device>("computer");
  const [remove, setRemove] = useState(false);
  const isPhone = useSyncExternalStore(watchPhone, () => phone.matches);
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
  if (query.error) return <p role="alert">{query.error.message}</p>;
  if (!query.data) return <p role="status">Loading dashboard layout…</p>;
  const { settings, preset } = query.data;
  const current = settings.layouts.find((l) => l.id === settings.selected);
  const screen: Device = edit ? device : isPhone ? "phone" : "computer";
  const blocks = (current ?? preset).devices[screen];
  const saving = change.isPending;
  const board = (current ?? preset).grid[screen];
  function save(part: Partial<Settings>, anchor?: Kind) {
    if (!saving)
      change.mutate({
        ...settings,
        ...part,
        placement:
          current && anchor
            ? { layout: current.id, device: screen, kind: anchor }
            : undefined,
      });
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
  function create(copy: boolean) {
    let name =
      copy && current
        ? nextName(settings.layouts, current.name.slice(0, 72) + " (copy)")
        : "";
    if (!name) {
      let n = 1;
      while (settings.layouts.some((l) => l.name === "Layout " + n)) n++;
      name = "Layout " + n;
    }
    const layout: Layout = {
      id: crypto.randomUUID(),
      name,
      devices: copy && current ? current.devices : preset.devices,
      grid: copy && current ? current.grid : preset.grid,
    };
    save({ selected: layout.id, layouts: [...settings.layouts, layout] });
    setRemove(false);
    setEdit(true);
    setDevice(isPhone ? "phone" : "computer");
  }
  return (
    <>
      <div className="actions layout-toolbar">
        <label>
          Layout{" "}
          <select
            disabled={saving}
            value={settings.selected ?? ""}
            onChange={(e) => {
              save({ selected: e.target.value || null });
              setEdit(false);
              setRemove(false);
            }}
          >
            <option value="">{preset.name}</option>
            {settings.layouts.map((l) => (
              <option key={l.id} value={l.id}>
                {l.name}
              </option>
            ))}
          </select>
        </label>
        {(!edit || !current) && (
          <Button
            variant="outline"
            disabled={saving}
            onClick={() => {
              if (!current) create(false);
              else {
                setDevice(isPhone ? "phone" : "computer");
                setEdit(true);
              }
            }}
          >
            Edit layout
          </Button>
        )}
        <Button
          variant="outline"
          disabled={saving}
          onClick={() => create(false)}
        >
          New layout
        </Button>
      </div>
      {change.error && (
        <p role="alert">
          {change.error.message}{" "}
          <Button
            variant="outline"
            onClick={() => {
              change.reset();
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
              onClick={() => {
                setEdit(false);
                setRemove(false);
              }}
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
          <div className="actions">
            {(["computer", "phone"] as const).map((d) => (
              <Button
                key={d}
                variant={device === d ? "default" : "outline"}
                aria-pressed={device === d}
                onClick={() => setDevice(d)}
              >
                {d === "computer" ? "Computer" : "Phone"}
              </Button>
            ))}
          </div>
          <div role="group" aria-label="Layout mode" className="actions">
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
                saving={saving}
                update={updateBoard}
              />
            </>
          ) : (
            <MoveBlocks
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
              onClick={() => create(true)}
            >
              Duplicate
            </Button>
            <Button
              variant="outline"
              disabled={saving}
              onClick={() => {
                if (remove) {
                  save({
                    selected: null,
                    layouts: settings.layouts.filter(
                      (l) => l.id !== current.id,
                    ),
                  });
                  setEdit(false);
                }
                setRemove(!remove);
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
        </section>
      )}
      {board.mode === "advanced" ? (
        <DashboardGrid
          key={(current?.id ?? "preset") + screen}
          board={board}
          panels={panels}
          edit={edit}
          saving={saving}
          phone={edit && device === "phone"}
          update={updateBoard}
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
          {blocks
            .filter((b) => b.visible)
            .map((b) => (
              <div
                key={b.kind}
                data-block={b.kind}
                className={"dashboard-block width-" + b.width}
              >
                {panels[b.kind]}
              </div>
            ))}
        </div>
      )}
    </>
  );
}
