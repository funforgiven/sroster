import { useEffect, useRef, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api, type Character } from "./lib/api";
import { ProfileSaveFeedback, useProfileSave } from "./profile-settings";
import { RequestErrorText } from "./request-error-text";

const labels = { quantity: "Quantity", from_level: "From level", buy_once: "Buy once", enabled: "Buy" };
const fields = ["quantity", "from_level", "buy_once", "enabled"] as const;
const maxCount = 100_000;
const pageSize = 50;
type Field = (typeof fields)[number];
type Changes = Partial<Record<Field, number | boolean>>;
type Item = {
  id: number;
  name: string | null;
  code: string | null;
  level: number | null;
  quantity: number | null;
  from_level: number | null;
  buy_once: boolean | null;
  enabled: boolean | null;
};
type Page = {
  status: "unavailable" | "waiting" | "ready";
  revision: string | null;
  at: number | null;
  fresh: boolean;
  editable: boolean;
  items: Item[];
  total: number;
  next_offset: number | null;
};
type EditRequest = {
  action: "edit_town_buy";
  request_id: string;
  parameters: { expected_revision: string; item_id: number; changes: Changes };
};

function itemLabel(item: Item) {
  return item.name ?? item.code ?? `Item ${item.id}`;
}

function display(value: number | boolean | null) {
  if (value === null) return "Unavailable";
  return typeof value === "boolean" ? value ? "On" : "Off" : value.toLocaleString();
}

function ItemEditor({ item, blocked, save, close }: {
  item: Item; blocked: boolean; save: (changes: Changes) => void; close: () => void;
}) {
  const [draft, setDraft] = useState<Partial<Record<Field, string | boolean>>>({});
  const [review, setReview] = useState(false);
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => { heading.current?.focus(); }, []);
  const changes: Changes = {};
  let invalid = false;
  for (const field of fields) {
    const previous = item[field];
    const raw = draft[field];
    if (previous === null || raw === undefined) continue;
    const next = typeof raw === "boolean" ? raw : raw.trim() ? Number(raw) : NaN;
    if (typeof next === "number" && (!Number.isInteger(next) || next < 0 || next > maxCount)) {
      invalid = true;
    } else if (next !== previous) {
      changes[field] = next;
    }
  }
  function change(field: Field, value: string | boolean) {
    setDraft((current) => ({ ...current, [field]: value }));
    setReview(false);
  }
  const ready = !blocked && !invalid && Object.keys(changes).length > 0;
  return <section className="stack" aria-label="Edit Town Buy item">
    <h3 ref={heading} tabIndex={-1}>{itemLabel(item)} · {item.id}</h3>
    <div className="actions">
      {fields.map((field) => {
        const previous = item[field];
        const value = draft[field] ?? previous;
        return <label key={field}>{labels[field]}{" "}{previous === null ? "Unavailable"
          : typeof previous === "boolean" ? (
            <input type="checkbox" checked={value === true} disabled={blocked}
              onChange={(event) => change(field, event.target.checked)} />
          ) : (
            <input type="number" min={0} max={maxCount} step={1} value={String(value)} disabled={blocked}
              onChange={(event) => change(field, event.target.value)} />
          )}</label>;
      })}
    </div>
    {invalid && <p role="alert">Enter whole numbers from 0 to 100,000.</p>}
    {review && <ul>{fields.flatMap((field) => {
      const value = changes[field];
      return value === undefined ? [] : [
        <li key={field}>{labels[field]} · {display(item[field])} → {display(value)}</li>,
      ];
    })}</ul>}
    <div className="actions">
      {review ? <>
        <Button type="button" disabled={!ready} onClick={() => { if (ready) save(changes); }}>Confirm save</Button>
        <Button type="button" variant="outline" onClick={() => setReview(false)}>Cancel review</Button>
      </> : <>
        <Button type="button" disabled={!ready} onClick={() => setReview(true)}>Review changes</Button>
        <Button type="button" variant="outline" onClick={close}>Close editor</Button>
      </>}
    </div>
  </section>;
}

export function TownBuy({ id, character, csrf, canWrite }: {
  id: string; character: Character; csrf: string; canWrite: boolean;
}) {
  const [input, setInput] = useState("");
  const [term, setTerm] = useState("");
  const [enabled, setEnabled] = useState("");
  const [offset, setOffset] = useState(0);
  const [draft, setDraft] = useState<{ itemId: number; revision: string } | null>(null);
  const client = useQueryClient();
  const save = useProfileSave<EditRequest>(id, csrf, canWrite);
  const filter = new URLSearchParams({ offset: String(offset), limit: String(pageSize) });
  if (term) filter.set("q", term);
  if (enabled) filter.set("enabled", enabled);
  const search = filter.toString();
  const request = useQuery({
    queryKey: ["town-buy", id, character.town_buy_revision, character.town_buy_edit, search],
    queryFn: () => api<Page>(`/api/characters/${encodeURIComponent(id)}/town-buy?${search}`),
    meta: { characterAccess: true },
    refetchInterval: 30000,
  });
  const page = request.data;
  const revision = page?.status === "ready" && page.editable && !request.error && character.online && canWrite && csrf
    && page.revision === character.town_buy_revision ? page.revision : null;
  const selected = draft && draft.revision === revision ? page?.items.find((item) => item.id === draft.itemId) : undefined;

  useEffect(() => {
    if (save.status === "done") void client.invalidateQueries({ queryKey: ["town-buy", id] });
  }, [client, id, save.status]);

  return <div className="stack" aria-label="Saved Town Buy rules">
    <form className="filter-bar" onSubmit={(event) => {
      event.preventDefault();
      setTerm(input.trim()); setOffset(0); setDraft(null);
    }}>
      <div className="filter-search">
        <input type="search" aria-label="Item name, code or ID" placeholder="Search items to buy, e.g. HP Recovery Potion…"
          maxLength={120} value={input} onChange={(event) => setInput(event.target.value)} />
      </div>
      <Button type="submit">Search</Button>
      {term && <Button type="button" variant="outline" onClick={() => {
        setTerm(""); setInput(""); setOffset(0); setDraft(null);
      }}>Clear</Button>}
      <label>Buy rule{" "}<select value={enabled} onChange={(event) => {
        setEnabled(event.target.value); setOffset(0); setDraft(null);
      }}><option value="">All items</option><option value="true">Enabled</option><option value="false">Disabled</option></select></label>
    </form>
    {request.error ? <p role="alert"><RequestErrorText error={request.error} /></p>
      : !page ? <p role="status">Loading Town Buy rules…</p>
      : page.status === "waiting" ? <p role="status">Waiting for the latest Town Buy catalog.</p>
      : page.status === "unavailable" ? <section className="panel empty"><p>Town Buy rules are unavailable from this reporter.</p></section>
      : <>
        {page.at !== null && <small className="muted">{page.fresh ? "Observed" : "Last observed · reporter stale"}{" "}
          <time dateTime={new Date(page.at * 1000).toISOString()}>{new Date(page.at * 1000).toLocaleString()}</time></small>}
        {selected && revision !== null && <section className="panel">
          <ItemEditor key={`${revision}:${selected.id}`}
            item={selected} blocked={save.blocked} close={() => setDraft(null)} save={(changes) => {
              save.submit({ action: "edit_town_buy", request_id: crypto.randomUUID(),
                parameters: { expected_revision: revision, item_id: selected.id, changes } });
              setDraft(null);
            }} />
        </section>}
        {page.items.length > 0 ? <div className="table-scroll">
          <table aria-label="Town Buy items">
            <thead><tr><th>Item</th><th>Level</th>
              {fields.map((field) => <th key={field} scope="col">{labels[field]}</th>)}
              <th>Item ID</th>{revision !== null && <th>Action</th>}
            </tr></thead>
            <tbody>{page.items.map((item) => <tr key={item.id}>
              <th scope="row" title={item.code ?? undefined}>{itemLabel(item)}</th><td>{item.level ?? "—"}</td>
              {fields.map((field) => {
                const value = item[field];
                return <td key={field}>
                  {typeof value === "boolean"
                    ? <span className="badge" data-tone={value ? "ok" : undefined}>{value ? "On" : "Off"}</span>
                    : display(value)}
                </td>;
              })}
              <td>{item.id}</td>{revision !== null && <td><Button type="button" size="sm" variant="outline"
                disabled={save.blocked || fields.every((field) => item[field] === null)}
                aria-label={`Edit ${itemLabel(item)} (${item.id})`}
                onClick={() => setDraft({ itemId: item.id, revision })}>Edit</Button></td>}
            </tr>)}</tbody>
          </table>
        </div> : <section className="panel empty"><p>No items match this page.</p></section>}
        {(offset > 0 || page.items.length > 0) && <div className="row">
          {page.items.length > 0 && <small className="muted">{offset + 1}–{offset + page.items.length} of {page.total}</small>}
          <div className="actions">
            <Button type="button" size="sm" variant="outline" disabled={offset === 0} onClick={() => {
              setOffset(Math.max(0, offset - pageSize)); setDraft(null);
            }}>Previous</Button>
            <Button type="button" size="sm" variant="outline" disabled={page.next_offset === null} onClick={() => {
              if (page.next_offset !== null) { setOffset(page.next_offset); setDraft(null); }
            }}>Next</Button>
          </div>
        </div>}
      </>}
    {canWrite && <ProfileSaveFeedback save={save} label="Town Buy save" />}
  </div>;
}
