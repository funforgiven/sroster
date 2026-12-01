import { useEffect, useId, useRef, useState, type FormEvent, type MouseEvent } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Dialog } from "@base-ui/react/dialog";
import { Menu } from "@base-ui/react/menu";
import { Button } from "./components/ui/button";
import { api, type Character } from "./lib/api";
import { profileLabel } from "./native-selection";
import { ProfileSaveFeedback, useProfileSave } from "./profile-settings";
import { RequestErrorText } from "./request-error-text";

type QuestTarget = { code: string; name: string | null };
type QuestAutomation = { enabled: boolean | null; return_scroll: boolean | null; has_script: boolean | null };
export type QuestSelection = { id: number; code: string; name: string; automation?: QuestAutomation };
type CatalogQuest = QuestSelection & { level: number | null; npcs: QuestTarget[]; monsters: QuestTarget[]; notice?: string };
type CatalogPage<Row = CatalogQuest> = {
  status: "unavailable" | "waiting" | "ready";
  at: number | null; revision: string | null; fresh: boolean;
  total: number; rows: Row[]; next_offset: number | null;
  rules_revision: string | null; edit_profile: string | null;
  script_choices: { id: string; label: string }[] | null;
  bulk_selection: boolean;
};
const columns = { id: "ID", name: "Name", npc: "NPC", monster: "Monster", level: "Level",
  enabled: "Enabled", return_scroll: "Return", script: "Script" };
type Sort = keyof typeof columns;
const editableFlags = ["enabled", "return_scroll"] as const;
type Flag = (typeof editableFlags)[number];
export type Changes = Partial<Record<Flag, boolean>>;
export type ScriptEdit = { kind: "clear" } | { kind: "local"; id: string };
type Draft = { scope: string; rows: Map<number, QuestSelection>; changes: Changes; script?: string; review: boolean };
type SaveRequest = { action: "edit_quest_rules"; request_id: string; parameters: {
  profile: string; catalog_revision: string; expected_revision: string;
  changes: Changes; script?: ScriptEdit;
} & ({ quests: { id: number; code: string }[] } | { quest_ids: number[] }) };
type SelectionMode = "replace" | "add" | "remove";
type SelectionLoad = { key: string; error?: string };
type ScriptPicker = { scope: string; targets: QuestSelection[]; chosen: string };
const legacySelectionLimit = 100;
const catalogSelectionLimit = 8192;

export type QuestEditorProps = { id: string; character: Character; csrf: string; canWrite: boolean };

function questRange(rows: QuestSelection[], start: number, end: number) {
  const first = rows.findIndex((row) => row.id === start);
  const last = rows.findIndex((row) => row.id === end);
  return first < 0 || last < 0 ? null : rows.slice(Math.min(first, last), Math.max(first, last) + 1);
}

export function targetLabel(targets: QuestTarget[]) {
  return targets.map((target) => target.name ?? target.code).join(", ");
}

export function useQuestCatalog(id: string, filter: Record<string, string>, character?: Character, enabled = true) {
  const query = new URLSearchParams(filter).toString();
  return useQuery({
    queryKey: ["quest-catalog", id, query, character?.quest_catalog_revision, character?.quest_rules_revision,
      character?.quest_rules_edit, character?.quest_rules_bulk, character?.profile],
    queryFn: ({ signal }) => api<CatalogPage>(`/api/characters/${encodeURIComponent(id)}/quest-catalog?${query}`, { signal }),
    meta: { characterAccess: true },
    enabled,
    refetchInterval: 10000,
  });
}

function flagLabel(value: boolean | null | undefined, trueLabel = "Yes", falseLabel = "No") {
  return value == null ? "—" : value ? trueLabel : falseLabel;
}

export function useQuestRuleSave({ id, character, csrf, canWrite }: QuestEditorProps, catalog: ReturnType<typeof useQuestCatalog>) {
  const client = useQueryClient();
  const saved = useProfileSave<SaveRequest>(id, csrf, canWrite);
  const page = catalog.data;
  const editProfile = page?.status === "ready" && page.fresh && !catalog.error && character.online && canWrite && csrf
    && typeof page.edit_profile === "string" && page.edit_profile === character.profile
    && page.revision === character.quest_catalog_revision && page.rules_revision === character.quest_rules_revision
    ? page.edit_profile : null;
  const scope = editProfile != null && page?.revision && page.rules_revision
    ? JSON.stringify([editProfile, page.revision, page.rules_revision]) : null;
  const bulkSelection = scope !== null && page?.bulk_selection === true;

  useEffect(() => {
    if (saved.status === "done") void client.invalidateQueries({ queryKey: ["quest-catalog", id] });
  }, [client, id, saved.status]);

  function submit(rows: QuestSelection[], changes: Changes, script?: ScriptEdit) {
    if (saved.blocked || editProfile === null || !page?.revision || !page.rules_revision || !rows.length) return false;
    saved.submit({ action: "edit_quest_rules", request_id: crypto.randomUUID(), parameters: {
      profile: editProfile, catalog_revision: page.revision, expected_revision: page.rules_revision,
      ...(bulkSelection ? { quest_ids: rows.map(({ id }) => id) }
        : { quests: rows.map(({ id, code }) => ({ id, code })) }),
      changes,
      ...(script ? { script } : {}),
    } });
    return true;
  }

  return { saved, editProfile, scope, bulkSelection, submit };
}

export function AllQuests({ id, character, csrf, canWrite }: QuestEditorProps) {
  const [draft, setDraft] = useState("");
  const [search, setSearch] = useState("");
  const [sort, setSort] = useState<Sort>("id");
  const [direction, setDirection] = useState<"asc" | "desc">("asc");
  const [offset, setOffset] = useState(0);
  const [editing, setEditing] = useState<Draft | null>(null);
  const [anchor, setAnchor] = useState<{ id: number; listing: string } | null>(null);
  const [selectionLoad, setSelectionLoad] = useState<SelectionLoad | null>(null);
  const [openMenu, setOpenMenu] = useState<{ id: number; anchor?: Element } | null>(null);
  const [detailsId, setDetailsId] = useState<number | null>(null);
  const [scriptPicker, setScriptPicker] = useState<ScriptPicker | null>(null);
  const selectionRead = useRef<AbortController | null>(null);
  const catalog = useQuestCatalog(id, { q: search, sort, direction, offset: String(offset) }, character);
  const page = catalog.data;
  const details = catalog.error ? null : page?.rows.find((row) => row.id === detailsId) ?? null;
  const { saved: save, editProfile, scope, bulkSelection, submit } = useQuestRuleSave({ id, character, csrf, canWrite }, catalog);
  const listing = JSON.stringify([scope, search, sort, direction]);
  const selectionLimit = bulkSelection ? catalogSelectionLimit : legacySelectionLimit;
  const load = selectionLoad?.key === listing ? selectionLoad : null;
  const selecting = load !== null && load.error === undefined;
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
  const picker = scriptPicker?.scope === scope ? scriptPicker : null;

  useEffect(() => () => selectionRead.current?.abort(), [listing]);

  function canSelect(row: QuestSelection) {
    return editableFlags.some((flag) => row.automation?.[flag] != null)
      || (scriptChoices != null && row.automation?.has_script != null);
  }

  function cancelSelectionRead() {
    selectionRead.current?.abort();
    selectionRead.current = null;
    setSelectionLoad(null);
  }

  function setRows(rows: QuestSelection[], mode: SelectionMode) {
    if (scope === null || save.blocked) return;
    const next = new Map(mode === "replace" ? undefined : activeEdit?.rows);
    for (const row of rows) {
      if (mode === "remove") next.delete(row.id);
      else next.set(row.id, row);
    }
    if (next.size <= selectionLimit) setEditing({ scope, rows: next, changes: {}, review: false });
  }

  function select(rows: QuestSelection[], mode: SelectionMode, anchorId?: number) {
    cancelSelectionRead();
    setRows(rows, mode);
    if (anchorId !== undefined) setAnchor({ id: anchorId, listing });
  }

  async function selectResults(range?: { start: number; end: number; mode: SelectionMode }) {
    if (!bulkSelection || scope === null || save.blocked) return;
    cancelSelectionRead();
    const controller = new AbortController();
    selectionRead.current = controller;
    setSelectionLoad({ key: listing });
    try {
      const query = new URLSearchParams({ q: search, sort, direction, selection: "true" });
      const results = await api<CatalogPage<QuestSelection>>(
        `/api/characters/${encodeURIComponent(id)}/quest-catalog?${query}`, { signal: controller.signal },
      );
      if (controller.signal.aborted) return;
      if (!results.bulk_selection || JSON.stringify([results.edit_profile, results.revision, results.rules_revision]) !== scope) {
        throw new Error("The quest catalog changed. Refresh it before selecting again.");
      }
      const rows = range ? questRange(results.rows, range.start, range.end) : results.rows;
      if (rows === null) throw new Error("The selected range is no longer available.");
      setRows(rows, range?.mode ?? "replace");
      if (!range) setAnchor(null);
      setSelectionLoad(null);
    } catch (error) {
      if (!controller.signal.aborted) {
        setSelectionLoad({ key: listing, error: error instanceof Error ? error.message : "Quest selection failed." });
      }
    } finally {
      if (selectionRead.current === controller) {
        selectionRead.current = null;
        if (controller.signal.aborted) setSelectionLoad((previous) => previous?.key === listing ? null : previous);
      }
    }
  }

  function selectRow(row: QuestSelection, shift: boolean, extend: boolean, checkbox?: boolean) {
    if (scope === null || save.blocked || !canSelect(row)) return;
    if (shift && anchor?.listing === listing) {
      const rows = questRange(availableRows, anchor.id, row.id);
      const mode = extend ? "add" : "replace";
      if (rows !== null) select(rows, mode);
      else if (bulkSelection) void selectResults({ start: anchor.id, end: row.id, mode });
      else select([row], mode, row.id);
      return;
    }
    const mode = checkbox !== undefined ? checkbox ? "add" : "remove"
      : extend ? activeEdit?.rows.has(row.id) ? "remove" : "add" : "replace";
    select([row], mode, row.id);
  }

  function clickRow(row: CatalogQuest, event: MouseEvent<HTMLTableRowElement>) {
    if (!(event.target instanceof Element) || event.target.closest("button, input, [role=menuitem]")) return;
    if (event.shiftKey || event.ctrlKey || event.metaKey) event.preventDefault();
    selectRow(row, event.shiftKey, event.ctrlKey || event.metaKey);
  }

  function openRowMenu(row: CatalogQuest, anchor?: Element) {
    setOpenMenu({ id: row.id, anchor });
    if (scope !== null && !save.blocked && canSelect(row) && !activeEdit?.rows.has(row.id)) {
      select([row], "replace", row.id);
    }
  }

  function reviewRows(rows: QuestSelection[], changes: Changes, script?: string) {
    if (scope === null || save.blocked || !rows.length) return;
    cancelSelectionRead();
    setEditing({ scope, rows: new Map(rows.map((row) => [row.id, row])), changes, script, review: true });
  }

  function editFlag(flag: Flag, value: string) {
    if (!activeEdit || save.blocked) return;
    const changes = { ...activeEdit.changes };
    if (value === "") delete changes[flag];
    else changes[flag] = value === "true";
    setEditing({ ...activeEdit, changes, review: false });
  }

  function confirm() {
    if (activeEdit?.review && changed && !selecting && submit(selected, activeEdit.changes, scriptEdit)) setEditing(null);
  }
  function applySearch(event: FormEvent) {
    event.preventDefault();
    cancelSelectionRead();
    setSearch(draft.trim());
    setOffset(0);
  }
  function changeSort(column: Sort) {
    cancelSelectionRead();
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
        cancelSelectionRead();
        setDraft("");
        setSearch("");
        setOffset(0);
      }}>Clear</Button>
      <Button type="button" variant="outline" disabled={catalog.isFetching}
        onClick={() => void catalog.refetch()}>Update</Button>
    </form>
    {catalog.error ? <p role="alert"><RequestErrorText error={catalog.error} /></p>
      : !page ? <p role="status">Loading quest catalog…</p>
      : page.status === "waiting" ? <p role="status">Waiting for the catalog from this publisher.</p>
      : page.status === "unavailable" ? <p>Quest catalog unavailable for this character.</p>
      : <>
        <p className="muted">{page.total.toLocaleString()} {page.total === 1 ? "quest" : "quests"}
          {!page.fresh && " · Last observed, reporter stale"}</p>
        {scope !== null && <div className="actions" aria-label="Quest selection">
          <Button variant="outline" disabled={save.blocked || !unselectedRows.length
            || selected.length + unselectedRows.length > selectionLimit}
            onClick={() => select(unselectedRows, "add")}>Select page</Button>
          {bulkSelection && <Button variant="outline" disabled={save.blocked || selecting || page.total === 0}
            aria-keyshortcuts="Control+A Meta+A" onClick={() => void selectResults()}>Select all results</Button>}
          <Button variant="outline" disabled={save.blocked || (!selected.length && !selecting)} onClick={() => {
            cancelSelectionRead();
            setEditing(null);
            setAnchor(null);
          }}>Clear selection</Button>
          {selected.length > 0 && <span role="status">{selected.length.toLocaleString()} selected</span>}
          {selecting && <span role="status">Selecting quests…</span>}
          {load?.error && <span role="alert">{load.error}</span>}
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
            {!activeEdit.review && <Button disabled={!changed || save.blocked || selecting}
              onClick={() => setEditing({ ...activeEdit, review: true })}>Review changes</Button>}
          </div>
          {activeEdit.review && <QuestChangeReview character={character} profile={editProfile ?? ""}
            rows={selected} changes={activeEdit.changes} scriptLabel={scriptEdit ? scriptChoice?.label ?? "None" : undefined}
            blocked={!changed || save.blocked || selecting} confirm={confirm}
            close={() => setEditing({ ...activeEdit, review: false })} />}
        </div>}
        {page.rows.length ? <div className="table-scroll"><table onKeyDown={(event) => {
          if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "a" && bulkSelection && !save.blocked) {
            event.preventDefault();
            void selectResults();
          }
        }}>
          <thead><tr>{scope !== null && <th scope="col">Select</th>}{(Object.keys(columns) as Sort[]).map((column) => (
            <th key={column} scope="col" aria-sort={sort === column ? direction === "asc" ? "ascending" : "descending" : undefined}>
              <button type="button" className="item-name" onClick={() => changeSort(column)}>{columns[column]}</button>
            </th>
          ))}<th scope="col">Actions</th></tr></thead>
          <tbody>{page.rows.map((quest) => {
            const isSelected = activeEdit?.rows.has(quest.id) ?? false;
            const menu = openMenu?.id === quest.id ? openMenu : null;
            const targets = !menu ? [] : isSelected ? selected : canSelect(quest) ? [quest] : [];
            const canUseScript = targets.length > 0 && scriptChoices != null
              && targets.every((row) => row.automation?.has_script != null);
            return <tr key={quest.id} data-quest-selected={isSelected ? "true" : undefined}
              onClick={(event) => clickRow(quest, event)} onContextMenu={(event) => {
                event.preventDefault();
                openRowMenu(quest, event.target instanceof Element ? event.target : event.currentTarget);
              }}>
              {scope !== null && <td><input type="checkbox" aria-label={`Select ${quest.name} (${quest.id})`}
                checked={isSelected}
                disabled={save.blocked || !canSelect(quest)
                  || (selected.length >= selectionLimit && !isSelected)}
                onClick={(event) => event.stopPropagation()}
                onKeyDown={(event) => {
                  if (event.key === " " && event.shiftKey) {
                    event.preventDefault();
                    selectRow(quest, true, event.ctrlKey || event.metaKey);
                  }
                }}
                onChange={(event) => {
                  const native = event.nativeEvent;
                  const extend = ("ctrlKey" in native && native.ctrlKey === true)
                    || ("metaKey" in native && native.metaKey === true);
                  selectRow(quest, "shiftKey" in native && native.shiftKey === true, extend, event.target.checked);
                }} /></td>}
              <td>{quest.id}</td><th scope="row" title={quest.code}>{quest.name}</th>
              <td>{targetLabel(quest.npcs) || "—"}</td><td>{targetLabel(quest.monsters) || "—"}</td><td>{quest.level ?? "—"}</td>
              <td>{flagLabel(quest.automation?.enabled)}</td><td>{flagLabel(quest.automation?.return_scroll)}</td>
              <td>{flagLabel(quest.automation?.has_script, "Assigned", "None")}</td>
              <td><QuestRowMenu quest={quest} open={menu !== null} anchor={menu?.anchor} onOpenChange={(open) => {
                if (open) openRowMenu(quest);
                else setOpenMenu((current) => current?.id === quest.id ? null : current);
              }} onView={() => setDetailsId(quest.id)} editable={scope !== null} pending={save.blocked || selecting}
                targets={targets} canPickScript={canUseScript && Boolean(scriptChoices?.length)}
                canClearScript={canUseScript && targets.some((row) => row.automation?.has_script === true)}
                onScript={() => { if (scope !== null) setScriptPicker({ scope, targets, chosen: "" }); }}
                onClearScript={() => reviewRows(targets, {}, "clear")}
                onFlag={(flag, value) => reviewRows(targets, { [flag]: value })} /></td>
            </tr>;
          })}</tbody>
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
    <QuestDetails id={id} character={character} quest={details} close={() => setDetailsId(null)} />
    <QuestScriptPicker picker={picker} choices={scriptChoices} blocked={save.blocked}
      choose={(chosen) => { if (picker) setScriptPicker({ ...picker, chosen }); }}
      review={() => { if (picker) reviewRows(picker.targets, {}, picker.chosen); setScriptPicker(null); }}
      close={() => setScriptPicker(null)} />
  </section>;
}

export function QuestChangeReview({ character, profile, rows, changes, scriptLabel, blocked, confirm, close }: {
  character: Character; profile: string; rows: QuestSelection[]; changes: Changes; scriptLabel?: string;
  blocked: boolean; confirm: () => void; close: () => void;
}) {
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => heading.current?.focus(), []);
  return <section aria-label="Review quest changes" className="stack">
    <h3 ref={heading} tabIndex={-1}>Review quest changes</h3>
    <p>Save to {character.name} on {character.server} with {profileLabel(profile)} active.</p>
    <ul className="quest-review-rows">{rows.map((row) => <li key={row.id}>{row.name} ({row.id})
      {editableFlags.map((flag) => changes[flag] === undefined ? null : <span key={flag}>
        {` · ${columns[flag]} ${flagLabel(row.automation?.[flag])} → ${flagLabel(changes[flag])}`}
      </span>)}
      {scriptLabel !== undefined && <span>{` · Script ${flagLabel(row.automation?.has_script, "Assigned", "None")} → ${scriptLabel}`}</span>}
    </li>)}</ul>
    <div className="actions">
      <Button disabled={blocked} onClick={confirm}>Confirm save</Button>
      <Button variant="outline" onClick={close}>Cancel review</Button>
    </div>
  </section>;
}

export function QuestScriptPicker({ picker, choices, blocked, choose, review, close }: {
  picker: Pick<ScriptPicker, "targets" | "chosen"> | null; choices?: CatalogPage["script_choices"]; blocked: boolean;
  choose: (chosen: string) => void; review: () => void; close: () => void;
}) {
  return <Dialog.Root open={picker !== null} onOpenChange={(open) => { if (!open) close(); }}>
    <Dialog.Portal>
      <Dialog.Backdrop className="pin-backdrop" />
      <Dialog.Popup className="panel pin-dialog stack">
        <Dialog.Title>Walk script</Dialog.Title>
        {picker && <>
          <Dialog.Description>Choose a script configured on the phBot PC for the {picker.targets.length.toLocaleString()}
            {picker.targets.length === 1 ? " selected quest." : " selected quests."}</Dialog.Description>
          <label>Walk script{" "}<select value={picker.chosen} onChange={(event) => choose(event.target.value)}>
            <option value="">Choose a script</option>
            {choices?.map((choice) => <option key={choice.id} value={choice.id}>{choice.label}</option>)}
          </select></label>
          <div className="actions">
            <Button disabled={blocked || !choices?.some((choice) => choice.id === picker.chosen)} onClick={review}>Review changes</Button>
            <Dialog.Close render={<Button variant="outline" />}>Cancel</Dialog.Close>
          </div>
        </>}
      </Dialog.Popup>
    </Dialog.Portal>
  </Dialog.Root>;
}

export function QuestRowMenu({ quest, open, anchor, onOpenChange, onView, active, editable, pending, targets,
  canPickScript, canClearScript, onScript, onClearScript, onFlag }: {
  quest: { id: number; name: string }; open: boolean; anchor?: Element; active?: boolean;
  onOpenChange: (open: boolean) => void; onView: () => void;
  editable: boolean; pending: boolean; targets: QuestSelection[];
  canPickScript: boolean; canClearScript: boolean; onScript: () => void; onClearScript: () => void;
  onFlag: (flag: Flag, value: boolean) => void;
}) {
  const triggerId = useId();
  function cannotSet(flag: Flag, value: boolean) {
    return pending || targets.some((row) => row.automation?.[flag] == null)
      || targets.every((row) => row.automation?.[flag] === value);
  }
  const automation = <>
    <Menu.Item className="theme-menu-item" disabled={cannotSet("enabled", true)}
      onClick={() => onFlag("enabled", true)}>Enable</Menu.Item>
    <Menu.Item className="theme-menu-item" disabled={cannotSet("return_scroll", true)}
      onClick={() => onFlag("return_scroll", true)}>Use Return Scroll</Menu.Item>
    <Menu.Item className="theme-menu-item" disabled={pending || !canPickScript}
      onClick={onScript}>Set Walk Script…</Menu.Item>
    <Menu.Item className="theme-menu-item" disabled={cannotSet("enabled", false)}
      onClick={() => onFlag("enabled", false)}>Disable</Menu.Item>
    <Menu.Item className="theme-menu-item" disabled={cannotSet("return_scroll", false)}
      onClick={() => onFlag("return_scroll", false)}>Don't Use a Return Scroll</Menu.Item>
    <Menu.Item className="theme-menu-item" disabled={pending || !canClearScript}
      onClick={onClearScript}>Clear Walk Script</Menu.Item>
  </>;
  return <Menu.Root open={open} triggerId={triggerId} onOpenChange={onOpenChange} modal={false}>
    <Menu.Trigger id={triggerId} render={<Button variant="outline" size="sm"
      aria-label={`Actions for ${quest.name} (${quest.id})`} />}>Actions</Menu.Trigger>
    <Menu.Portal>
      <Menu.Positioner className="theme-positioner" anchor={anchor} align="end" sideOffset={8}>
        <Menu.Popup className="theme-menu" aria-label={`Quest actions for ${quest.name}`}>
          <Menu.Item className="theme-menu-item" onClick={onView}>View</Menu.Item>
          {active && <Menu.Item className="theme-menu-item" disabled>Abandon</Menu.Item>}
          {editable && (active ? <Menu.SubmenuRoot>
            <Menu.SubmenuTrigger className="theme-menu-item">Auto Quest <span aria-hidden="true">›</span></Menu.SubmenuTrigger>
            <Menu.Portal>
              <Menu.Positioner className="theme-positioner" align="start" sideOffset={6}>
                <Menu.Popup className="theme-menu" aria-label="Auto Quest">
                  {automation}
                  <Menu.Item className="theme-menu-item" disabled>Clear Training Areas</Menu.Item>
                  <Menu.Item className="theme-menu-item" disabled>Set quest training area</Menu.Item>
                </Menu.Popup>
              </Menu.Positioner>
            </Menu.Portal>
          </Menu.SubmenuRoot> : automation)}
        </Menu.Popup>
      </Menu.Positioner>
    </Menu.Portal>
  </Menu.Root>;
}

export function QuestDetails({ id, character, quest, active, close }: {
  id: string; character: Character;
  quest: { id: number; code: string | null; name: string } | null; active?: boolean; close: () => void;
}) {
  const filter: Record<string, string> = quest ? { quest_id: String(quest.id) } : {};
  if (active) filter.active = "true";
  const canRead = quest?.code != null;
  const result = useQuestCatalog(id, filter, character, canRead);
  const details = result.error ? undefined : result.data?.rows.find((row) => row.id === quest?.id && row.code === quest?.code);
  return <Dialog.Root open={quest !== null} onOpenChange={(open) => { if (!open) close(); }}>
    <Dialog.Portal>
      <Dialog.Backdrop className="pin-backdrop" />
      <Dialog.Popup className="panel pin-dialog quest-details-dialog stack">
        {quest && <>
          <Dialog.Title>{quest.name}</Dialog.Title>
          {details?.notice ? <p className="quest-notice">{details.notice}</p>
            : canRead && result.isPending ? <p role="status">Loading game description…</p>
            : canRead && result.error ? <p role="alert"><RequestErrorText error={result.error} /></p>
            : <p className="muted">Game description unavailable.</p>}
          <dl className="quest-details-facts">
            <dt>ID</dt><dd>{quest.id}</dd>
            {quest.code && <><dt>Code</dt><dd>{quest.code}</dd></>}
            {details && <>
              <dt>Level</dt><dd>{details.level ?? "—"}</dd>
              <dt>NPC</dt><dd>{targetLabel(details.npcs) || "—"}</dd>
              <dt>Monster</dt><dd>{targetLabel(details.monsters) || "—"}</dd>
              <dt>Enabled</dt><dd>{flagLabel(details.automation?.enabled)}</dd>
              <dt>Return scroll</dt><dd>{flagLabel(details.automation?.return_scroll)}</dd>
              <dt>Walk script</dt><dd>{flagLabel(details.automation?.has_script, "Assigned", "None")}</dd>
            </>}
          </dl>
          <Dialog.Close render={<Button variant="outline" />}>Close</Dialog.Close>
        </>}
      </Dialog.Popup>
    </Dialog.Portal>
  </Dialog.Root>;
}
