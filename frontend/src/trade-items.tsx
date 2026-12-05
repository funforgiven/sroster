import { useEffect, useId, useState, type FormEvent } from "react";
import { Dialog } from "@base-ui/react/dialog";
import { Menu } from "@base-ui/react/menu";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { readableQueryData, api, type Character } from "./lib/api";
import { commerceCopy } from "./lib/commerce-copy";
import { copyFor, useCopy, useLocale, type Locale } from "./lib/locale";
import { useReportedRevision } from "./lib/reported-revision";
import { useSavedItemRules } from "./lib/saved-item-rules";
import { ProfileSaveFeedback, useProfileSave } from "./profile-settings";
import { RequestErrorText } from "./request-error-text";

type Item = { id: number; name: string | null; code: string | null; enabled: boolean | null; quantity: number | null };
type Snapshot = { status: "unavailable" | "waiting" | "ready"; revision: string | null; at: number | null;
  items: Item[] | null; editable: boolean; fresh: boolean };
type Changes = { enabled?: boolean; quantity?: number };
type Command = { action: "edit_trade_items"; request_id: string;
  parameters: { expected_revision: string; item_ids: number[]; changes: Changes } };
type Edit = { revision: string; rows: Item[]; buy: "" | "yes" | "no"; quantity: string };

const columns = ["name", "enabled", "quantity", "id"] as const;
type Sort = (typeof columns)[number];
const quantityMax = 2147483647;
const label = (item: Item, locale: Locale) => item.name ?? item.code ?? copyFor(commerceCopy, locale)("itemFallback", { id: String(item.id) });
const buyLabel = (value: boolean | null, locale: Locale) => value === null ? "—" : copyFor(commerceCopy, locale)(value ? "yes" : "no");
const canSelect = (item: Item) => item.code !== null && (item.enabled !== null || item.quantity !== null);

export function TradeItems({ id, character, canWrite, csrf }: {
  id: string; character: Character; canWrite: boolean; csrf: string;
}) {
  const t = useCopy(commerceCopy);
  const locale = useLocale();
  const [input, setInput] = useState("");
  const [search, setSearch] = useState("");
  const [sort, setSort] = useState<Sort>("id");
  const [descending, setDescending] = useState(false);
  const [selection, setSelection] = useState<{ revision: string; ids: Set<number>; anchor?: number } | null>(null);
  const [actionMenu, setActionMenu] = useState<{ id: number; anchor?: Element } | null>(null);
  const [draft, setDraft] = useState<Edit | null>(null);
  const client = useQueryClient();
  const save = useProfileSave<Command>(id, csrf, canWrite);
  const updates = useSavedItemRules("trade_items", id);
  const queryKey = ["trade-items", id, character.profile, search, sort, descending];
  const result = useQuery({
    queryKey,
    queryFn: ({ signal }) => api<Snapshot>(`/api/characters/${encodeURIComponent(id)}/trade-items?${new URLSearchParams({
      q: search, sort, descending: String(descending),
    })}`, { signal }),
    meta: { characterAccess: true },
    refetchInterval: updates.live ? false : 10000,
    refetchOnWindowFocus: !updates.live,
  });
  useReportedRevision(queryKey, [character.trade_items_revision, character.trade_items_edit], !updates.live, result.refetch);
  const received = readableQueryData(result);
  const page = received && updates.readable(received) ? received : undefined;
  const revision = page?.editable && page.fresh && character.online && canWrite && csrf
    && page.revision === character.trade_items_revision && !result.error && updates.matches(page) && updates.editable ? page.revision : null;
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
    <h2>{t("tradeItems")}</h2>
    <form className="actions" onSubmit={applySearch}>
      <label>{t("searchItems")} <input value={input} maxLength={255} placeholder={t("itemQuery")}
        onChange={(event) => setInput(event.target.value)} /></label>
      <Button type="submit">{t("search")}</Button>
      <Button type="button" variant="outline" disabled={!input && !search} onClick={() => {
        setInput(""); setSearch(""); setSelection(null); setActionMenu(null);
      }}>{t("clearSearch")}</Button>
      <Button type="button" variant="outline" disabled={result.isFetching} onClick={() => void result.refetch()}>{t("refresh")}</Button>
    </form>
    {!page && result.error ? <p role="alert"><RequestErrorText error={result.error} /></p>
      : !page ? <p role="status">{t("loadingTrade")}</p>
      : page.status === "waiting" ? <p>{t("waitingTrade")}</p>
      : page.status === "unavailable" ? <p>{t("noTradeSource")}</p>
      : <>
        <p className="muted">{t(items.length === 1 ? "itemOne" : "itemMany", { count: items.length.toLocaleString(locale) })}
          {!page.fresh && ` · ${t("stale")}`}</p>
        {revision && <div className="actions" aria-label={t("tradeSelection")}>
          <Button variant="outline" disabled={save.blocked || !eligible.length} onClick={selectAll}
            aria-keyshortcuts="Control+A Meta+A">{t("selectAll")}</Button>
          <Button variant="outline" disabled={!selected.length || save.blocked} onClick={() => setSelection(null)}>{t("clear")}</Button>
          <Button disabled={!selected.length || save.blocked} onClick={() => beginEdit(selected)}>{t("changeRules")}</Button>
          {selected.length > 0 && <span role="status">{t("selected", { count: selected.length.toLocaleString(locale) })}</span>}
        </div>}
        {items.length ? <div className="table-scroll"><table onKeyDown={(event) => {
          if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "a" && revision && !save.blocked) {
            event.preventDefault();
            selectAll();
          }
        }}>
          <thead><tr>{revision && <th scope="col">{t("select")}</th>}
            {columns.map((field) => <th scope="col" key={field}
              aria-sort={sort === field ? descending ? "descending" : "ascending" : undefined}>
              <button type="button" className="item-name" onClick={() => {
                setDescending(sort === field && !descending); setSort(field); setActionMenu(null);
              }}>{t(field)}</button>
            </th>)}{revision && <th scope="col">{t("actions")}</th>}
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
              {revision && <td><input type="checkbox" aria-label={t("selectItem", { name: label(item, locale), id: String(item.id) })}
                checked={checked} disabled={save.blocked || !canSelect(item)} onChange={(event) => {
                  const native = event.nativeEvent;
                  select(item, "shiftKey" in native && native.shiftKey === true, true);
                }} onKeyDown={(event) => {
                  if (event.key === " " && event.shiftKey) { event.preventDefault(); select(item, true, true); }
                }} /></td>}
              <th scope="row" title={item.code ?? undefined}>{label(item, locale)}</th><td>{buyLabel(item.enabled, locale)}</td>
              <td>{item.quantity?.toLocaleString(locale) ?? "—"}</td><td>{item.id}</td>
              {revision && <td>{canSelect(item) && <ItemActions item={item} open={menu !== null} anchor={menu?.anchor}
                onOpen={(open) => { if (open) openMenu(item); else setActionMenu((current) => current?.id === item.id ? null : current); }}
                blocked={save.blocked} targets={targets} run={(buy) => beginEdit(targets, buy)} />}</td>}
            </tr>;
          })}</tbody>
        </table></div> : <p>{t(search ? "noTradeMatch" : "noSavedTrade")}</p>}
      </>}
    {canWrite && <ProfileSaveFeedback save={save} label={t("tradeSave")} />}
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
  const t = useCopy(commerceCopy);
  const locale = useLocale();
  const trigger = useId();
  const hasFlags = targets.every((row) => row.enabled !== null);
  return <Menu.Root open={open} triggerId={trigger} onOpenChange={onOpen} modal={false}>
    <Menu.Trigger id={trigger} render={<Button size="sm" variant="outline" aria-label={t("actionsFor", { name: label(item, locale), id: String(item.id) })} />}>{t("actions")}</Menu.Trigger>
    <Menu.Portal><Menu.Positioner className="theme-positioner" anchor={anchor} align="end" sideOffset={8}>
      <Menu.Popup className="theme-menu" aria-label={t("tradeOptions", { name: label(item, locale) })}>
        <Menu.Item className="theme-menu-item" disabled={blocked} onClick={() => run("")}>{t("changeRules")}</Menu.Item>
        <Menu.Item className="theme-menu-item" disabled={blocked || !hasFlags || targets.every((row) => row.enabled === true)}
          onClick={() => run("yes")}>{t("enableBuy")}</Menu.Item>
        <Menu.Item className="theme-menu-item" disabled={blocked || !hasFlags || targets.every((row) => row.enabled === false)}
          onClick={() => run("no")}>{t("disableBuy")}</Menu.Item>
      </Menu.Popup>
    </Menu.Positioner></Menu.Portal>
  </Menu.Root>;
}

function ReviewTradeItems({ edit, character, blocked, update, confirm }: {
  edit: Edit | null; character: Character; blocked: boolean; update: (edit: Edit | null) => void; confirm: (changes: Changes) => void;
}) {
  const t = useCopy(commerceCopy);
  const locale = useLocale();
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
        <Dialog.Title>{t("tradeReview")}</Dialog.Title>
        {edit && <>
          <Dialog.Description>{t("tradeReviewTarget", { name: character.name, server: character.server })}</Dialog.Description>
          <div className="actions">
            <label>{t("enabled")} <select value={edit.buy} disabled={!hasFlags || blocked}
              onChange={(event) => update({ ...edit, buy: event.target.value as Edit["buy"] })}>
              <option value="">{t("keep")}</option><option value="yes">{t("yes")}</option><option value="no">{t("no")}</option>
            </select></label>
            <label>{t("quantity")} <input type="number" min={0} max={quantityMax} step={1} placeholder={t("keep")}
              value={edit.quantity} disabled={!hasQuantities || blocked}
              onChange={(event) => update({ ...edit, quantity: event.target.value })} /></label>
          </div>
          <ul className="trade-item-review-rows">{edit.rows.map((item) => <li key={item.id}>{label(item, locale)} ({item.id})
            {enabled !== undefined && ` · ${t("change", { field: t("enabled"), before: buyLabel(item.enabled, locale), after: buyLabel(enabled, locale) })}`}
            {quantity !== undefined && validQuantity && ` · ${t("change", { field: t("quantity"), before: item.quantity?.toLocaleString(locale) ?? "—", after: quantity.toLocaleString(locale) })}`}
          </li>)}</ul>
          <div className="actions">
            <Button disabled={blocked || !differs || !validQuantity || (enabled !== undefined && !hasFlags)}
              onClick={() => confirm({ enabled, quantity })}>{t("confirm")}</Button>
            <Dialog.Close render={<Button variant="outline" />}>{t("cancel")}</Dialog.Close>
          </div>
        </>}
      </Dialog.Popup>
    </Dialog.Portal>
  </Dialog.Root>;
}
