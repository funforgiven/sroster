import { useEffect, useState, type FormEvent } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api, type Character } from "./lib/api";
import { profileLabel } from "./native-selection";
import { ProfileSaveFeedback, useProfileSave } from "./profile-settings";

type QuestTarget = { code: string; name: string | null };
type QuestAutomation = { enabled: boolean | null; return_scroll: boolean | null; has_script: boolean | null };
type CatalogQuest = { id: number; code: string; name: string; level: number | null;
  npcs: QuestTarget[]; monsters: QuestTarget[]; automation?: QuestAutomation };
type CatalogPage = {
  status: "unavailable" | "waiting" | "ready";
  at: number | null; revision: string | null; fresh: boolean;
  total: number; rows: CatalogQuest[]; next_offset: number | null;
  rules_revision: string | null; edit_profile: string | null;
  script_choices: { id: string; label: string }[] | null;
};
const columns = { id: "ID", name: "Name", npc: "NPC", monster: "Monster", level: "Level",
  enabled: "Enabled", return_scroll: "Return", script: "Script" };
type Sort = keyof typeof columns;
const editableFlags = ["enabled", "return_scroll"] as const;
type Flag = (typeof editableFlags)[number];
type Changes = Partial<Record<Flag, boolean>>;
type ScriptEdit = { kind: "clear" } | { kind: "local"; id: string };
type Draft = { scope: string; rows: Map<number, CatalogQuest>; changes: Changes; script?: string; review: boolean };
type SaveRequest = { action: "edit_quest_rules"; request_id: string; parameters: {
  profile: string; catalog_revision: string; expected_revision: string;
  quests: { id: number; code: string }[]; changes: Changes; script?: ScriptEdit;
} };
const selectionLimit = 100;

export function targetLabel(targets: QuestTarget[]) {
  return targets.map((target) => target.name ?? target.code).join(", ");
}

export function useQuestCatalog(id: string, filter: Record<string, string>, character?: Character) {
  const query = new URLSearchParams(filter).toString();
  return useQuery({
    queryKey: ["quest-catalog", id, query, character?.quest_catalog_revision, character?.quest_rules_revision,
      character?.quest_rules_edit, character?.profile],
    queryFn: ({ signal }) => api<CatalogPage>(`/api/characters/${encodeURIComponent(id)}/quest-catalog?${query}`, { signal }),
    meta: { characterAccess: true },
    refetchInterval: 10000,
  });
}

function flagLabel(value: boolean | null | undefined, trueLabel = "Yes", falseLabel = "No") {
  return value == null ? "—" : value ? trueLabel : falseLabel;
}

export function AllQuests({ id, character, csrf, canWrite }: {
  id: string; character: Character; csrf: string; canWrite: boolean;
}) {
  const [draft, setDraft] = useState("");
  const [search, setSearch] = useState("");
  const [sort, setSort] = useState<Sort>("id");
  const [direction, setDirection] = useState<"asc" | "desc">("asc");
  const [offset, setOffset] = useState(0);
  const [editing, setEditing] = useState<Draft | null>(null);
  const client = useQueryClient();
  const catalog = useQuestCatalog(id, { q: search, sort, direction, offset: String(offset) }, character);
  const page = catalog.data;
  const save = useProfileSave<SaveRequest>(id, csrf, canWrite);
  const editProfile = page?.status === "ready" && page.fresh && !catalog.error && character.online && canWrite && csrf
    && typeof page.edit_profile === "string" && page.edit_profile === character.profile
    && page.revision === character.quest_catalog_revision && page.rules_revision === character.quest_rules_revision
    ? page.edit_profile : null;
  const scope = editProfile != null && page?.revision && page.rules_revision
    ? JSON.stringify([editProfile, page.revision, page.rules_revision]) : null;
  const activeEdit = editing && editing.scope === scope ? editing : null;
  const selected = activeEdit ? [...activeEdit.rows.values()] : [];
  const scriptChoices = page?.script_choices;
  const availableRows = page?.rows.filter(canSelect) ?? [];
  const unselectedRows = availableRows.filter((row) => !activeEdit?.rows.has(row.id));
  const flagChanged = activeEdit !== null && editableFlags.some((flag) => activeEdit.changes[flag] !== undefined
    && selected.some((row) => row.automation?.[flag] !== activeEdit.changes[flag]));
  const scriptAvailable = scriptChoices != null && selected.every((row) => row.automation?.has_script != null);
  const canClearScript = scriptAvailable && selected.some((row) => row.automation?.has_script === true);
  const scriptChoice = scriptChoices?.find((choice) => choice.id === activeEdit?.script);
  const scriptEdit: ScriptEdit | undefined = scriptAvailable && scriptChoice ? { kind: "local", id: scriptChoice.id }
    : activeEdit?.script === "clear" && canClearScript ? { kind: "clear" } : undefined;
  const changed = activeEdit?.script === undefined ? flagChanged : scriptEdit !== undefined;

  useEffect(() => {
    if (save.status === "done") void client.invalidateQueries({ queryKey: ["quest-catalog", id] });
  }, [client, id, save.status]);

  function canSelect(row: CatalogQuest) {
    return editableFlags.some((flag) => row.automation?.[flag] != null)
      || (scriptChoices != null && row.automation?.has_script != null);
  }

  function select(rows: CatalogQuest[], enabled: boolean) {
    if (scope === null || save.blocked) return;
    const next = new Map(activeEdit?.rows);
    for (const row of rows) {
      if (enabled) next.set(row.id, row);
      else next.delete(row.id);
    }
    if (next.size <= selectionLimit) setEditing({ scope, rows: next, changes: {}, review: false });
  }

  function editFlag(flag: Flag, value: string) {
    if (!activeEdit || save.blocked) return;
    const changes = { ...activeEdit.changes };
    if (value === "") delete changes[flag];
    else changes[flag] = value === "true";
    setEditing({ ...activeEdit, changes, review: false });
  }

  function confirm() {
    if (!activeEdit?.review || !changed || save.blocked || editProfile === null || !page?.revision || !page.rules_revision) return;
    save.submit({ action: "edit_quest_rules", request_id: crypto.randomUUID(), parameters: {
      profile: editProfile, catalog_revision: page.revision, expected_revision: page.rules_revision,
      quests: selected.map(({ id, code }) => ({ id, code })), changes: activeEdit.changes,
      ...(scriptEdit ? { script: scriptEdit } : {}),
    } });
    setEditing(null);
  }
  function applySearch(event: FormEvent) {
    event.preventDefault();
    setSearch(draft.trim());
    setOffset(0);
  }
  function changeSort(column: Sort) {
    setDirection(sort === column && direction === "asc" ? "desc" : "asc");
    setSort(column);
    setOffset(0);
  }
  return <section className="panel stack">
    <h2>Quest catalog</h2>
    <form className="actions" onSubmit={applySearch}>
      <label>Search quests
        <input value={draft} maxLength={160} placeholder="Name, NPC, monster or ID"
          onChange={(event) => setDraft(event.target.value)} />
      </label>
      <Button type="submit">Search</Button>
      <Button type="button" variant="outline" disabled={!draft && !search} onClick={() => {
        setDraft("");
        setSearch("");
        setOffset(0);
      }}>Clear</Button>
      <Button type="button" variant="outline" disabled={catalog.isFetching}
        onClick={() => void catalog.refetch()}>Update</Button>
    </form>
    {catalog.error ? <p role="alert">{catalog.error.message}</p>
      : !page ? <p role="status">Loading quest catalog…</p>
      : page.status === "waiting" ? <p role="status">Waiting for the catalog from this publisher.</p>
      : page.status === "unavailable" ? <p>Quest catalog unavailable for this character.</p>
      : <>
        <p className="muted">{page.total.toLocaleString()} {page.total === 1 ? "quest" : "quests"}
          {!page.fresh && " · Last observed, reporter stale"}</p>
        {scope !== null && <div className="actions" aria-label="Quest selection">
          <Button variant="outline" disabled={save.blocked || !unselectedRows.length
            || selected.length + unselectedRows.length > selectionLimit}
            onClick={() => select(unselectedRows, true)}>Select page</Button>
          <Button variant="outline" disabled={save.blocked || !selected.length} onClick={() => setEditing(null)}>Clear selection</Button>
          {selected.length > 0 && <span>{selected.length} selected</span>}
        </div>}
        {activeEdit && selected.length > 0 && <div className="stack">
          <div className="actions">
            {editableFlags.map((flag) => <label key={flag}>{columns[flag]}{" "}<select
              value={String(activeEdit.changes[flag] ?? "")} onChange={(event) => editFlag(flag, event.target.value)}
              disabled={save.blocked || selected.some((row) => row.automation?.[flag] == null)}>
              <option value="">Keep current</option><option value="true">Yes</option><option value="false">No</option>
            </select></label>)}
            {(scriptAvailable || activeEdit.script) && <label>Walk script{" "}<select value={activeEdit.script ?? ""}
              disabled={save.blocked} onChange={(event) => {
                setEditing({ ...activeEdit, script: event.target.value || undefined, review: false });
              }}>
              <option value="">Keep current</option>
              {activeEdit.script && activeEdit.script !== "clear" && !scriptChoice
                && <option value={activeEdit.script} disabled>Selected script unavailable</option>}
              <option value="clear" disabled={!canClearScript}>Clear assignment</option>
              {scriptChoices?.map((choice) => <option key={choice.id} value={choice.id}>{choice.label}</option>)}
            </select></label>}
            {!activeEdit.review && <Button disabled={!changed || save.blocked}
              onClick={() => setEditing({ ...activeEdit, review: true })}>Review changes</Button>}
          </div>
          {activeEdit.review && <section aria-label="Review quest changes" className="stack">
            <h3>Review quest changes</h3>
            <p>Save to {character.name} on {character.server} with {profileLabel(editProfile ?? "")} active.</p>
            <ul>{selected.map((row) => <li key={row.id}>{row.name} ({row.id})
              {editableFlags.map((flag) => activeEdit.changes[flag] === undefined ? null : <span key={flag}>
                {` · ${columns[flag]} ${flagLabel(row.automation?.[flag])} → ${flagLabel(activeEdit.changes[flag])}`}
              </span>)}
              {scriptEdit && <span>{` · Script ${flagLabel(row.automation?.has_script, "Assigned", "None")} → ${scriptChoice?.label ?? "None"}`}</span>}
            </li>)}</ul>
            <div className="actions">
              <Button disabled={!changed || save.blocked} onClick={confirm}>Confirm save</Button>
              <Button variant="outline" onClick={() => setEditing({ ...activeEdit, review: false })}>Cancel review</Button>
            </div>
          </section>}
        </div>}
        {page.rows.length ? <div className="table-scroll"><table>
          <thead><tr>{scope !== null && <th scope="col">Select</th>}{(Object.keys(columns) as Sort[]).map((column) => (
            <th key={column} scope="col" aria-sort={sort === column ? direction === "asc" ? "ascending" : "descending" : undefined}>
              <button type="button" className="item-name" onClick={() => changeSort(column)}>{columns[column]}</button>
            </th>
          ))}</tr></thead>
          <tbody>{page.rows.map((quest) => <tr key={quest.id}>
            {scope !== null && <td><input type="checkbox" aria-label={`Select ${quest.name} (${quest.id})`}
              checked={activeEdit?.rows.has(quest.id) ?? false}
              disabled={save.blocked || !canSelect(quest)
                || (selected.length >= selectionLimit && !activeEdit?.rows.has(quest.id))}
              onChange={(event) => select([quest], event.target.checked)} /></td>}
            <td>{quest.id}</td><th scope="row" title={quest.code}>{quest.name}</th>
            <td>{targetLabel(quest.npcs) || "—"}</td><td>{targetLabel(quest.monsters) || "—"}</td><td>{quest.level ?? "—"}</td>
            <td>{flagLabel(quest.automation?.enabled)}</td><td>{flagLabel(quest.automation?.return_scroll)}</td>
            <td>{flagLabel(quest.automation?.has_script, "Assigned", "None")}</td>
          </tr>)}</tbody>
        </table></div> : <p>{search ? "No quests match this search."
          : offset ? "No quests on this page." : "No quests reported in this catalog."}</p>}
        {(offset > 0 || page.next_offset !== null) && <div className="actions">
          <Button variant="outline" disabled={offset === 0} onClick={() => setOffset(Math.max(0, offset - 50))}>Previous</Button>
          {page.rows.length > 0 && <span>{offset + 1}–{offset + page.rows.length} of {page.total}</span>}
          <Button variant="outline" disabled={page.next_offset === null}
            onClick={() => { if (page.next_offset !== null) setOffset(page.next_offset); }}>Next</Button>
        </div>}
      </>}
    {canWrite && <ProfileSaveFeedback save={save} label="Quest rule save" />}
  </section>;
}
