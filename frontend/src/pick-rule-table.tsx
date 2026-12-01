import { useEffect, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api, type Character } from "./lib/api";
import { ProfileSaveFeedback, useProfileSave } from "./profile-settings";
import { profileLabel } from "./native-selection";

const categories = {
  "": "All items", weapons: "Weapons", shields: "Shields", armor: "Armor",
  accessories: "Accessories", other: "Other items",
};
const flags = {
  "": "All rules", configured: "Any enabled rule", pick: "Pick", pet_pick: "Pet pick",
  sell: "Sell", store: "Store", drop: "Drop", store_guild: "Store guild",
  take_storage: "Take from storage", take_guild: "Take from guild storage",
};
const labels = { ...flags, take_quantity: "Take quantity", pick_quantity: "Pick quantity", has_sound: "Sound" };
const sorts = { id: "Item ID", name: "Name", level: "Level" };
const booleanColumns = ["pick", "pet_pick", "sell", "store", "drop", "store_guild", "take_storage", "take_guild"] as const;
const quantityColumns = ["take_quantity", "pick_quantity"] as const;
const tableColumns = [...booleanColumns, "take_quantity", "has_sound", "pick_quantity"] as const;
const pageSize = 50;
const selectionLimit = 100;
const quantityLimit = 100_000;
type Flag = (typeof booleanColumns)[number];
type Quantity = (typeof quantityColumns)[number];
type Column = Flag | Quantity;
type RuleValue = boolean | number;
type RuleChanges = Partial<Record<Column, RuleValue>>;
type SoundEdit = { kind: "assign"; id: string } | { kind: "clear" };
type SoundChoice = { id: string; label: string };

type PickRule = {
  id: number;
  name: string | null;
  code: string | null;
  level: number | null;
  has_sound?: boolean | null;
} & Partial<Record<Flag, boolean | null> & Record<Quantity, number | null>>;

type Page = {
  status: "unavailable" | "waiting" | "ready";
  at: number | null;
  fresh: boolean;
  revision: string | null;
  edit_profile: string | null;
  sound_choices?: SoundChoice[] | null;
  total: number;
  rows: PickRule[];
  next_offset: number | null;
};

type EditDraft = {
  revision: string;
  profile: string;
  rows: Map<number, PickRule>;
  changes: Partial<Record<Flag, boolean>>;
  quantities: Partial<Record<Quantity, string>>;
  sound?: string;
  review: boolean;
};

type SaveRequest = {
  action: "edit_pick_rules";
  request_id: string;
  parameters: { profile: string; expected_revision: string; item_ids: number[]; changes: RuleChanges; sound?: SoundEdit };
};

function ruleLabel(value: RuleValue | null | undefined) {
  if (value == null) return "Unavailable";
  if (typeof value === "number") return value.toLocaleString();
  return value ? "On" : "Off";
}

function cellLabel(row: PickRule, column: (typeof tableColumns)[number]) {
  if (column === "has_sound" && row.has_sound != null) return row.has_sound ? "Configured" : "None";
  return ruleLabel(row[column]);
}

function quantityValue(raw: string): number | undefined {
  if (!/^\d+$/.test(raw)) return undefined;
  const value = Number(raw);
  return Number.isSafeInteger(value) && value <= quantityLimit ? value : undefined;
}

function itemLabel(row: PickRule) {
  return row.name ?? row.code ?? `Item ${row.id}`;
}

export function PickRuleTable({ id, character, csrf, canWrite }: {
  id: string; character: Character; csrf: string; canWrite: boolean;
}) {
  const [draft, setDraft] = useState("");
  const [term, setTerm] = useState("");
  const [category, setCategory] = useState("");
  const [flag, setFlag] = useState("");
  const [sort, setSort] = useState("id");
  const [offset, setOffset] = useState(0);
  const [editing, setEditing] = useState<EditDraft | null>(null);
  const client = useQueryClient();
  const save = useProfileSave<SaveRequest>(id, csrf, canWrite);
  const filter = new URLSearchParams({ offset: String(offset), limit: String(pageSize), sort });
  if (term) filter.set("q", term);
  if (category) filter.set("category", category);
  if (flag) filter.set("flag", flag);
  const search = filter.toString();
  const request = useQuery({
    queryKey: ["pick-rules", id, character.pick_rules_revision, character.pick_rules_edit, character.profile, search],
    meta: { characterAccess: true },
    queryFn: () => api<Page>(`/api/characters/${encodeURIComponent(id)}/pick-rules?${search}`),
    refetchInterval: 30000,
  });
  const page = request.data;
  const editProfile = page?.status === "ready" && page.fresh && !request.error && character.online && canWrite && csrf
    && typeof page.edit_profile === "string" && page.edit_profile === character.profile
    && page.revision === character.pick_rules_revision
    ? page.edit_profile : null;
  const editRevision = editProfile !== null ? page?.revision ?? null : null;
  const draftEdit = editing && editing.revision === editRevision && editing.profile === editProfile ? editing : null;
  const selected = draftEdit ? [...draftEdit.rows.values()] : [];
  const changes: { column: Column; value: RuleValue }[] = [];
  for (const column of booleanColumns) {
    const value = draftEdit?.changes[column];
    if (value !== undefined) changes.push({ column, value });
  }
  let invalidQuantity = false;
  for (const column of quantityColumns) {
    const raw = draftEdit?.quantities[column];
    if (raw === undefined || raw === "") continue;
    const value = quantityValue(raw);
    if (value === undefined) invalidQuantity = true;
    else changes.push({ column, value });
  }
  const soundAvailable = page?.sound_choices != null && selected.every((row) => row.has_sound != null);
  const chosenSound = page?.sound_choices?.find((choice) => choice.id === draftEdit?.sound);
  const sound: SoundEdit | undefined = !soundAvailable ? undefined
    : chosenSound ? { kind: "assign", id: chosenSound.id }
    : draftEdit?.sound === "clear" ? { kind: "clear" } : undefined;
  const invalidSound = !!draftEdit?.sound && sound === undefined;
  const changed = changes.some(({ column, value }) => selected.some((row) => row[column] !== value))
    || sound?.kind === "assign" || sound?.kind === "clear" && selected.some((row) => row.has_sound === true);
  const pageSelection = page?.rows.filter((row) => !draftEdit?.rows.has(row.id)) ?? [];

  useEffect(() => {
    if (save.status === "done") void client.invalidateQueries({ queryKey: ["pick-rules", id] });
  }, [client, id, save.status]);

  function select(rows: PickRule[], enabled: boolean) {
    if (editRevision === null || typeof editProfile !== "string" || save.blocked) return;
    const next = new Map(draftEdit?.rows);
    for (const row of rows) {
      if (enabled) next.set(row.id, row);
      else next.delete(row.id);
    }
    if (next.size <= selectionLimit) {
      setEditing({ revision: editRevision, profile: editProfile, rows: next, changes: {}, quantities: {}, review: false });
    }
  }

  function editFlag(column: Flag, value: string) {
    if (!draftEdit || save.blocked) return;
    const next = { ...draftEdit.changes };
    if (value === "") delete next[column];
    else next[column] = value === "true";
    setEditing({ ...draftEdit, changes: next, review: false });
  }

  function confirm() {
    if (!draftEdit?.review || !changed || invalidQuantity || invalidSound || save.blocked) return;
    save.submit({
      action: "edit_pick_rules",
      request_id: crypto.randomUUID(),
      parameters: {
        profile: draftEdit.profile,
        expected_revision: draftEdit.revision,
        item_ids: [...draftEdit.rows.keys()],
        changes: Object.fromEntries(changes.map(({ column, value }) => [column, value])),
        sound,
      },
    });
    setEditing(null);
  }

  return <section className="panel stack" aria-label="Saved item rules">
    <form className="actions" onSubmit={(event) => {
      event.preventDefault();
      setTerm(draft.trim());
      setOffset(0);
    }}>
      <label>Item name, code or ID{" "}<input type="search" maxLength={120} value={draft}
        onChange={(event) => setDraft(event.target.value)} /></label>
      <Button type="submit">Search</Button>
      {term && <Button type="button" variant="outline" onClick={() => {
        setTerm(""); setDraft(""); setOffset(0);
      }}>Clear search</Button>}
    </form>
    <div className="actions">
      <label>Category{" "}<select value={category} onChange={(event) => { setCategory(event.target.value); setOffset(0); }}>
        {Object.entries(categories).map(([value, label]) => <option key={value} value={value}>{label}</option>)}
      </select></label>
      <label>Rule{" "}<select value={flag} onChange={(event) => { setFlag(event.target.value); setOffset(0); }}>
        {Object.entries(flags).map(([value, label]) => <option key={value} value={value}>{label}</option>)}
      </select></label>
      <label>Sort by{" "}<select value={sort} onChange={(event) => { setSort(event.target.value); setOffset(0); }}>
        {Object.entries(sorts).map(([value, label]) => <option key={value} value={value}>{label}</option>)}
      </select></label>
      <Button type="button" variant="outline" disabled={request.isFetching} onClick={() => void request.refetch()}>
        Refresh view
      </Button>
    </div>
    {request.error ? <p role="alert">{request.error.message}</p> : !page ? (
      <p role="status">Loading saved item rules…</p>
    ) : page.status === "waiting" ? <p role="status">Waiting for the latest item rules from phBot.</p>
      : page.status === "unavailable" ? <p>Saved item rules are unavailable from this reporter.</p>
      : <>
        {page.at !== null && <p className="muted">{page.fresh ? "Observed" : "Last observed · reporter stale"}{" "}
          <time dateTime={new Date(page.at * 1000).toISOString()}>{new Date(page.at * 1000).toLocaleString()}</time>
        </p>}
        {editRevision !== null && <div className="actions" aria-label="Item rule selection" role="group">
          <span>{selected.length} selected · up to {selectionLimit}</span>
          <Button type="button" variant="outline" disabled={save.blocked || pageSelection.length === 0
            || selected.length + pageSelection.length > selectionLimit} onClick={() => select(page.rows, true)}>
            Select page
          </Button>
          <Button type="button" variant="outline" disabled={save.blocked || !selected.length}
            onClick={() => setEditing(null)}>Clear selection</Button>
        </div>}
        {page.rows.length ? <div className="table-scroll">
          <table aria-label="Pick filter item rules">
            <thead><tr>
              {editRevision !== null && <th scope="col">Select</th>}
              <th>Item</th><th>ID</th><th>Level</th>
              {tableColumns.map((column) => <th key={column}>{labels[column]}</th>)}
            </tr></thead>
            <tbody>{page.rows.map((row) => <tr key={row.id}>
              {editRevision !== null && <td><input type="checkbox" aria-label={`Select ${itemLabel(row)} (${row.id})`}
                checked={draftEdit?.rows.has(row.id) ?? false}
                disabled={save.blocked || (selected.length >= selectionLimit && !draftEdit?.rows.has(row.id))}
                onChange={(event) => select([row], event.target.checked)} /></td>}
              <th scope="row" title={row.code ?? undefined}>{itemLabel(row)}</th>
              <td>{row.id}</td><td>{row.level ?? "—"}</td>
              {tableColumns.map((column) => <td key={column}>{cellLabel(row, column)}</td>)}
            </tr>)}</tbody>
          </table>
        </div> : <p>No item rules match this page.</p>}
        {(offset > 0 || page.rows.length > 0) && <div className="actions">
          {page.rows.length > 0 && <span>{offset + 1}–{offset + page.rows.length} of {page.total}</span>}
          <Button type="button" variant="outline" disabled={offset === 0}
            onClick={() => setOffset(Math.max(0, offset - pageSize))}>Previous</Button>
          <Button type="button" variant="outline" disabled={page.next_offset === null} onClick={() => {
            if (page.next_offset !== null) setOffset(page.next_offset);
          }}>Next</Button>
        </div>}
        {draftEdit && selected.length > 0 && <section className="stack" aria-label="Edit selected item rules">
          <h3>Change selected rules</h3>
          <div className="actions">
            {booleanColumns.map((column) => <label key={column}>{labels[column]}{" "}<select
              value={draftEdit.changes[column] === undefined ? "" : String(draftEdit.changes[column])}
              disabled={save.blocked || selected.some((row) => row[column] == null)}
              onChange={(event) => editFlag(column, event.target.value)}>
              <option value="">Keep current</option><option value="true">On</option><option value="false">Off</option>
            </select></label>)}
            {quantityColumns.map((column) => {
              const raw = draftEdit.quantities[column] ?? "";
              return <label key={column}>{labels[column]}{" "}<input inputMode="numeric" placeholder="Keep current"
                value={raw} disabled={save.blocked || selected.some((row) => row[column] == null)}
                aria-invalid={raw !== "" && quantityValue(raw) === undefined}
                onChange={(event) => setEditing({
                  ...draftEdit, quantities: { ...draftEdit.quantities, [column]: event.target.value }, review: false,
                })} /></label>;
            })}
            {(soundAvailable || draftEdit.sound) && <label>Pickup sound{" "}
              <select value={draftEdit.sound ?? ""} disabled={save.blocked}
                onChange={(event) => setEditing({ ...draftEdit, sound: event.target.value, review: false })}>
                <option value="">Keep current</option>
                {invalidSound && <option value={draftEdit.sound} disabled>Previously selected sound unavailable</option>}
                {soundAvailable && <option value="clear" disabled={!selected.some((row) => row.has_sound)}>Remove sound</option>}
                {soundAvailable && page.sound_choices?.map((choice) => <option key={choice.id} value={choice.id}>{choice.label}</option>)}
              </select>
            </label>}
          </div>
          {invalidQuantity && <p role="alert">Enter a whole quantity from 0 to {quantityLimit.toLocaleString()}.</p>}
          {invalidSound && <p role="alert">The selected sound is unavailable. Choose a current sound or keep the saved setting.</p>}
          {draftEdit.review ? <>
            <p>Save to {character.name} on {character.server} using {profileLabel(draftEdit.profile)}.
              The receipt confirms the database save. Verify the active filter in phBot before relying on the change.</p>
            <ul>{selected.map((row) => {
              const review = changes.filter(({ column, value }) => row[column] !== value)
                .map(({ column, value }) => `${labels[column]} ${ruleLabel(row[column])} → ${ruleLabel(value)}`);
              if (sound?.kind === "assign" && chosenSound) review.push(`Sound → ${chosenSound.label}`);
              if (sound?.kind === "clear" && row.has_sound) review.push("Remove sound");
              return <li key={row.id}>{itemLabel(row)} ({row.id}) · {review.join(", ") || "No change"}</li>;
            })}</ul>
            <div className="actions">
              <Button disabled={save.blocked || !changed || invalidQuantity || invalidSound} onClick={confirm}>Confirm save</Button>
              <Button variant="outline" onClick={() => setEditing({ ...draftEdit, review: false })}>Cancel review</Button>
            </div>
          </> : <div className="actions">
            <Button disabled={save.blocked || !changed || invalidQuantity || invalidSound} onClick={() => setEditing({ ...draftEdit, review: true })}>
              Review changes
            </Button>
          </div>}
        </section>}
      </>}
    {canWrite && <ProfileSaveFeedback save={save} label="Item rule save" />}
  </section>;
}
