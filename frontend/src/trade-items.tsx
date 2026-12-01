import { useEffect, useId, useState, type FormEvent } from "react";
import { Dialog } from "@base-ui/react/dialog";
import { Menu } from "@base-ui/react/menu";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api, type Character } from "./lib/api";
import { ProfileSaveFeedback, useProfileSave } from "./profile-settings";
import { RequestErrorText } from "./request-error-text";

type Item = { id: number; name: string | null; code: string | null; enabled: boolean | null; quantity: number | null };
type Snapshot = { status: "unavailable" | "waiting" | "ready"; revision: string | null; at: number | null;
  items: Item[] | null; editable: boolean; fresh: boolean };
type Changes = { enabled?: boolean; quantity?: number };
type Command = { action: "edit_trade_items"; request_id: string;
  parameters: { expected_revision: string; item_ids: number[]; changes: Changes } };
type Edit = { revision: string; rows: Item[]; buy: "" | "yes" | "no"; quantity: string };

const columns = { name: "Name", enabled: "Buy", quantity: "Quantity", id: "ID" };
type Sort = keyof typeof columns;
const quantityMax = 2147483647;
const label = (item: Item) => item.name ?? item.code ?? `Item ${item.id}`;
const buyLabel = (value: boolean | null) => value === null ? "—" : value ? "Yes" : "No";
const canSelect = (item: Item) => item.code !== null && (item.enabled !== null || item.quantity !== null);

export function TradeItems({ id, character, canWrite, csrf }: {
  id: string; character: Character; canWrite: boolean; csrf: string;
}) {
  const [input, setInput] = useState("");
  const [search, setSearch] = useState("");
  const [sort, setSort] = useState<Sort>("id");
  const [descending, setDescending] = useState(false);
  const [selection, setSelection] = useState<{ revision: string; ids: Set<number>; anchor?: number } | null>(null);
  const [actionMenu, setActionMenu] = useState<{ id: number; anchor?: Element } | null>(null);
  const [draft, setDraft] = useState<Edit | null>(null);
  const client = useQueryClient();
  const save = useProfileSave<Command>(id, csrf, canWrite);
  const result = useQuery({
    queryKey: ["trade-items", id, search, sort, descending, character.trade_items_revision, character.trade_items_edit],
    queryFn: ({ signal }) => api<Snapshot>(`/api/characters/${encodeURIComponent(id)}/trade-items?${new URLSearchParams({
      q: search, sort, descending: String(descending),
    })}`, { signal }),
    meta: { characterAccess: true },
    refetchInterval: 10000,
  });
  const page = result.error ? undefined : result.data;
  const revision = page?.editable && page.fresh && character.online && canWrite && csrf
    && page.revision === character.trade_items_revision ? page.revision : null;
  const items = page?.items ?? [];
  const eligible = items.filter(canSelect);
  const active = selection?.revision === revision ? selection : null;
  const selected = eligible.filter((item) => active?.ids.has(item.id));
  const edit = draft?.revision === revision ? draft : null;

  useEffect(() => {
    if (save.status === "done") void client.invalidateQueries({ queryKey: ["trade-items", id] });
  }, [client, id, save.status]);

  function select(item: Item, shift: boolean, extend: boolean) {
    if (!revision || save.blocked || !canSelect(item)) return;
    const anchor = eligible.findIndex(({ id }) => id === active?.anchor);
    const index = eligible.findIndex(({ id }) => id === item.id);
    const ids = new Set(extend ? active?.ids : undefined);
    if (shift && anchor >= 0 && index >= 0) {
      for (const row of eligible.slice(Math.min(anchor, index), Math.max(anchor, index) + 1)) ids.add(row.id);
      setSelection({ revision, ids, anchor: active?.anchor });
      return;
    }
    if (extend && ids.has(item.id)) ids.delete(item.id);
    else ids.add(item.id);
    setSelection({ revision, ids, anchor: item.id });
  }

  function selectAll() {
    if (revision && !save.blocked) setSelection({ revision, ids: new Set(eligible.map(({ id }) => id)) });
  }

  function applySearch(event: FormEvent) {
    event.preventDefault();
    if (input.trim() !== search) { setSelection(null); setActionMenu(null); }
    setSearch(input.trim());
  }

  function beginEdit(rows: Item[], buy: Edit["buy"] = "") {
    if (revision && !save.blocked && rows.length) setDraft({ revision, rows, buy, quantity: "" });
  }

  function openMenu(item: Item, anchor?: Element) {
    if (!active?.ids.has(item.id)) select(item, false, false);
    setActionMenu({ id: item.id, anchor });
  }

  return <section className="panel stack">
    <h2>Trade items</h2>
    <form className="actions" onSubmit={applySearch}>
      <label>Search items <input value={input} maxLength={255} placeholder="Item name or ID"
        onChange={(event) => setInput(event.target.value)} /></label>
      <Button type="submit">Search</Button>
      <Button type="button" variant="outline" disabled={!input && !search} onClick={() => {
        setInput(""); setSearch(""); setSelection(null); setActionMenu(null);
      }}>Clear search</Button>
      <Button type="button" variant="outline" disabled={result.isFetching} onClick={() => void result.refetch()}>Refresh</Button>
    </form>
    {result.error ? <p role="alert"><RequestErrorText error={result.error} /></p>
      : !page ? <p role="status">Loading trade items…</p>
      : page.status === "waiting" ? <p>Waiting for the reported trade item table.</p>
      : page.status === "unavailable" ? <p>Trade item observations are unavailable for this character.</p>
      : <>
        <p className="muted">{items.length.toLocaleString()} {items.length === 1 ? "item" : "items"}
          {!page.fresh && " · Last reported, character stale"}</p>
        {revision && <div className="actions" aria-label="Trade item selection">
          <Button variant="outline" disabled={save.blocked || !eligible.length} onClick={selectAll}
            aria-keyshortcuts="Control+A Meta+A">Select all results</Button>
          <Button variant="outline" disabled={!selected.length || save.blocked} onClick={() => setSelection(null)}>Clear selection</Button>
          <Button disabled={!selected.length || save.blocked} onClick={() => beginEdit(selected)}>Change…</Button>
          {selected.length > 0 && <span role="status">{selected.length.toLocaleString()} selected</span>}
        </div>}
        {items.length ? <div className="table-scroll"><table onKeyDown={(event) => {
          if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "a" && revision && !save.blocked) {
            event.preventDefault();
            selectAll();
          }
        }}>
          <thead><tr>{revision && <th scope="col">Select</th>}
            {(Object.keys(columns) as Sort[]).map((field) => <th scope="col" key={field}
              aria-sort={sort === field ? descending ? "descending" : "ascending" : undefined}>
              <button type="button" className="item-name" onClick={() => {
                setDescending(sort === field && !descending); setSort(field); setActionMenu(null);
              }}>{columns[field]}</button>
            </th>)}{revision && <th scope="col">Actions</th>}
          </tr></thead>
          <tbody>{items.map((item) => {
            const checked = active?.ids.has(item.id) ?? false;
            const menu = actionMenu?.id === item.id ? actionMenu : null;
            const targets = checked ? selected : [item];
            return <tr key={item.id} data-trade-selected={checked ? "true" : undefined}
              onClick={(event) => {
                if (event.target instanceof Element && !event.target.closest("button,input,[role=menuitem]")) {
                  if (event.shiftKey || event.ctrlKey || event.metaKey) event.preventDefault();
                  select(item, event.shiftKey, event.ctrlKey || event.metaKey);
                }
              }} onContextMenu={revision && canSelect(item) ? (event) => {
                event.preventDefault();
                openMenu(item, event.target instanceof Element ? event.target : event.currentTarget);
              } : undefined}>
              {revision && <td><input type="checkbox" aria-label={`Select ${label(item)} (${item.id})`}
                checked={checked} disabled={save.blocked || !canSelect(item)} onChange={(event) => {
                  const native = event.nativeEvent;
                  select(item, "shiftKey" in native && native.shiftKey === true, true);
                }} onKeyDown={(event) => {
                  if (event.key === " " && event.shiftKey) { event.preventDefault(); select(item, true, true); }
                }} /></td>}
              <th scope="row" title={item.code ?? undefined}>{label(item)}</th><td>{buyLabel(item.enabled)}</td>
              <td>{item.quantity?.toLocaleString() ?? "—"}</td><td>{item.id}</td>
              {revision && <td>{canSelect(item) && <ItemActions item={item} open={menu !== null} anchor={menu?.anchor}
                onOpen={(open) => { if (open) openMenu(item); else setActionMenu((current) => current?.id === item.id ? null : current); }}
                blocked={save.blocked} targets={targets} run={(buy) => beginEdit(targets, buy)} />}</td>}
            </tr>;
          })}</tbody>
        </table></div> : <p>{search ? "No trade items match this search." : "No saved trade items."}</p>}
      </>}
    {canWrite && <ProfileSaveFeedback save={save} label="Trade item save" />}
    <ReviewTradeItems edit={edit} character={character} blocked={save.blocked} update={setDraft} confirm={(changes) => {
      if (!edit || save.blocked) return;
      save.submit({ action: "edit_trade_items", request_id: crypto.randomUUID(), parameters: {
        expected_revision: edit.revision, item_ids: edit.rows.map(({ id }) => id), changes,
      } });
      setDraft(null);
    }} />
  </section>;
}

function ItemActions({ item, open, anchor, onOpen, blocked, targets, run }: {
  item: Item; open: boolean; anchor?: Element; onOpen: (open: boolean) => void;
  blocked: boolean; targets: Item[]; run: (buy: Edit["buy"]) => void;
}) {
  const trigger = useId();
  const hasFlags = targets.every((row) => row.enabled !== null);
  return <Menu.Root open={open} triggerId={trigger} onOpenChange={onOpen} modal={false}>
    <Menu.Trigger id={trigger} render={<Button size="sm" variant="outline" aria-label={`Actions for ${label(item)} (${item.id})`} />}>Actions</Menu.Trigger>
    <Menu.Portal><Menu.Positioner className="theme-positioner" anchor={anchor} align="end" sideOffset={8}>
      <Menu.Popup className="theme-menu" aria-label={`Trade options for ${label(item)}`}>
        <Menu.Item className="theme-menu-item" disabled={blocked} onClick={() => run("")}>Change…</Menu.Item>
        <Menu.Item className="theme-menu-item" disabled={blocked || !hasFlags || targets.every((row) => row.enabled === true)}
          onClick={() => run("yes")}>Enable buying</Menu.Item>
        <Menu.Item className="theme-menu-item" disabled={blocked || !hasFlags || targets.every((row) => row.enabled === false)}
          onClick={() => run("no")}>Disable buying</Menu.Item>
      </Menu.Popup>
    </Menu.Positioner></Menu.Portal>
  </Menu.Root>;
}

function ReviewTradeItems({ edit, character, blocked, update, confirm }: {
  edit: Edit | null; character: Character; blocked: boolean; update: (edit: Edit | null) => void; confirm: (changes: Changes) => void;
}) {
  const hasFlags = edit?.rows.every((row) => row.enabled !== null);
  const hasQuantities = edit?.rows.every((row) => row.quantity !== null);
  const enabled = edit?.buy ? edit.buy === "yes" : undefined;
  const quantity = edit?.quantity ? Number(edit.quantity) : undefined;
  const validQuantity = quantity === undefined || (hasQuantities && Number.isInteger(quantity) && quantity >= 0 && quantity <= quantityMax);
  const differs = edit?.rows.some((row) => (enabled !== undefined && row.enabled !== enabled)
    || (quantity !== undefined && row.quantity !== quantity));
  return <Dialog.Root open={edit !== null} onOpenChange={(open) => { if (!open) update(null); }}>
    <Dialog.Portal>
      <Dialog.Backdrop className="pin-backdrop" />
      <Dialog.Popup className="panel pin-dialog trade-items-review stack">
        <Dialog.Title>Review trade purchases</Dialog.Title>
        {edit && <>
          <Dialog.Description>Save changes for {character.name} on {character.server}.</Dialog.Description>
          <div className="actions">
            <label>Buy <select value={edit.buy} disabled={!hasFlags || blocked}
              onChange={(event) => update({ ...edit, buy: event.target.value as Edit["buy"] })}>
              <option value="">Keep current</option><option value="yes">Yes</option><option value="no">No</option>
            </select></label>
            <label>Quantity <input type="number" min={0} max={quantityMax} step={1} placeholder="Keep current"
              value={edit.quantity} disabled={!hasQuantities || blocked}
              onChange={(event) => update({ ...edit, quantity: event.target.value })} /></label>
          </div>
          <ul className="trade-item-review-rows">{edit.rows.map((item) => <li key={item.id}>{label(item)} ({item.id})
            {enabled !== undefined && ` · Buy ${buyLabel(item.enabled)} → ${buyLabel(enabled)}`}
            {quantity !== undefined && validQuantity && ` · Quantity ${item.quantity ?? "—"} → ${quantity}`}
          </li>)}</ul>
          <div className="actions">
            <Button disabled={blocked || !differs || !validQuantity || (enabled !== undefined && !hasFlags)}
              onClick={() => confirm({ enabled, quantity })}>Confirm save</Button>
            <Dialog.Close render={<Button variant="outline" />}>Cancel</Dialog.Close>
          </div>
        </>}
      </Dialog.Popup>
    </Dialog.Portal>
  </Dialog.Root>;
}
