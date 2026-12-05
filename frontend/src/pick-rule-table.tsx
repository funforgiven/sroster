import { useEffect, useId, useRef, useState } from "react";
import { Menu } from "@base-ui/react/menu";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { readableQueryData, api, type Character, type PickRuleSource } from "./lib/api";
import { useCopy, useLocale, type Locale } from "./lib/locale";
import { pickFacetLabel, pickFilterCopy } from "./lib/pick-filter-copy";
import { useReportedRevision } from "./lib/reported-revision";
import { useSavedItemRules } from "./lib/saved-item-rules";
import { ProfileSaveFeedback, useProfileSave } from "./profile-settings";
import { profileLabel } from "./native-selection";
import { RequestErrorText } from "./request-error-text";

const booleanColumns = ["pick", "pet_pick", "sell", "store", "drop", "store_guild", "take_storage", "take_guild"] as const;
const quantityColumns = ["take_quantity", "pick_quantity"] as const;
const tableColumns = [...booleanColumns, "take_quantity", "has_sound", "pick_quantity"] as const;
const filterFlags = ["", "configured", ...booleanColumns] as const;
const sortedColumns = ["name", "id", "level", ...tableColumns] as const;
const pageSize = 50;
const quantityLimit = 100_000;
type Sort = (typeof sortedColumns)[number];
type Flag = (typeof booleanColumns)[number];
type Quantity = (typeof quantityColumns)[number];
type Column = Flag | Quantity;
type Editor = Quantity | "has_sound";
type RuleValue = boolean | number;
type PickText = ReturnType<typeof useCopy<keyof typeof pickFilterCopy>>;
type SelectionError = Error | "limit" | "changed" | "loadSelection";
type RuleChanges = Partial<Record<Column, RuleValue>>;
type SoundEdit = { kind: "assign"; id: string } | { kind: "clear" };
type SoundChoice = { id: string; label: string };
type FacetChoice = { key: string; label: string };
type Facets = {
  categories: (FacetChoice & { subcategories: FacetChoice[]; requires_subcategory: boolean })[];
  degrees: number[];
  genders: ("male" | "female")[];
};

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
  source: PickRuleSource | null;
  search_locale?: "tr" | null;
  edit_profile: string | null;
  selection_limit: number | null;
  facets: Facets | null;
  sound_choices?: SoundChoice[] | null;
  total: number;
  rows: PickRule[];
  next_offset: number | null;
};

type EditDraft = {
  scope: string;
  revision: string;
  profile: string;
  source: PickRuleSource | null;
  rows: Map<number, PickRule>;
  anchor?: number;
  changes: Partial<Record<Flag, boolean>>;
  quantities: Partial<Record<Quantity, string>>;
  sound?: string;
  review: boolean;
};

type SaveRequest = {
  action: "edit_pick_rules";
  request_id: string;
  parameters: { profile: string; expected_revision: string; scope?: "locale_shared";
    item_ids: number[]; changes: RuleChanges; sound?: SoundEdit };
};

function ruleLabel(value: RuleValue | null | undefined, t: PickText, locale: Locale) {
  if (value == null) return t("unavailable");
  if (typeof value === "number") return value.toLocaleString(locale);
  return t(value ? "on" : "off");
}

function cellLabel(row: PickRule, column: (typeof tableColumns)[number], t: PickText, locale: Locale) {
  if (column === "has_sound" && row.has_sound != null) return t(row.has_sound ? "soundSet" : "none");
  return ruleLabel(row[column], t, locale);
}

function quantityValue(raw: string): number | undefined {
  if (!/^\d+$/.test(raw)) return undefined;
  const value = Number(raw);
  return Number.isSafeInteger(value) && value <= quantityLimit ? value : undefined;
}

function itemLabel(row: PickRule, t: PickText) {
  return row.name ?? row.code ?? t("itemFallback", { id: String(row.id) });
}

export function PickRuleTable({ id, character, csrf, canWrite }: {
  id: string; character: Character; csrf: string; canWrite: boolean;
}) {
  const t = useCopy(pickFilterCopy);
  const locale = useLocale();
  const [draft, setDraft] = useState("");
  const [term, setTerm] = useState("");
  const [category, setCategory] = useState<string | null>(null);
  const [subcategory, setSubcategory] = useState("");
  const [degree, setDegree] = useState("");
  const [gender, setGender] = useState("");
  const [flag, setFlag] = useState("");
  const [sort, setSort] = useState<Sort>("id");
  const [descending, setDescending] = useState(false);
  const [offset, setOffset] = useState(0);
  const [editing, setEditing] = useState<EditDraft | null>(null);
  const [menu, setMenu] = useState<{ scope: string; id: number; anchor?: Element } | null>(null);
  const [focus, setFocus] = useState<{ scope: string; field: Editor } | null>(null);
  const [selectionStatus, setSelectionStatus] = useState<{ scope: string; controller?: AbortController; error?: SelectionError } | null>(null);
  const selectionRead = useRef<AbortController | null>(null);
  const editorId = useId();
  const client = useQueryClient();
  const updates = useSavedItemRules("pick_rules", id);
  const save = useProfileSave<SaveRequest>(id, csrf, canWrite);
  const filter = new URLSearchParams({ sort, descending: String(descending) });
  if (term) filter.set("q", term);
  if (category) filter.set("category", category);
  if (subcategory) filter.set("subcategory", subcategory);
  if (degree) filter.set("degree", degree);
  if (gender) filter.set("gender", gender);
  if (flag) filter.set("flag", flag);
  const path = `/api/characters/${encodeURIComponent(id)}/pick-rules?${filter}`;
  const queryKey = ["pick-rules", id, character.profile, character.pick_rules_source, path, offset, category === null];
  const request = useQuery({
    queryKey,
    meta: { characterAccess: true },
    queryFn: ({ signal }) => api<Page>(`${path}&offset=${offset}&limit=${category === null ? 1 : pageSize}`, { signal }),
    placeholderData: (previous, query) => query?.queryKey[1] === id && query.queryKey[2] === character.profile
      && query.queryKey[3] === character.pick_rules_source ? previous : undefined,
    refetchInterval: updates.live ? false : 30000,
    refetchOnWindowFocus: !updates.live,
  });
  useReportedRevision(queryKey, [character.pick_rules_revision, character.pick_rules_ez, character.pick_rules_edit], !updates.live, request.refetch);
  const received = readableQueryData(request);
  const currentPage = received && updates.readable(received) ? received : undefined;
  const page = request.isPlaceholderData ? undefined : currentPage;
  const source = page?.source ?? null;
  const facets = currentPage?.facets;
  const categoryChoice = facets?.categories.find((choice) => choice.key === category);
  const editProfile = category !== null && page?.status === "ready" && page.fresh && !request.error
    && character.online && character.pick_rules_edit === true && canWrite && csrf && updates.matches(page) && updates.editable
    && typeof page.edit_profile === "string" && page.edit_profile === character.profile
    && page.revision === character.pick_rules_revision && source === (character.pick_rules_source ?? null)
    ? page.edit_profile : null;
  const editRevision = editProfile !== null ? page?.revision ?? null : null;
  const selectionLimit = editRevision === null ? 0 : page?.selection_limit ?? 100;
  const searchLocale = page?.search_locale ?? null;
  const scope = editRevision === null ? null : JSON.stringify([path, editRevision, editProfile, source, searchLocale]);
  const draftEdit = editing?.scope === scope ? editing : null;
  const selected = draftEdit ? [...draftEdit.rows.values()] : [];
  const status = selectionStatus?.scope === scope ? selectionStatus : null;
  const selecting = status?.controller !== undefined && status.error === undefined;
  const blocked = selecting || save.blocked;
  const supported = new Set(tableColumns.filter((column) => selected.every((row) => row[column] != null)));
  const hasSelectedSound = selected.some((row) => row.has_sound === true);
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
  const soundAvailable = page?.sound_choices != null && supported.has("has_sound");
  const chosenSound = page?.sound_choices?.find((choice) => choice.id === draftEdit?.sound);
  const sound: SoundEdit | undefined = !soundAvailable ? undefined
    : chosenSound ? { kind: "assign", id: chosenSound.id }
    : draftEdit?.sound === "clear" ? { kind: "clear" } : undefined;
  const invalidSound = !!draftEdit?.sound && sound === undefined;
  const changed = changes.some(({ column, value }) => selected.some((row) => row[column] !== value))
    || sound?.kind === "assign" || sound?.kind === "clear" && hasSelectedSound;
  const pageSelection = page?.rows.filter((row) => !draftEdit?.rows.has(row.id)) ?? [];

  useEffect(() => {
    if (save.status === "done") void client.invalidateQueries({ queryKey: ["pick-rules", id] });
  }, [client, id, save.status]);

  useEffect(() => () => {
    selectionRead.current?.abort();
    selectionRead.current = null;
  }, [scope]);

  useEffect(() => {
    if (focus && focus.scope === scope) document.getElementById(`${editorId}-${focus.field}`)?.focus();
  }, [editorId, focus, scope]);

  function resetView() {
    selectionRead.current?.abort();
    setSelectionStatus(null);
    setEditing(null);
    setMenu(null);
    setFocus(null);
    setOffset(0);
  }

  function changeSort(column: Sort) {
    resetView();
    setDescending(column === sort && !descending);
    setSort(column);
  }

  function changeCategory(value: string | null) {
    resetView();
    setCategory(value);
    const choice = facets?.categories.find((option) => option.key === value);
    setSubcategory(choice?.requires_subcategory ? choice.subcategories[0]?.key ?? "" : "");
    setDegree("");
    setGender("");
  }

  function setSelected(rows: Map<number, PickRule>, anchor?: number) {
    if (scope === null || editRevision === null || editProfile === null) return;
    if (rows.size > selectionLimit) {
      setSelectionStatus({ scope, error: "limit" });
      return;
    }
    setSelectionStatus(null);
    setEditing({ scope, revision: editRevision, profile: editProfile, source, rows, anchor, changes: {}, quantities: {}, review: false });
  }

  async function selectResults(range?: { start: number; end: number; extend: boolean }) {
    if (scope === null || blocked || !page?.total || (!range && page.total > selectionLimit)) return;
    const controller = new AbortController();
    selectionRead.current?.abort();
    selectionRead.current = controller;
    setSelectionStatus({ scope, controller });
    const rangeQuery = range ? `&range_start=${range.start}&range_end=${range.end}` : "";
    try {
      const result = await api<{ revision: string; rows: PickRule[]; search_locale?: "tr" | null }>(`${path}&selection=true${rangeQuery}`, {
        signal: controller.signal,
      });
      if (controller.signal.aborted) return;
      if (result.revision !== editRevision || (result.search_locale ?? null) !== searchLocale) {
        setSelectionStatus({ scope, error: "changed" });
        return;
      }
      const rows = new Map(range?.extend ? draftEdit?.rows : undefined);
      for (const row of result.rows) rows.set(row.id, row);
      setSelected(rows, range?.start);
    } catch (error) {
      if (!controller.signal.aborted) setSelectionStatus({ scope, error: error instanceof Error ? error : "loadSelection" });
    } finally {
      if (controller.signal.aborted) {
        setSelectionStatus((previous) => previous?.controller === controller ? null : previous);
      }
      if (selectionRead.current === controller) selectionRead.current = null;
    }
  }

  function select(row: PickRule, shift: boolean, extend: boolean) {
    if (scope === null || blocked) return;
    if (shift && draftEdit?.anchor !== undefined) {
      void selectResults({ start: draftEdit.anchor, end: row.id, extend });
      return;
    }
    const rows = new Map(extend ? draftEdit?.rows : undefined);
    if (extend && rows.has(row.id)) rows.delete(row.id);
    else rows.set(row.id, row);
    setSelected(rows, row.id);
  }

  function openActions(row: PickRule, anchor?: Element) {
    if (scope === null || blocked) return;
    if (!draftEdit?.rows.has(row.id)) setSelected(new Map([[row.id, row]]), row.id);
    setMenu({ scope, id: row.id, anchor });
  }

  function focusEditor(field: Editor) {
    if (scope === null || !draftEdit || blocked) return;
    setEditing({ ...draftEdit, review: false });
    setFocus({ scope, field });
  }

  function editFlag(column: Flag, value: string) {
    if (!draftEdit || blocked) return;
    const next = { ...draftEdit.changes };
    if (value === "") delete next[column];
    else next[column] = value === "true";
    setEditing({ ...draftEdit, changes: next, review: false });
  }

  function confirm() {
    if (!draftEdit?.review || !changed || invalidQuantity || invalidSound || blocked) return;
    save.submit({
      action: "edit_pick_rules",
      request_id: crypto.randomUUID(),
      parameters: {
        profile: draftEdit.profile,
        expected_revision: draftEdit.revision,
        scope: draftEdit.source === "locale_shared" ? draftEdit.source : undefined,
        item_ids: [...draftEdit.rows.keys()],
        changes: Object.fromEntries(changes.map(({ column, value }) => [column, value])),
        sound,
      },
    });
    setEditing(null);
  }

  return <section className="panel stack" aria-label={t("savedRules")}>
    <form className="actions" onSubmit={(event) => {
      event.preventDefault();
      const value = draft.trim();
      if (category === null && value) changeCategory("");
      else resetView();
      setTerm(value);
    }}>
      <label>{t("query")}{" "}<input type="search" maxLength={120} value={draft}
        onChange={(event) => setDraft(event.target.value)} /></label>
      <Button type="submit">{t("search")}</Button>
      {term && <Button type="button" variant="outline" onClick={() => {
        resetView(); setTerm(""); setDraft("");
      }}>{t("clearSearch")}</Button>}
    </form>
    <div className="actions">
      <label>{t("category")}{" "}<select value={category ?? "choose"} onChange={(event) => {
        changeCategory(event.target.value === "choose" ? null : event.target.value);
      }}>
        <option value="choose">{t("chooseCategory")}</option>
        <option value="">{t("allItems")}</option>
        {category && !categoryChoice && <option value={category} disabled>{t("categoryUnavailable")}</option>}
        {facets?.categories.map(({ key, label }) => <option key={key} value={key}>{pickFacetLabel(label, locale)}</option>)}
      </select></label>
      {!!categoryChoice?.subcategories.length && <label>{t("subcategory")}{" "}<select value={subcategory} onChange={(event) => {
        resetView(); setSubcategory(event.target.value);
      }}>
        {!categoryChoice.requires_subcategory && <option value="">{t("all")}</option>}
        {categoryChoice.subcategories.map(({ key, label }) => <option key={key} value={key}>{pickFacetLabel(label, locale)}</option>)}
      </select></label>}
      {category === "wearable" && categoryChoice && <>
        <label>{t("degree")}{" "}<select value={degree} onChange={(event) => { resetView(); setDegree(event.target.value); }}>
          <option value="">{t("anyDegree")}</option>
          {degree && !facets?.degrees.includes(Number(degree)) && <option value={degree} disabled>{t("degreeGone", { number: degree })}</option>}
          {facets?.degrees.map((value) => <option key={value} value={value}>{t("degreeNumber", { number: value.toLocaleString(locale, { minimumIntegerDigits: 2 }) })}</option>)}
        </select></label>
        <label>{t("gender")}{" "}<select value={gender} onChange={(event) => { resetView(); setGender(event.target.value); }}>
          <option value="">{t("any")}</option>
          {gender && !facets?.genders.some((value) => value === gender) && <option value={gender} disabled>{t("genderGone")}</option>}
          {facets?.genders.map((value) => <option key={value} value={value}>{t(value)}</option>)}
        </select></label>
      </>}
      <label>{t("rule")}{" "}<select value={flag} onChange={(event) => { resetView(); setFlag(event.target.value); }}>
        {filterFlags.map((value) => <option key={value} value={value}>{t(value || "allRules")}</option>)}
      </select></label>
      <Button type="button" variant="outline" disabled={category === null} onClick={() => void request.refetch({ cancelRefetch: false })}>
        {t("refresh")}
      </Button>
    </div>
    {page?.status === "ready" && source === "locale_shared" && <p>
      {t("shared")}
    </p>}
    {page?.status === "ready" && source === "unconfirmed" && <p>{t("unconfirmed")}</p>}
    {!currentPage && request.error ? <p role="alert"><RequestErrorText error={request.error} /></p> : !page ? (
      <p role="status">{t("loading")}</p>
    ) : page.status === "waiting" ? <p role="status">{t("waiting")}</p>
      : page.status === "unavailable" ? <p>{t(source === "locale_shared" ? "sharedUnavailable" : "rulesUnavailable")}</p>
      : category === null ? <p>{t("chooseOrSearch")}</p>
      : <>
        {page.at !== null && <p className="muted">{t(page.fresh ? "observed" : "stale")}{" "}
          <time dateTime={new Date(page.at * 1000).toISOString()}>{new Date(page.at * 1000).toLocaleString(locale)}</time>
        </p>}
        {editRevision !== null && <div className="actions" aria-label={t("selection")} role="group">
          <span role="status">{selecting ? t("loadingSelection") : t("selected", { count: selected.length.toLocaleString(locale) })}</span>
          <Button type="button" variant="outline" disabled={blocked || page.total === 0 || page.total > selectionLimit}
            aria-keyshortcuts="Control+A Meta+A" onClick={() => void selectResults()}>{t("selectAll")}</Button>
          <Button type="button" variant="outline" disabled={blocked || pageSelection.length === 0
            || selected.length + pageSelection.length > selectionLimit} onClick={() => {
            setSelected(new Map([...selected, ...pageSelection].map((row) => [row.id, row])), draftEdit?.anchor);
          }}>
            {t("selectPage")}
          </Button>
          <Button type="button" variant="outline" disabled={blocked || !selected.length} onClick={() => {
            setEditing(null);
            setSelectionStatus(null);
          }}>{t("clearSelection")}</Button>
          {page.total > selectionLimit && <span className="muted">{t("limit", { count: selectionLimit.toLocaleString(locale) })}</span>}
        </div>}
        {status?.error && <p role="alert">{status.error instanceof Error ? <RequestErrorText error={status.error} /> : t(status.error, { count: selectionLimit.toLocaleString(locale) })}</p>}
        {page.rows.length ? <div className="table-scroll">
          <table aria-label={t("table")} onKeyDown={(event) => {
            if (scope !== null && !blocked && (event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "a") {
              event.preventDefault();
              void selectResults();
            }
          }}>
            <thead><tr>
              {editRevision !== null && <th scope="col">{t("select")}</th>}
              {sortedColumns.map((column) => <th key={column} scope="col"
                aria-sort={sort === column ? descending ? "descending" : "ascending" : undefined}>
                <button type="button" className="item-name" onClick={() => changeSort(column)}>
                  {t(column)}{sort === column && <span aria-hidden="true"> {descending ? "↓" : "↑"}</span>}
                </button>
              </th>)}
              {editRevision !== null && <th scope="col">{t("actions")}</th>}
            </tr></thead>
            <tbody>{page.rows.map((row) => {
              const checked = draftEdit?.rows.has(row.id) ?? false;
              const open = menu?.scope === scope && menu?.id === row.id;
              const maySelect = scope !== null && !blocked;
              return <tr key={row.id} tabIndex={maySelect ? -1 : undefined} data-pick-selected={checked ? "true" : undefined} onClick={(event) => {
                if (!maySelect || !(event.target instanceof Element) || event.target.closest("button,input,[role=menuitem]")) return;
                if (event.shiftKey || event.ctrlKey || event.metaKey) event.preventDefault();
                event.currentTarget.focus({ preventScroll: true });
                select(row, event.shiftKey, event.ctrlKey || event.metaKey);
              }} onContextMenu={maySelect ? (event) => {
                event.preventDefault();
                openActions(row, event.currentTarget);
              } : undefined} onKeyDown={maySelect ? (event) => {
                if (event.target === event.currentTarget && (event.key === "ContextMenu" || event.shiftKey && event.key === "F10")) {
                  event.preventDefault();
                  openActions(row, event.currentTarget);
                }
              } : undefined}>
                {editRevision !== null && <td><input type="checkbox" aria-label={t("selectItem", { name: itemLabel(row, t), id: String(row.id) })}
                  checked={checked} disabled={!maySelect} onChange={(event) => {
                    const native = event.nativeEvent;
                    select(row, "shiftKey" in native && native.shiftKey === true, true);
                  }} onKeyDown={(event) => {
                    if (event.key === " " && event.shiftKey) { event.preventDefault(); select(row, true, true); }
                  }} /></td>}
                <th scope="row" title={row.code ?? undefined}>{itemLabel(row, t)}</th>
                <td>{row.id}</td><td>{row.level?.toLocaleString(locale) ?? "—"}</td>
                {tableColumns.map((column) => <td key={column}>{cellLabel(row, column, t, locale)}</td>)}
                {editRevision !== null && <td><PickRuleActions row={row} disabled={!maySelect} open={open}
                  anchor={open ? menu?.anchor : undefined} supported={supported} soundAvailable={soundAvailable}
                  canAssignSound={!!page.sound_choices?.length} hasSound={hasSelectedSound}
                  onOpen={(next) => {
                    if (next) openActions(row);
                    else setMenu((previous) => previous?.id === row.id && previous.scope === scope ? null : previous);
                  }} onFlag={editFlag} onFocus={focusEditor} onRemoveSound={() => {
                    if (draftEdit && !blocked) setEditing({ ...draftEdit, sound: "clear", review: false });
                  }} /></td>}
              </tr>;
            })}</tbody>
          </table>
        </div> : <p>{t("noMatch")}</p>}
        {(offset > 0 || page.rows.length > 0) && <div className="actions">
          {page.rows.length > 0 && <span>{t("range", { from: (offset + 1).toLocaleString(locale), to: (offset + page.rows.length).toLocaleString(locale), total: page.total.toLocaleString(locale) })}</span>}
          <Button type="button" variant="outline" disabled={selecting || offset === 0}
            onClick={() => setOffset(Math.max(0, offset - pageSize))}>{t("previous")}</Button>
          <Button type="button" variant="outline" disabled={selecting || page.next_offset === null} onClick={() => {
            if (page.next_offset !== null) setOffset(page.next_offset);
          }}>{t("next")}</Button>
        </div>}
        {draftEdit && selected.length > 0 && <section className="stack" aria-label={t("editSelected")}>
          <h3>{t("changeSelected")}</h3>
          <div className="actions">
            {booleanColumns.map((column) => <label key={column}>{t(column)}{" "}<select
              value={draftEdit.changes[column] === undefined ? "" : String(draftEdit.changes[column])}
              disabled={blocked || !supported.has(column)}
              onChange={(event) => editFlag(column, event.target.value)}>
              <option value="">{t("keep")}</option><option value="true">{t("on")}</option><option value="false">{t("off")}</option>
            </select></label>)}
            {quantityColumns.map((column) => {
              const raw = draftEdit.quantities[column] ?? "";
              return <label key={column}>{t(column)}{" "}<input id={`${editorId}-${column}`} inputMode="numeric" placeholder={t("keep")}
                value={raw} disabled={blocked || !supported.has(column)}
                aria-invalid={raw !== "" && quantityValue(raw) === undefined}
                onChange={(event) => setEditing({
                  ...draftEdit, quantities: { ...draftEdit.quantities, [column]: event.target.value }, review: false,
                })} /></label>;
            })}
            {(soundAvailable || draftEdit.sound) && <label>{t("pickupSound")}{" "}
              <select id={`${editorId}-has_sound`} value={draftEdit.sound ?? ""} disabled={blocked}
                onChange={(event) => setEditing({ ...draftEdit, sound: event.target.value, review: false })}>
                <option value="">{t("keep")}</option>
                {invalidSound && <option value={draftEdit.sound} disabled>{t("soundGone")}</option>}
                {soundAvailable && <option value="clear" disabled={!hasSelectedSound}>{t("removeSound")}</option>}
                {soundAvailable && page.sound_choices?.map((choice) => <option key={choice.id} value={choice.id}>{choice.label}</option>)}
              </select>
            </label>}
          </div>
          {invalidQuantity && <p role="alert">{t("quantityError", { limit: quantityLimit.toLocaleString(locale) })}</p>}
          {invalidSound && <p role="alert">{t("soundError")}</p>}
          {draftEdit.review ? <>
            <p>{t(draftEdit.source === "locale_shared" ? "saveSharedUsing" : "saveTo", {
              name: character.name, server: character.server, profile: profileLabel(draftEdit.profile, locale),
            })} {t("receiptHelp")}</p>
            <PickRuleReview rows={selected} renderChanges={(row) => {
              const review = changes.filter(({ column, value }) => row[column] !== value)
                .map(({ column, value }) => t("change", { field: t(column), before: ruleLabel(row[column], t, locale), after: ruleLabel(value, t, locale) }));
              if (sound?.kind === "assign" && chosenSound) review.push(t("soundChange", { name: chosenSound.label }));
              if (sound?.kind === "clear" && row.has_sound) review.push(t("removeSound"));
              return review.join(", ") || t("noChange");
            }} />
            <div className="actions">
              <Button disabled={blocked || !changed || invalidQuantity || invalidSound} onClick={confirm}>
                {t(draftEdit.source === "locale_shared" ? "saveShared" : "confirm")}
              </Button>
              <Button variant="outline" onClick={() => setEditing({ ...draftEdit, review: false })}>{t("cancelReview")}</Button>
            </div>
          </> : <div className="actions">
            <Button disabled={blocked || !changed || invalidQuantity || invalidSound} onClick={() => setEditing({ ...draftEdit, review: true })}>
              {t("review")}
            </Button>
          </div>}
        </section>}
      </>}
    {canWrite && <ProfileSaveFeedback save={save} label={t("saveLabel")} />}
  </section>;
}

function PickRuleActions({ row, disabled, open, anchor, supported, soundAvailable, canAssignSound, hasSound,
  onOpen, onFlag, onFocus, onRemoveSound }: {
  row: PickRule;
  disabled: boolean;
  open: boolean;
  anchor?: Element;
  supported: ReadonlySet<(typeof tableColumns)[number]>;
  soundAvailable: boolean;
  canAssignSound: boolean;
  hasSound: boolean;
  onOpen: (open: boolean) => void;
  onFlag: (flag: Flag, value: string) => void;
  onFocus: (field: Editor) => void;
  onRemoveSound: () => void;
}) {
  const t = useCopy(pickFilterCopy);
  const trigger = useId();
  return <Menu.Root open={open} triggerId={trigger} onOpenChange={onOpen} modal={false}>
    <Menu.Trigger id={trigger} render={<Button size="sm" variant="outline" disabled={disabled}
      aria-label={t("actionsFor", { name: itemLabel(row, t), id: String(row.id) })} />}>{t("actions")}</Menu.Trigger>
    <Menu.Portal><Menu.Positioner className="theme-positioner" anchor={anchor} align="end" sideOffset={8}>
      <Menu.Popup className="theme-menu" aria-label={t("ruleActions")}>
        {([true, false] as const).map((value) => <Menu.SubmenuRoot key={String(value)}>
          <Menu.SubmenuTrigger className="theme-menu-item" disabled={disabled || !booleanColumns.some((flag) => supported.has(flag))}>
            {t(value ? "enable" : "disable")}<span aria-hidden="true">›</span>
          </Menu.SubmenuTrigger>
          <Menu.Portal><Menu.Positioner className="theme-positioner" side="right" align="start" sideOffset={4}>
            <Menu.Popup className="theme-menu">
              {booleanColumns.map((flag) => <Menu.Item key={flag} className="theme-menu-item"
                disabled={disabled || !supported.has(flag)} onClick={() => onFlag(flag, String(value))}>{t(flag)}</Menu.Item>)}
            </Menu.Popup>
          </Menu.Positioner></Menu.Portal>
        </Menu.SubmenuRoot>)}
        {quantityColumns.map((field) => <Menu.Item key={field} className="theme-menu-item"
          disabled={disabled || !supported.has(field)} onClick={() => onFocus(field)}>{t(field)}…</Menu.Item>)}
        <Menu.Item className="theme-menu-item" disabled={disabled || !soundAvailable || !canAssignSound}
          onClick={() => onFocus("has_sound")}>{t("setSound")}</Menu.Item>
        <Menu.Item className="theme-menu-item" disabled={disabled || !soundAvailable || !hasSound}
          onClick={onRemoveSound}>{t("removeSound")}</Menu.Item>
      </Menu.Popup>
    </Menu.Positioner></Menu.Portal>
  </Menu.Root>;
}

function PickRuleReview({ rows, renderChanges }: { rows: PickRule[]; renderChanges: (row: PickRule) => string }) {
  const t = useCopy(pickFilterCopy);
  const locale = useLocale();
  const [offset, setOffset] = useState(0);
  return <>
    <ul>{rows.slice(offset, offset + pageSize).map((row) => (
      <li key={row.id}>{itemLabel(row, t)} ({row.id}) · {renderChanges(row)}</li>
    ))}</ul>
    {rows.length > pageSize && <nav className="actions" aria-label={t("reviewItems")}>
      <span>{t("range", { from: (offset + 1).toLocaleString(locale), to: Math.min(offset + pageSize, rows.length).toLocaleString(locale), total: rows.length.toLocaleString(locale) })}</span>
      <Button variant="outline" disabled={offset === 0} onClick={() => setOffset(offset - pageSize)}>{t("previous")}</Button>
      <Button variant="outline" disabled={offset + pageSize >= rows.length} onClick={() => setOffset(offset + pageSize)}>{t("next")}</Button>
    </nav>}
  </>;
}
