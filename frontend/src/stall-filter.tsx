import { useEffect, useRef, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { readableQueryData, api, type Character } from "./lib/api";
import { useCopy, useLocale } from "./lib/locale";
import { useReportedRevision } from "./lib/reported-revision";
import { useSavedItemRules } from "./lib/saved-item-rules";
import { stallCategoryCopy, stallCopy } from "./lib/stall-copy";
import { ProfileSaveFeedback } from "./profile-settings";
import { ReviewStallRules, StallRuleActions, selectableStallRule as selectable, stallRuleFlag as flag,
  stallRuleGold as gold, stallRuleLabel as itemLabel, useStallRuleSave,
  type StallRule as Rule, type StallRuleEdit as Edit } from "./stall-rule-edit";
import { RequestErrorText } from "./request-error-text";

type Category = keyof typeof stallCategoryCopy;
const sortLabels = {
  id: "itemId", name: "name", stall_price: "stall_price", consignment_price: "consignment_price", quantity: "quantity",
} as const;
type Sort = keyof typeof sortLabels;
type Snapshot = {
  status: "unavailable" | "waiting" | "ready";
  at: number | null; fresh: boolean; editable: boolean; revision: string | null; total: number; rows: Rule[];
  categories: Category[]; previous_offset: number | null; next_offset: number | null;
  search_locale?: "tr" | null;
};
type Selection = { scope: string; rows: Map<number, Rule>; anchor?: number };

export function StallFilter({ id, character, csrf, canWrite, initialSearch = "" }: {
  id: string; character: Character; csrf: string; canWrite: boolean; initialSearch?: string;
}) {
  const t = useCopy(stallCopy);
  const categoryText = useCopy(stallCategoryCopy);
  const locale = useLocale();
  const [input, setInput] = useState(initialSearch);
  const [search, setSearch] = useState(initialSearch);
  const [category, setCategory] = useState<Category | "">("");
  const [sort, setSort] = useState<Sort>("id");
  const [descending, setDescending] = useState(false);
  const [offset, setOffset] = useState(0);
  const [selection, setSelection] = useState<Selection | null>(null);
  const [draft, setDraft] = useState<Edit | null>(null);
  const [menu, setMenu] = useState<{ id: number; anchor?: Element } | null>(null);
  const [selectionStatus, setSelectionStatus] = useState<{ scope: string; controller: AbortController; error?: Error | "changed" | "loadSelected" } | null>(null);
  const selectionRead = useRef<AbortController | null>(null);
  const save = useStallRuleSave(id, csrf, canWrite);
  const query = new URLSearchParams({ q: search, sort, descending: String(descending) });
  if (category) query.set("category", category);
  const path = `/api/characters/${encodeURIComponent(id)}/stall-rules?${query}`;
  const updates = useSavedItemRules("stall_rules", id);
  const queryKey = ["stall-rules", id, character.profile, path, offset];
  const request = useQuery({
    queryKey,
    meta: { characterAccess: true },
    queryFn: ({ signal }) => api<Snapshot>(`${path}&offset=${offset}`, { signal }),
    refetchInterval: updates.live ? false : 15000,
    refetchOnWindowFocus: !updates.live,
  });
  useReportedRevision(queryKey, [character.stall_rules_revision, character.stall_rules_edit], !updates.live, request.refetch);
  const received = readableQueryData(request);
  const page = received && updates.readable(received) ? received : undefined;
  const revision = page?.editable && page.fresh && character.online && canWrite && csrf
    && page.revision === character.stall_rules_revision && !request.error && updates.matches(page) && updates.editable ? page.revision : null;
  const searchLocale = page?.search_locale ?? null;
  const scope = revision === null ? null : JSON.stringify([revision, path, searchLocale]);
  const active = selection?.scope === scope ? selection : null;
  const edit = draft?.scope === scope ? draft : null;
  const selected = active?.rows.size ?? 0;
  const status = selectionStatus?.scope === scope ? selectionStatus : null;
  const selecting = status !== null && status.error === undefined;
  const blocked = selecting || save.blocked;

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
      const result = await api<{ revision: string; rows: Rule[]; search_locale?: "tr" | null }>(`${path}&selection=true${rangeQuery}`, {
        signal: controller.signal,
      });
      if (controller.signal.aborted) return;
      if (result.revision !== revision || (result.search_locale ?? null) !== searchLocale) {
        setSelectionStatus({ scope, controller, error: "changed" });
        return;
      }
      const rows = new Map(range?.extend ? active?.rows : undefined);
      for (const row of result.rows) rows.set(row.id, row);
      setSelection({ scope, rows, anchor: range?.start });
      setSelectionStatus(null);
    } catch (error) {
      if (!controller.signal.aborted) setSelectionStatus({ scope, controller,
        error: error instanceof Error ? error : "loadSelected" });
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

  return <section className="panel stack" aria-label={t("filterRegion")}>
    <h2>{t("filterTitle")}</h2>
    <form className="actions" onSubmit={(event) => {
      event.preventDefault();
      setSearch(input.trim());
      setOffset(0);
    }}>
      <label>{t("query")}{" "}<input type="search" maxLength={120} value={input}
        onChange={(event) => setInput(event.target.value)} /></label>
      <Button type="submit">{t("search")}</Button>
    </form>
    <div className="actions">
      <label>{t("category")}{" "}<select value={category} onChange={(event) => {
        setCategory(event.target.value as Category | "");
        setOffset(0);
      }}>
        <option value="">{t("all")}</option>
        {category && !page?.categories.includes(category) && <option value={category} disabled>{categoryText(category)}</option>}
        {page?.categories.map((value) => <option key={value} value={value}>{categoryText(value)}</option>)}
      </select></label>
      <label>{t("sort")}{" "}<select value={sort} onChange={(event) => {
        setSort(event.target.value as Sort);
        setOffset(0);
      }}>
        {Object.entries(sortLabels).map(([value, name]) => <option key={value} value={value}>{t(name)}</option>)}
      </select></label>
      <Button variant="outline" onClick={() => { setDescending(!descending); setOffset(0); }}>
        {t(descending ? "descending" : "ascending")}
      </Button>
      <Button variant="outline" disabled={request.isFetching} onClick={() => void request.refetch()}>{t("refresh")}</Button>
    </div>
    {!page && request.error ? <p role="alert"><RequestErrorText error={request.error} /></p> : !page || page.status === "waiting" ? (
      <p role="status">{t("waitingStall")}</p>
    ) : page.status === "unavailable" ? <p>{t("unavailableStall")}</p> : <>
      <p role="status">{t(page.total === 1 ? "itemOne" : "itemMany", { count: page.total.toLocaleString(locale) })}
        {!page.fresh && <> · {t("stale")}</>}
        {page.at !== null && ` · ${t("sampled", { time: new Date(page.at * 1000).toLocaleString(locale) })}`}</p>
      {revision && <div className="actions" aria-label={t("selection")}>
        <Button variant="outline" disabled={blocked || page.total === 0} aria-keyshortcuts="Control+A Meta+A"
          onClick={() => void selectResults()}>{t("selectAll")}</Button>
        <Button variant="outline" disabled={blocked || !selected} onClick={() => {
          setSelection(null);
          setSelectionStatus(null);
        }}>{t("clear")}</Button>
        <Button disabled={blocked || !selected} onClick={() => beginEdit([...(active?.rows.values() ?? [])])}>{t("edit")}</Button>
        {selecting ? <span role="status">{t("loadingSelection")}</span>
          : selected > 0 && <span role="status">{t("selected", { count: selected.toLocaleString(locale) })}</span>}
      </div>}
      {status?.error && <p role="alert">{status.error instanceof Error ? <RequestErrorText error={status.error} /> : t(status.error)}</p>}
      {page.rows.length ? <div className="table-scroll"><table onKeyDown={(event) => {
        if (revision && !blocked && (event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "a") {
          event.preventDefault();
          void selectResults();
        }
      }}>
        <thead><tr>
          {revision && <th scope="col">{t("select")}</th>}
          <th scope="col">{t("id")}</th><th scope="col">{t("item")}</th><th scope="col">{t("stall")}</th><th scope="col">{t("stall_price")}</th>
          <th scope="col">{t("consignment")}</th><th scope="col">{t("consignment_price")}</th><th scope="col">{t("quantity")}</th>
          {revision && <th scope="col">{t("actions")}</th>}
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
            {revision && <td><input type="checkbox" aria-label={t("selectItem", { name: itemLabel(row, locale), id: String(row.id) })}
              checked={checked} disabled={!maySelect} onChange={(event) => {
                const native = event.nativeEvent;
                select(row, "shiftKey" in native && native.shiftKey === true, true);
              }} onKeyDown={(event) => {
                if (event.key === " " && event.shiftKey) { event.preventDefault(); select(row, true, true); }
              }} /></td>}
            <td>{row.id}</td><th scope="row" title={row.code ?? undefined}>{itemLabel(row, locale)}</th>
            <td>{flag(row.stall, locale)}</td><td>{gold(row.stall_price, locale)}</td>
            <td>{flag(row.consignment, locale)}</td><td>{gold(row.consignment_price, locale)}</td><td>{row.quantity?.toLocaleString(locale) ?? "—"}</td>
            {revision && <td>{selectable(row) && <StallRuleActions row={row} disabled={blocked}
              open={menu?.id === row.id} anchor={menu?.id === row.id ? menu.anchor : undefined}
              onOpen={(next) => { if (next) open(); else setMenu((previous) => previous?.id === row.id ? null : previous); }}
              onChange={() => beginEdit(checked && active ? [...active.rows.values()] : [row])} />}</td>}
          </tr>;
        })}</tbody>
      </table></div> : <p>{t("emptyPage")}</p>}
      {(page.previous_offset !== null || page.next_offset !== null) && <nav className="actions" aria-label={t("pages")}>
        <Button variant="outline" disabled={selecting || page.previous_offset === null}
          onClick={() => setOffset(page.previous_offset ?? 0)}>{t("previous")}</Button>
        <Button variant="outline" disabled={selecting || page.next_offset === null}
          onClick={() => setOffset(page.next_offset ?? offset)}>{t("next")}</Button>
      </nav>}
    </>}
    {canWrite && <ProfileSaveFeedback save={save} label={t("saveLabel")} />}
    <ReviewStallRules edit={edit} character={character} blocked={blocked} update={setDraft} confirm={(changes) => {
      if (!edit || !revision || blocked) return;
      save.submitRules(revision, edit.rows, changes);
      setDraft(null);
    }} />
  </section>;
}
