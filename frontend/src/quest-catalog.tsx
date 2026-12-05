import { useEffect, useId, useRef, useState, type FormEvent, type MouseEvent } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Dialog } from "@base-ui/react/dialog";
import { Menu } from "@base-ui/react/menu";
import { Button } from "./components/ui/button";
import { useReportedRevision } from "./lib/reported-revision";
import { rejectsCachedData, readableQueryData, api, type Character } from "./lib/api";
import { useLiveCatalogMarker } from "./lib/live-views";
import { useCopy, useLocale } from "./lib/locale";
import { previousPageOffset } from "./lib/offset-pagination";
import { questCopy } from "./lib/quest-copy";
import { questNpcLabel, targetLabel, type ActiveQuestNpc, type QuestTarget } from "./lib/quest-labels";
import { profileLabel } from "./native-selection";
import { ProfileSaveFeedback, useProfileSave } from "./profile-settings";
import { RequestErrorText } from "./request-error-text";

export type ActiveQuestObjective = {
  id: number;
  code: string | null;
  notice: string | null;
  progress: number | null;
  completed: boolean | null;
};
type QuestAutomation = { enabled: boolean | null; return_scroll: boolean | null; has_script: boolean | null };
export type QuestSelection = { id: number; code: string; name: string; automation?: QuestAutomation };
type CatalogQuest = QuestSelection & { level: number | null; npcs: QuestTarget[]; monsters: QuestTarget[]; notice?: string };
type CatalogPage<Row = CatalogQuest> = {
  status: "unavailable" | "waiting" | "ready";
  at: number | null; revision: string | null; fresh: boolean;
  total: number; rows: Row[]; next_offset: number | null;
  previous_offset?: number | null;
  rules_revision: string | null; edit_profile: string | null;
  script_choices: { id: string; label: string }[] | null;
  script_version: string | null;
  bulk_selection: boolean;
  search_locale?: "tr" | null;
};
type CatalogMarker = Pick<CatalogPage, "status" | "revision" | "rules_revision" | "fresh" | "edit_profile" | "script_version"
  | "bulk_selection" | "search_locale">;
const catalogPageKeys = ["quest-catalog"] as const;
const columns = ["id", "name", "npc", "monster", "level", "enabled", "return_scroll", "script"] as const;
type Sort = (typeof columns)[number];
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
type SelectionLoad = { key: string; error?: Error | "catalogChanged" | "rangeGone" | "selectionFailed" };
type ScriptPicker = { scope: string; targets: QuestSelection[]; chosen: string };
const legacySelectionLimit = 100;
const catalogSelectionLimit = 8192;

export type QuestEditorProps = { id: string; character: Character; csrf: string; canWrite: boolean };

function questRange(rows: QuestSelection[], start: number, end: number) {
  const first = rows.findIndex((row) => row.id === start);
  const last = rows.findIndex((row) => row.id === end);
  return first < 0 || last < 0 ? null : rows.slice(Math.min(first, last), Math.max(first, last) + 1);
}

function currentPage(page: CatalogPage | undefined, marker: CatalogMarker | undefined) {
  if (!page || !marker || page.status !== marker.status
      || (page.search_locale ?? null) !== (marker.search_locale ?? null)) return undefined;
  const fresh = page.fresh && marker.fresh;
  const current = page.revision === marker.revision && page.rules_revision === marker.rules_revision;
  const profile = current && fresh && page.edit_profile === marker.edit_profile ? page.edit_profile : null;
  return {
    ...page,
    fresh,
    edit_profile: profile,
    bulk_selection: profile != null && page.bulk_selection && marker.bulk_selection,
    script_choices: profile != null && page.script_version === marker.script_version ? page.script_choices : null,
  };
}

export function useQuestCatalog(id: string, filter: Record<string, string>, character?: Character, enabled = true,
  activityScope?: string) {
  const query = new URLSearchParams(filter).toString();
  const { live, marker } = useLiveCatalogMarker<CatalogMarker>(
    { topic: "quest_catalog", character: Number(id) }, id, "quest_catalog", catalogPageKeys, enabled,
  );
  const queryKey = ["quest-catalog", id, query, character?.profile, activityScope];
  const result = useQuery({
    queryKey,
    queryFn: ({ signal }) => api<CatalogPage>(`/api/characters/${encodeURIComponent(id)}/quest-catalog?${query}`, { signal }),
    meta: { characterAccess: true },
    enabled,
    refetchInterval: live ? false : 10000,
    refetchOnWindowFocus: !live,
  });
  useReportedRevision(queryKey, [character?.quest_catalog_revision, character?.quest_rules_revision,
    character?.quest_rules_edit, character?.quest_rules_bulk], enabled && !live, result.refetch);
  const received = readableQueryData(result);
  const data = live ? currentPage(received, marker) : received;
  return { data, error: result.error, isFetching: result.isFetching, refetch: result.refetch,
    isPending: !result.error && (result.isPending || (live && !data)), accessLost: (live && !marker) || rejectsCachedData(result.error) };
}

function flagLabel(value: boolean | null | undefined, trueLabel: string, falseLabel: string) {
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
    ? JSON.stringify([editProfile, page.revision, page.rules_revision, page.search_locale ?? null]) : null;
  const bulkSelection = scope !== null && page?.bulk_selection === true;

  useEffect(() => {
    if (saved.status === "done") void client.invalidateQueries({ queryKey: ["quest-catalog", id] });
  }, [client, id, saved.status]);

  function submit(rows: QuestSelection[], changes: Changes, script?: ScriptEdit) {
    if (saved.blocked || editProfile === null || !page?.revision || !page.rules_revision || !rows.length) return false;
    if (script && (!page.script_choices || (script.kind === "local" && !page.script_choices.some((choice) => choice.id === script.id)))) return false;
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
  const t = useCopy(questCopy);
  const locale = useLocale();
  const [draft, setDraft] = useState("");
  const [search, setSearch] = useState("");
  const [sort, setSort] = useState<Sort>("id");
  const [direction, setDirection] = useState<"asc" | "desc">("asc");
  const [offset, setOffset] = useState(0);
  const [editing, setEditing] = useState<Draft | null>(null);
  const [anchor, setAnchor] = useState<{ id: number; listing: string } | null>(null);
  const [selectionLoad, setSelectionLoad] = useState<SelectionLoad | null>(null);
  const [openMenu, setOpenMenu] = useState<{ id: number; anchor?: Element } | null>(null);
  const [viewing, setViewing] = useState<QuestSelection | null>(null);
  const [scriptPicker, setScriptPicker] = useState<ScriptPicker | null>(null);
  const selectionRead = useRef<AbortController | null>(null);
  const catalog = useQuestCatalog(id, { q: search, sort, direction, offset: String(offset) }, character);
  const page = catalog.data;
  const previous = previousPageOffset(offset, page?.total, page?.previous_offset);
  const recoverPage = previous !== null && page?.status === "ready" && page.rows.length === 0
    && !catalog.error && !catalog.isFetching;
  const details = catalog.accessLost || page?.status === "unavailable"
    || (page?.status === "ready" && !page.rows.some((row) => row.id === viewing?.id && row.code === viewing?.code)) ? null : viewing;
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
  useEffect(() => {
    if (recoverPage && previous !== null) setOffset((current) => current === offset ? previous : current);
  }, [offset, previous, recoverPage]);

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
      if (!results.bulk_selection
          || JSON.stringify([results.edit_profile, results.revision, results.rules_revision, results.search_locale ?? null]) !== scope) {
        setSelectionLoad({ key: listing, error: "catalogChanged" });
        return;
      }
      const rows = range ? questRange(results.rows, range.start, range.end) : results.rows;
      if (rows === null) {
        setSelectionLoad({ key: listing, error: "rangeGone" });
        return;
      }
      setRows(rows, range?.mode ?? "replace");
      if (!range) setAnchor(null);
      setSelectionLoad(null);
    } catch (error) {
      if (!controller.signal.aborted) {
        setSelectionLoad({ key: listing, error: error instanceof Error ? error : "selectionFailed" });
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
    <h2>{t("title")}</h2>
    <form className="actions" onSubmit={applySearch}>
      <label>{t("searchQuests")}
        <input value={draft} maxLength={160} placeholder={t("query")}
          onChange={(event) => setDraft(event.target.value)} />
      </label>
      <Button type="submit">{t("search")}</Button>
      <Button type="button" variant="outline" disabled={!draft && !search} onClick={() => {
        cancelSelectionRead();
        setDraft("");
        setSearch("");
        setOffset(0);
      }}>{t("clear")}</Button>
      <Button type="button" variant="outline" disabled={catalog.isFetching}
        onClick={() => void catalog.refetch()}>{t("update")}</Button>
    </form>
    {!page && catalog.error ? <p role="alert"><RequestErrorText error={catalog.error} /></p>
      : !page || recoverPage ? <p role="status">{t("loading")}</p>
      : page.status === "waiting" ? <p role="status">{t("waiting")}</p>
      : page.status === "unavailable" ? <p>{t("unavailableCatalog")}</p>
      : <>
        <p className="muted">{t(page.total === 1 ? "oneQuest" : "manyQuests", { count: page.total.toLocaleString(locale) })}
          {!page.fresh && ` · ${t("stale")}`}</p>
        {scope !== null && <div className="actions" aria-label={t("selection")}>
          <Button variant="outline" disabled={save.blocked || !unselectedRows.length
            || selected.length + unselectedRows.length > selectionLimit}
            onClick={() => select(unselectedRows, "add")}>{t("selectPage")}</Button>
          {bulkSelection && <Button variant="outline" disabled={save.blocked || selecting || page.total === 0}
            aria-keyshortcuts="Control+A Meta+A" onClick={() => void selectResults()}>{t("selectAll")}</Button>}
          <Button variant="outline" disabled={save.blocked || (!selected.length && !selecting)} onClick={() => {
            cancelSelectionRead();
            setEditing(null);
            setAnchor(null);
          }}>{t("clearSelection")}</Button>
          {selected.length > 0 && <span role="status">{t("selected", { count: selected.length.toLocaleString(locale) })}</span>}
          {selecting && <span role="status">{t("selecting")}</span>}
          {load?.error && <span role="alert">{load.error instanceof Error ? <RequestErrorText error={load.error} /> : t(load.error)}</span>}
        </div>}
        {activeEdit && selected.length > 0 && <div className="stack">
          <div className="actions">
            {editableFlags.map((flag) => <label key={flag}>{t(flag)}{" "}<select
              value={String(activeEdit.changes[flag] ?? "")} onChange={(event) => editFlag(flag, event.target.value)}
              disabled={save.blocked || selected.some((row) => row.automation?.[flag] == null)}>
              <option value="">{t("keepCurrent")}</option><option value="true">{t("yes")}</option><option value="false">{t("no")}</option>
            </select></label>)}
            {(scriptAvailable || activeEdit.script) && <label>{t("script")}{" "}<select value={activeEdit.script ?? ""}
              disabled={save.blocked} onChange={(event) => {
                setEditing({ ...activeEdit, script: event.target.value || undefined, review: false });
              }}>
              <option value="">{t("keepCurrent")}</option>
              {activeEdit.script && activeEdit.script !== "clear" && !scriptChoice
                && <option value={activeEdit.script} disabled>{t("scriptGone")}</option>}
              <option value="clear" disabled={!canClearScript}>{t("clearAssignment")}</option>
              {scriptChoices?.map((choice) => <option key={choice.id} value={choice.id}>{choice.label}</option>)}
            </select></label>}
            {!activeEdit.review && <Button disabled={!changed || save.blocked || selecting}
              onClick={() => setEditing({ ...activeEdit, review: true })}>{t("reviewChanges")}</Button>}
          </div>
          {activeEdit.review && <QuestChangeReview character={character} profile={editProfile ?? ""}
            rows={selected} changes={activeEdit.changes} scriptLabel={scriptEdit ? scriptChoice?.label ?? t("none") : undefined}
            blocked={!changed || save.blocked || selecting} confirm={confirm}
            close={() => setEditing({ ...activeEdit, review: false })} />}
        </div>}
        {page.rows.length ? <div className="table-scroll" role="region" tabIndex={0} aria-label={t("title")} onKeyDown={(event) => {
          if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "a" && bulkSelection && !save.blocked) {
            event.preventDefault();
            void selectResults();
          }
        }}><table>
          <thead><tr>{scope !== null && <th scope="col">{t("select")}</th>}{columns.map((column) => (
            <th key={column} scope="col" aria-sort={sort === column ? direction === "asc" ? "ascending" : "descending" : undefined}>
              <button type="button" className="item-name" onClick={() => changeSort(column)}>{t(column)}</button>
            </th>
          ))}<th scope="col">{t("actions")}</th></tr></thead>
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
              {scope !== null && <td><input type="checkbox" aria-label={t("selectQuest", { name: quest.name, id: String(quest.id) })}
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
              <td>{targetLabel(quest.npcs) || "—"}</td><td>{targetLabel(quest.monsters) || "—"}</td><td>{quest.level?.toLocaleString(locale) ?? "—"}</td>
              <td>{flagLabel(quest.automation?.enabled, t("yes"), t("no"))}</td><td>{flagLabel(quest.automation?.return_scroll, t("yes"), t("no"))}</td>
              <td>{flagLabel(quest.automation?.has_script, t("assigned"), t("none"))}</td>
              <td><QuestRowMenu quest={quest} open={menu !== null} anchor={menu?.anchor} onOpenChange={(open) => {
                if (open) openRowMenu(quest);
                else setOpenMenu((current) => current?.id === quest.id ? null : current);
              }} onView={() => setViewing(quest)} editable={scope !== null} pending={save.blocked || selecting}
                targets={targets} canPickScript={canUseScript && Boolean(scriptChoices?.length)}
                canClearScript={canUseScript && targets.some((row) => row.automation?.has_script === true)}
                onScript={() => { if (scope !== null) setScriptPicker({ scope, targets, chosen: "" }); }}
                onClearScript={() => reviewRows(targets, {}, "clear")}
                onFlag={(flag, value) => reviewRows(targets, { [flag]: value })} /></td>
            </tr>;
          })}</tbody>
        </table></div> : <p>{t(search ? "noMatch" : offset ? "noPage" : "noReported")}</p>}
        {(offset > 0 || page.next_offset !== null) && <div className="actions">
          <Button variant="outline" disabled={previous === null} onClick={() => {
            if (previous !== null) setOffset(previous);
          }}>{t("previous")}</Button>
          {page.rows.length > 0 && <span>{t("range", { from: (offset + 1).toLocaleString(locale), to: (offset + page.rows.length).toLocaleString(locale), total: page.total.toLocaleString(locale) })}</span>}
          <Button variant="outline" disabled={page.next_offset === null}
            onClick={() => { if (page.next_offset !== null) setOffset(page.next_offset); }}>{t("next")}</Button>
        </div>}
      </>}
    {canWrite && <ProfileSaveFeedback save={save} label={t("save")} />}
    <QuestDetails id={id} character={character} quest={details} close={() => setViewing(null)} />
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
  const t = useCopy(questCopy);
  const locale = useLocale();
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => heading.current?.focus(), []);
  return <section aria-label={t("review")} className="stack">
    <h3 ref={heading} tabIndex={-1}>{t("review")}</h3>
    <p>{t("saveTo", { name: character.name, server: character.server, profile: profileLabel(profile, locale) })}</p>
    <ul className="quest-review-rows">{rows.map((row) => <li key={row.id}>{row.name} ({row.id})
      {editableFlags.map((flag) => changes[flag] === undefined ? null : <span key={flag}>
        {" · "}{t("change", { field: t(flag), before: flagLabel(row.automation?.[flag], t("yes"), t("no")),
          after: flagLabel(changes[flag], t("yes"), t("no")) })}
      </span>)}
      {scriptLabel !== undefined && <span>{" · "}{t("change", { field: t("script"), before: flagLabel(row.automation?.has_script, t("assigned"), t("none")), after: scriptLabel })}</span>}
    </li>)}</ul>
    <div className="actions">
      <Button disabled={blocked} onClick={confirm}>{t("confirm")}</Button>
      <Button variant="outline" onClick={close}>{t("cancelReview")}</Button>
    </div>
  </section>;
}

export function QuestScriptPicker({ picker, choices, blocked, choose, review, close }: {
  picker: Pick<ScriptPicker, "targets" | "chosen"> | null; choices?: CatalogPage["script_choices"]; blocked: boolean;
  choose: (chosen: string) => void; review: () => void; close: () => void;
}) {
  const t = useCopy(questCopy);
  const locale = useLocale();
  return <Dialog.Root open={picker !== null} onOpenChange={(open) => { if (!open) close(); }}>
    <Dialog.Portal>
      <Dialog.Backdrop className="pin-backdrop" />
      <Dialog.Popup className="panel pin-dialog stack">
        <Dialog.Title>{t("script")}</Dialog.Title>
        {picker && <>
          <Dialog.Description>{t(picker.targets.length === 1 ? "scriptHelpOne" : "scriptHelpMany", { count: picker.targets.length.toLocaleString(locale) })}</Dialog.Description>
          <label>{t("script")}{" "}<select value={picker.chosen} onChange={(event) => choose(event.target.value)}>
            <option value="">{t("chooseScript")}</option>
            {choices?.map((choice) => <option key={choice.id} value={choice.id}>{choice.label}</option>)}
          </select></label>
          <div className="actions">
            <Button disabled={blocked || !choices?.some((choice) => choice.id === picker.chosen)} onClick={review}>{t("reviewChanges")}</Button>
            <Dialog.Close render={<Button variant="outline" />}>{t("cancel")}</Dialog.Close>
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
  const t = useCopy(questCopy);
  const triggerId = useId();
  function cannotSet(flag: Flag, value: boolean) {
    return pending || targets.some((row) => row.automation?.[flag] == null)
      || targets.every((row) => row.automation?.[flag] === value);
  }
  const automation = <>
    <Menu.Item className="theme-menu-item" disabled={cannotSet("enabled", true)}
      onClick={() => onFlag("enabled", true)}>{t("enable")}</Menu.Item>
    <Menu.Item className="theme-menu-item" disabled={cannotSet("return_scroll", true)}
      onClick={() => onFlag("return_scroll", true)}>{t("useReturn")}</Menu.Item>
    <Menu.Item className="theme-menu-item" disabled={pending || !canPickScript}
      onClick={onScript}>{t("setScript")}</Menu.Item>
    <Menu.Item className="theme-menu-item" disabled={cannotSet("enabled", false)}
      onClick={() => onFlag("enabled", false)}>{t("disable")}</Menu.Item>
    <Menu.Item className="theme-menu-item" disabled={cannotSet("return_scroll", false)}
      onClick={() => onFlag("return_scroll", false)}>{t("noReturn")}</Menu.Item>
    <Menu.Item className="theme-menu-item" disabled={pending || !canClearScript}
      onClick={onClearScript}>{t("clearScript")}</Menu.Item>
  </>;
  return <Menu.Root open={open} triggerId={triggerId} onOpenChange={onOpenChange} modal={false}>
    <Menu.Trigger id={triggerId} render={<Button variant="outline" size="sm"
      aria-label={t("actionsFor", { name: quest.name, id: String(quest.id) })} />}>{t("actions")}</Menu.Trigger>
    <Menu.Portal>
      <Menu.Positioner className="theme-positioner" anchor={anchor} align="end" sideOffset={8}>
        <Menu.Popup className="theme-menu" aria-label={t("questActions", { name: quest.name })}>
          <Menu.Item className="theme-menu-item" onClick={onView}>{t("view")}</Menu.Item>
          {active && <Menu.Item className="theme-menu-item" disabled>{t("abandon")}</Menu.Item>}
          {editable && (active ? <Menu.SubmenuRoot>
            <Menu.SubmenuTrigger className="theme-menu-item">{t("autoQuest")} <span aria-hidden="true">›</span></Menu.SubmenuTrigger>
            <Menu.Portal>
              <Menu.Positioner className="theme-positioner" align="start" sideOffset={6}>
                <Menu.Popup className="theme-menu" aria-label={t("autoQuest")}>
                  {automation}
                  <Menu.Item className="theme-menu-item" disabled>{t("clearAreas")}</Menu.Item>
                  <Menu.Item className="theme-menu-item" disabled>{t("setArea")}</Menu.Item>
                </Menu.Popup>
              </Menu.Positioner>
            </Menu.Portal>
          </Menu.SubmenuRoot> : automation)}
        </Menu.Popup>
      </Menu.Positioner>
    </Menu.Portal>
  </Menu.Root>;
}

export function QuestDetails({ id, character, quest, npcModels, objectives, active, activityScope, close }: {
  id: string; character: Character;
  quest: { id: number; code: string | null; name: string } | null;
  npcModels?: ActiveQuestNpc[]; objectives?: ActiveQuestObjective[]; active?: boolean; activityScope?: string; close: () => void;
}) {
  const t = useCopy(questCopy);
  const locale = useLocale();
  const filter: Record<string, string> = quest ? { quest_id: String(quest.id) } : {};
  if (active) filter.active = "true";
  const canRead = quest?.code != null;
  const result = useQuestCatalog(id, filter, character, canRead, activityScope);
  const details = result.data?.rows.find((row) => row.id === quest?.id && row.code === quest?.code);
  const npc = questNpcLabel(npcModels, details?.npcs, (model) => t("model", { id: String(model) }));
  return <Dialog.Root open={quest !== null && !result.accessLost} onOpenChange={(open) => { if (!open) close(); }}>
    <Dialog.Portal>
      <Dialog.Backdrop className="pin-backdrop" />
      <Dialog.Popup className="panel pin-dialog quest-details-dialog stack">
        {quest && <>
          <Dialog.Title>{details?.name ?? quest.name}</Dialog.Title>
          {details?.notice ? <p className="quest-notice">{details.notice}</p>
            : canRead && result.isPending ? <p role="status">{t("loadingDescription")}</p>
            : canRead && result.error ? <p role="alert"><RequestErrorText error={result.error} /></p>
            : <p className="muted">{t("noDescription")}</p>}
          <dl className="quest-details-facts">
            <dt>{t("id")}</dt><dd>{quest.id}</dd>
            {quest.code && <><dt>{t("code")}</dt><dd>{quest.code}</dd></>}
            {details && <>
              <dt>{t("level")}</dt><dd>{details.level?.toLocaleString(locale) ?? "—"}</dd>
            </>}
            {(details || npc) && <><dt>{t("npc")}</dt><dd>{npc || "—"}</dd></>}
            {details && <>
              <dt>{t("monster")}</dt><dd>{targetLabel(details.monsters) || "—"}</dd>
              <dt>{t("enabled")}</dt><dd>{flagLabel(details.automation?.enabled, t("yes"), t("no"))}</dd>
              <dt>{t("return_scroll")}</dt><dd>{flagLabel(details.automation?.return_scroll, t("yes"), t("no"))}</dd>
              <dt>{t("script")}</dt><dd>{flagLabel(details.automation?.has_script, t("assigned"), t("none"))}</dd>
            </>}
          </dl>
          {objectives && <section>
            <h3>{t("objectives")}</h3>
            {objectives.length === 0 ? <p>{t("noObjectives")}</p> : <ul className="divided-list">
              {objectives.map((objective) => (
                <li key={JSON.stringify([objective.id, objective.code])}>
                  <strong>{objective.notice ?? objective.code ?? t("objectiveId", { id: String(objective.id) })}</strong>
                  {objective.progress !== null && <> · {t("objectiveProgress", { count: objective.progress.toLocaleString(locale) })}</>}
                  {objective.completed !== null && <> · {t(objective.completed ? "complete" : "incomplete")}</>}
                </li>
              ))}
            </ul>}
          </section>}
          <Dialog.Close render={<Button variant="outline" />}>{t("close")}</Dialog.Close>
        </>}
      </Dialog.Popup>
    </Dialog.Portal>
  </Dialog.Root>;
}
