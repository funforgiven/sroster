import { useState, type ReactNode } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { Button } from "./components/ui/button";
import { FlowCardsEditor, type FlowBlock } from "./flow-cards-editor";
import { api } from "./lib/api";
import { useSession } from "./lib/session";
import { useLayoutDevice } from "./lib/layout-device";
import {
  activeLayout, deleteLayout, deviceNames, devices, overrideFor, setOverride, titles,
  type Card, type Device, type Devices, type Layout, type Settings,
} from "./lib/overview-layouts";

type Response = { settings: Settings; preset: { name: string; devices: Devices } };
const path = "/api/preferences/overview-layouts";
const key = ["overview-layouts"];
const asItComes = "preset";
const inherited = "inherited";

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

export function OverviewLayoutPreferences() {
  const { query, save, disabled } = useOverviewLayouts();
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

  function update(layout: Layout) {
    save.mutate({ ...settings, layouts: settings.layouts.map((existing) => existing.id === layout.id ? layout : existing) });
  }

  function create(copy?: Layout) {
    if (disabled || !data) return;
    const base = copy ? `${copy.name.slice(0, 64)} copy` : "Overview layout";
    let name = base;
    for (let i = 2; settings.layouts.some((layout) => layout.name === name); i++) name = `${base} ${i}`;
    const layout = { id: crypto.randomUUID(), name, devices: copy?.devices ?? preset.devices };
    save.mutate({ ...settings, layouts: [...settings.layouts, layout] }, {
      onSuccess: () => { setSelected(layout.id); setDevice(screen); setConfirm(false); },
    });
  }
  return <section id="overview-layouts" className="panel layout-editor">
    <h2>Character Overview layouts</h2>
    <div className="actions">
      {devices.map((device) => <label key={device}>
        {deviceNames[device]} default{" "}
        <select disabled={disabled} value={settings.defaults[device] ?? asItComes}
          onChange={(event) => save.mutate({ ...settings, defaults: {
            ...settings.defaults, [device]: event.target.value === asItComes ? null : event.target.value,
          } })}>
          <Choices data={data} />
        </select>
      </label>)}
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
    {editing && <>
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
      <FlowCardsEditor blocks={editing.devices[device]} titles={titles} label={`${deviceNames[device]} Overview cards`}
        saving={disabled} update={(blocks) => update({ ...editing, devices: { ...editing.devices, [device]: blocks } })} />
      <div className="actions">
        <Button variant="outline" disabled={disabled} onClick={() => update({ ...editing,
          devices: { ...editing.devices, [device]: preset.devices[device] },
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
  </section>;
}

function fallback(device: Device): FlowBlock<Card>[] {
  return (Object.keys(titles) as Card[]).map((kind) => ({
    kind, visible: true, width: device === "phone" || kind === "map" || kind === "console" ? 2 : 1,
  }));
}

export function OverviewLayout({ id, cards }: { id: number; cards: Record<Card, ReactNode> }) {
  const { query, save, disabled } = useOverviewLayouts();
  const device = useLayoutDevice();
  const data = query.data;
  if (query.isPending) return <p role="status">Loading Overview layout…</p>;
  const active = data && activeLayout(data.settings, id, device);
  const selected = data && overrideFor(data.settings, id, device);
  const defaultId = data?.settings.defaults[device];
  const inheritedName = data?.settings.layouts.find((layout) => layout.id === defaultId)?.name ?? "As it comes";
  const board = (data?.settings.layouts.find((layout) => layout.id === active)?.devices ?? data?.preset.devices)?.[device] ?? fallback(device);
  const visible = board.filter((block) => block.visible);
  const failure = save.error ?? query.error;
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
    </div>
    {failure && <ReloadLayouts message={failure.message}
      reload={() => { save.reset(); void query.refetch(); }} />}
    {!!visible.length ? <div className="dashboard-grid">
      {visible.map((block) => <section className={`dashboard-block width-${block.width}`} aria-label={titles[block.kind]}
        key={block.kind}>{cards[block.kind]}</section>)}
    </div> : <p>This Overview layout has every card hidden.</p>}
  </>;
}
