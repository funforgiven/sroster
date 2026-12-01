import { useEffect, useId, useRef, useState } from "react";
import { Dialog } from "@base-ui/react/dialog";
import { Menu } from "@base-ui/react/menu";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api, type Character } from "./lib/api";
import { ProfileSaveFeedback, useProfileSave } from "./profile-settings";
import { RequestErrorText } from "./request-error-text";

const categoryLabels = {
  gold: "Gold", wearable: "Wearable", potion: "Potion", alchemy: "Alchemy",
  pet: "Pet", quest: "Quest", event: "Event", other: "Other",
};
type Category = keyof typeof categoryLabels;
const sortLabels = {
  id: "Item ID", name: "Name", stall_price: "Stall price", consignment_price: "Consignment price", quantity: "Quantity",
};
type Sort = keyof typeof sortLabels;
type Rule = {
  id: number; code: string | null; name: string | null;
  stall: boolean | null; stall_price: string | null;
  consignment: boolean | null; consignment_price: string | null; quantity: number | null;
};
type Snapshot = {
  status: "unavailable" | "waiting" | "ready";
  at: number | null; fresh: boolean; editable: boolean; revision: string | null; total: number; rows: Rule[];
  categories: Category[]; previous_offset: number | null; next_offset: number | null;
};
const editFields = {
  stall: "Stall", stall_price: "Stall price", consignment: "Consignment",
  consignment_price: "Consignment price", quantity: "Quantity",
} as const;
type Field = keyof typeof editFields;
const fields = Object.keys(editFields) as Field[];
type Changes = Partial<{ [Key in Field]: NonNullable<Rule[Key]> }>;
type Command = { action: "edit_stall_rules"; request_id: string;
  parameters: { expected_revision: string; item_ids: number[]; changes: Changes } };
type Selection = { scope: string; rows: Map<number, Rule>; anchor?: number };
type Edit = { scope: string; rows: Rule[]; values: Partial<Record<Field, string>> };

const flag = (value: boolean | null) => value === null ? "—" : value ? "Yes" : "No";
const gold = (value: string | null) => value === null ? "—" : BigInt(value).toLocaleString();
const itemLabel = (row: Rule) => row.name ?? row.code ?? `Item ${row.id}`;
const selectable = (row: Rule) => row.code !== null && fields.some((field) => row[field] !== null);

export function StallFilter({ id, character, csrf, canWrite, initialSearch = "" }: {
  id: string; character: Character; csrf: string; canWrite: boolean; initialSearch?: string;
}) {
  const [input, setInput] = useState(initialSearch);
  const [search, setSearch] = useState(initialSearch);
  const [category, setCategory] = useState<Category | "">("");
  const [sort, setSort] = useState<Sort>("id");
  const [descending, setDescending] = useState(false);
  const [offset, setOffset] = useState(0);
  const [selection, setSelection] = useState<Selection | null>(null);
  const [draft, setDraft] = useState<Edit | null>(null);
  const [menu, setMenu] = useState<{ id: number; anchor?: Element } | null>(null);
  const [selectionStatus, setSelectionStatus] = useState<{ scope: string; controller: AbortController; error?: string } | null>(null);
  const selectionRead = useRef<AbortController | null>(null);
  const client = useQueryClient();
  const save = useProfileSave<Command>(id, csrf, canWrite);
  const query = new URLSearchParams({ q: search, sort, descending: String(descending) });
  if (category) query.set("category", category);
  const path = `/api/characters/${encodeURIComponent(id)}/stall-rules?${query}`;
  const request = useQuery({
    queryKey: ["stall-rules", id, path, offset, character.stall_rules_revision, character.stall_rules_edit],
    meta: { characterAccess: true },
    queryFn: ({ signal }) => api<Snapshot>(`${path}&offset=${offset}`, { signal }),
    refetchInterval: 15000,
  });
  const page = request.error ? undefined : request.data;
  const revision = page?.editable && page.fresh && character.online && canWrite && csrf
    && page.revision === character.stall_rules_revision ? page.revision : null;
  const scope = revision === null ? null : JSON.stringify([revision, path]);
  const active = selection?.scope === scope ? selection : null;
  const edit = draft?.scope === scope ? draft : null;
  const selected = active?.rows.size ?? 0;
  const status = selectionStatus?.scope === scope ? selectionStatus : null;
  const selecting = status !== null && status.error === undefined;
  const blocked = selecting || save.blocked;

  useEffect(() => {
    if (save.status === "done") void client.invalidateQueries({ queryKey: ["stall-rules", id] });
  }, [client, id, save.status]);

  useEffect(() => () => {
    selectionRead.current?.abort();
    selectionRead.current = null;
  }, [scope]);

  async function selectResults(range?: { start: number; end: number; extend: boolean }) {
    if (scope === null || blocked) return;
    selectionRead.current?.abort();
    const controller = new AbortController();
    selectionRead.current = controller;
    setSelectionStatus({ scope, controller });
    const rangeQuery = range ? `&range_start=${range.start}&range_end=${range.end}` : "";
    try {
      const result = await api<{ revision: string; rows: Rule[] }>(`${path}&selection=true${rangeQuery}`, {
        signal: controller.signal,
      });
      if (controller.signal.aborted) return;
      if (result.revision !== revision) throw new Error("The filter changed. Refresh the view and select again.");
      const rows = new Map(range?.extend ? active?.rows : undefined);
      for (const row of result.rows) rows.set(row.id, row);
      setSelection({ scope, rows, anchor: range?.start });
      setSelectionStatus(null);
    } catch (error) {
      if (!controller.signal.aborted) setSelectionStatus({ scope, controller,
        error: error instanceof Error ? error.message : "Unable to load the selected rules." });
    } finally {
      if (controller.signal.aborted) {
        setSelectionStatus((previous) => previous?.controller === controller ? null : previous);
      }
      if (selectionRead.current === controller) selectionRead.current = null;
    }
  }

  function select(row: Rule, shift: boolean, extend: boolean) {
    if (scope === null || blocked || !selectable(row)) return;
    if (shift && active?.anchor !== undefined) {
      void selectResults({ start: active.anchor, end: row.id, extend });
      return;
    }
    const rows = new Map(extend ? active?.rows : undefined);
    if (extend && rows.has(row.id)) rows.delete(row.id);
    else rows.set(row.id, row);
    setSelectionStatus(null);
    setSelection({ scope, rows, anchor: row.id });
  }

  function beginEdit(rows: Rule[]) {
    if (scope !== null && !blocked && rows.length > 0) setDraft({ scope, rows, values: {} });
  }

  return <section className="panel stack" aria-label="Saved stall filter">
    <h2>Saved item filter</h2>
    <form className="actions" onSubmit={(event) => {
      event.preventDefault();
      setSearch(input.trim());
      setOffset(0);
    }}>
      <label>Item name, code or ID{" "}<input type="search" maxLength={120} value={input}
        onChange={(event) => setInput(event.target.value)} /></label>
      <Button type="submit">Search</Button>
    </form>
    <div className="actions">
      <label>Category{" "}<select value={category} onChange={(event) => {
        setCategory(event.target.value as Category | "");
        setOffset(0);
      }}>
        <option value="">All</option>
        {category && !page?.categories.includes(category) && <option value={category} disabled>{categoryLabels[category]}</option>}
        {page?.categories.map((value) => <option key={value} value={value}>{categoryLabels[value]}</option>)}
      </select></label>
      <label>Sort by{" "}<select value={sort} onChange={(event) => {
        setSort(event.target.value as Sort);
        setOffset(0);
      }}>
        {Object.entries(sortLabels).map(([value, name]) => <option key={value} value={value}>{name}</option>)}
      </select></label>
      <Button variant="outline" onClick={() => { setDescending(!descending); setOffset(0); }}>
        {descending ? "Descending" : "Ascending"}
      </Button>
      <Button variant="outline" disabled={request.isFetching} onClick={() => void request.refetch()}>Refresh view</Button>
    </div>
    {request.error ? <p role="alert"><RequestErrorText error={request.error} /></p> : !page || page.status === "waiting" ? (
      <p role="status">Waiting for the saved stall filter…</p>
    ) : page.status === "unavailable" ? <p>Saved stall rules are unavailable from the current publisher.</p> : <>
      <p role="status">{page.total.toLocaleString()} items{page.fresh ? "" : " · stale"}
        {page.at !== null && ` · Sampled ${new Date(page.at * 1000).toLocaleString()}`}</p>
      {revision && <div className="actions" aria-label="Stall filter selection">
        <Button variant="outline" disabled={blocked || page.total === 0} aria-keyshortcuts="Control+A Meta+A"
          onClick={() => void selectResults()}>Select all results</Button>
        <Button variant="outline" disabled={blocked || !selected} onClick={() => {
          setSelection(null);
          setSelectionStatus(null);
        }}>Clear selection</Button>
        <Button disabled={blocked || !selected} onClick={() => beginEdit([...(active?.rows.values() ?? [])])}>Change…</Button>
        {selecting ? <span role="status">Loading selection…</span>
          : selected > 0 && <span role="status">{selected.toLocaleString()} selected</span>}
      </div>}
      {status?.error && <p role="alert">{status.error}</p>}
      {page.rows.length ? <div className="table-scroll"><table onKeyDown={(event) => {
        if (revision && !blocked && (event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "a") {
          event.preventDefault();
          void selectResults();
        }
      }}>
        <thead><tr>
          {revision && <th scope="col">Select</th>}
          <th scope="col">ID</th><th scope="col">Item</th><th scope="col">Stall</th><th scope="col">Stall price</th>
          <th scope="col">Consignment</th><th scope="col">Consignment price</th><th scope="col">Quantity</th>
          {revision && <th scope="col">Actions</th>}
        </tr></thead>
        <tbody>{page.rows.map((row) => {
          const checked = active?.rows.has(row.id) ?? false;
          const maySelect = Boolean(revision && !blocked && selectable(row));
          function open(anchor?: Element) {
            if (maySelect) setMenu({ id: row.id, anchor });
          }
          return <tr key={row.id} data-stall-selected={checked ? "true" : undefined}
            onClick={(event) => {
              if (!maySelect || !(event.target instanceof Element) || event.target.closest("button,input,[role=menuitem]")) return;
              if (event.shiftKey || event.ctrlKey || event.metaKey) event.preventDefault();
              select(row, event.shiftKey, event.ctrlKey || event.metaKey);
            }} onContextMenu={maySelect ? (event) => {
              event.preventDefault();
              open(event.currentTarget);
            } : undefined}>
            {revision && <td><input type="checkbox" aria-label={`Select ${itemLabel(row)} (${row.id})`}
              checked={checked} disabled={!maySelect} onChange={(event) => {
                const native = event.nativeEvent;
                select(row, "shiftKey" in native && native.shiftKey === true, true);
              }} onKeyDown={(event) => {
                if (event.key === " " && event.shiftKey) { event.preventDefault(); select(row, true, true); }
              }} /></td>}
            <td>{row.id}</td><th scope="row" title={row.code ?? undefined}>{itemLabel(row)}</th>
            <td>{flag(row.stall)}</td><td>{gold(row.stall_price)}</td>
            <td>{flag(row.consignment)}</td><td>{gold(row.consignment_price)}</td><td>{row.quantity ?? "—"}</td>
            {revision && <td>{selectable(row) && <StallRuleActions row={row} disabled={blocked}
              open={menu?.id === row.id} anchor={menu?.id === row.id ? menu.anchor : undefined}
              onOpen={(next) => { if (next) open(); else setMenu((previous) => previous?.id === row.id ? null : previous); }}
              onChange={() => beginEdit(checked && active ? [...active.rows.values()] : [row])} />}</td>}
          </tr>;
        })}</tbody>
      </table></div> : <p>No saved items on this page.</p>}
      {(page.previous_offset !== null || page.next_offset !== null) && <nav className="actions" aria-label="Stall filter pages">
        <Button variant="outline" disabled={selecting || page.previous_offset === null}
          onClick={() => setOffset(page.previous_offset ?? 0)}>Previous</Button>
        <Button variant="outline" disabled={selecting || page.next_offset === null}
          onClick={() => setOffset(page.next_offset ?? offset)}>Next</Button>
      </nav>}
    </>}
    {canWrite && <ProfileSaveFeedback save={save} label="Stall filter save" />}
    <ReviewStallRules edit={edit} character={character} blocked={blocked} update={setDraft} confirm={(changes) => {
      if (!edit || !revision || blocked) return;
      save.submit({ action: "edit_stall_rules", request_id: crypto.randomUUID(), parameters: {
        expected_revision: revision, item_ids: edit.rows.map((row) => row.id), changes,
      } });
      setDraft(null);
    }} />
  </section>;
}

function StallRuleActions({ row, disabled, open, anchor, onOpen, onChange }: {
  row: Rule; disabled: boolean; open: boolean; anchor?: Element; onOpen: (open: boolean) => void; onChange: () => void;
}) {
  const trigger = useId();
  return <Menu.Root open={open} triggerId={trigger} onOpenChange={onOpen} modal={false}>
    <Menu.Trigger id={trigger} render={<Button size="sm" variant="outline" disabled={disabled}
      aria-label={`Actions for ${itemLabel(row)} (${row.id})`} />}>Actions</Menu.Trigger>
    <Menu.Portal><Menu.Positioner className="theme-positioner" anchor={anchor} align="end" sideOffset={8}>
      <Menu.Popup className="theme-menu" aria-label={`Stall rules for ${itemLabel(row)}`}>
        <Menu.Item className="theme-menu-item" disabled={disabled} onClick={onChange}>Change…</Menu.Item>
      </Menu.Popup>
    </Menu.Positioner></Menu.Portal>
  </Menu.Root>;
}

const maxQuantity = 2_147_483_647;
const maxGold = 9_223_372_036_854_775_807n;

function rulePatch(values: Edit["values"]): Changes | null {
  const { stall, consignment, stall_price, consignment_price, quantity } = values;
  if ([stall_price, consignment_price].some((text) => text && (!/^(0|[1-9][0-9]{0,18})$/.test(text) || BigInt(text) > maxGold))
    || quantity && (!/^(0|[1-9][0-9]{0,9})$/.test(quantity) || Number(quantity) > maxQuantity)) return null;
  return {
    stall: stall ? stall === "yes" : undefined,
    consignment: consignment ? consignment === "yes" : undefined,
    stall_price: stall_price || undefined,
    consignment_price: consignment_price || undefined,
    quantity: quantity ? Number(quantity) : undefined,
  };
}

function displayValue(value: boolean | number | string | null | undefined) {
  if (typeof value === "boolean") return flag(value);
  if (typeof value === "string") return gold(value);
  return value?.toLocaleString() ?? "—";
}

function ReviewStallRules({ edit, character, blocked, update, confirm }: {
  edit: Edit | null; character: Character; blocked: boolean; update: (edit: Edit | null) => void;
  confirm: (changes: Changes) => void;
}) {
  const changes = edit ? rulePatch(edit.values) : null;
  const changedFields = fields.filter((field) => changes?.[field] !== undefined);
  const canChange = edit && changedFields.every((field) => edit.rows.every((row) => row[field] !== null));
  const changedCount = edit?.rows.filter((row) => changedFields.some((field) => row[field] !== changes?.[field])).length ?? 0;
  return <Dialog.Root open={edit !== null} onOpenChange={(open) => { if (!open) update(null); }}>
    <Dialog.Portal>
      <Dialog.Backdrop className="pin-backdrop" />
      <Dialog.Popup className="panel pin-dialog stack">
        <Dialog.Title>Review stall filter changes</Dialog.Title>
        {edit && <>
          <Dialog.Description>{edit.rows.length.toLocaleString()} selected for {character.name} on {character.server}.</Dialog.Description>
          <div className="actions">{fields.map((field) => {
            const disabled = blocked || edit.rows.some((row) => row[field] === null);
            const value = edit.values[field] ?? "";
            const set = (text: string) => update({ ...edit, values: { ...edit.values, [field]: text } });
            return <label key={field}>{editFields[field]}{" "}{field === "stall" || field === "consignment" ? (
              <select value={value} disabled={disabled} onChange={(event) => set(event.target.value)}>
                <option value="">Keep current</option><option value="yes">Yes</option><option value="no">No</option>
              </select>
            ) : <input type="text" inputMode="numeric" maxLength={field === "quantity" ? 10 : 19}
              placeholder="Keep current" value={value} disabled={disabled} onChange={(event) => set(event.target.value)} />}</label>;
          })}</div>
          {changes === null && <p role="alert">Enter whole nonnegative gold amounts or quantities within range.</p>}
          {changedCount > 0 && <p>{changedCount.toLocaleString()} rules will change.</p>}
          <ul>{edit.rows.slice(0, 8).map((row) => <li key={row.id}>{itemLabel(row)} ({row.id})
            {changedFields.map((field) => ` · ${editFields[field]} ${displayValue(row[field])} → ${displayValue(changes?.[field])}`)}
          </li>)}</ul>
          {edit.rows.length > 8 && <p>And {(edit.rows.length - 8).toLocaleString()} more selected rules.</p>}
          <div className="actions">
            <Button disabled={blocked || !canChange || !changedCount} onClick={() => { if (changes) confirm(changes); }}>Confirm save</Button>
            <Dialog.Close render={<Button variant="outline" />}>Cancel</Dialog.Close>
          </div>
        </>}
      </Dialog.Popup>
    </Dialog.Portal>
  </Dialog.Root>;
}
