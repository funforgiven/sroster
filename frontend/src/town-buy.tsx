import { useEffect, useRef, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { readableQueryData, api, type Character } from "./lib/api";
import { commerceCopy } from "./lib/commerce-copy";
import { copyFor, useCopy, useLocale, type Locale } from "./lib/locale";
import { useReportedRevision } from "./lib/reported-revision";
import { useSavedItemRules } from "./lib/saved-item-rules";
import { ProfileSaveFeedback, useProfileSave } from "./profile-settings";
import { RequestErrorText } from "./request-error-text";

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

function itemLabel(item: Item, locale: Locale) {
  return item.name ?? item.code ?? copyFor(commerceCopy, locale)("itemFallback", { id: String(item.id) });
}

function display(value: number | boolean | null, locale: Locale) {
  const t = copyFor(commerceCopy, locale);
  if (value === null) return t("unavailable");
  return typeof value === "boolean" ? t(value ? "on" : "off") : value.toLocaleString(locale);
}

function ItemEditor({ item, blocked, save, close }: {
  item: Item; blocked: boolean; save: (changes: Changes) => void; close: () => void;
}) {
  const t = useCopy(commerceCopy);
  const locale = useLocale();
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
  return <section className="stack" aria-label={t("buyEdit")}>
    <h3 ref={heading} tabIndex={-1}>{itemLabel(item, locale)} · {item.id}</h3>
    <div className="actions">
      {fields.map((field) => {
        const previous = item[field];
        const value = draft[field] ?? previous;
        return <label key={field}>{t(field)}{" "}{previous === null ? t("unavailable")
          : typeof previous === "boolean" ? (
            <input type="checkbox" checked={value === true} disabled={blocked}
              onChange={(event) => change(field, event.target.checked)} />
          ) : (
            <input type="number" min={0} max={maxCount} step={1} value={String(value)} disabled={blocked}
              onChange={(event) => change(field, event.target.value)} />
          )}</label>;
      })}
    </div>
    {invalid && <p role="alert">{t("buyLimit", { limit: maxCount.toLocaleString(locale) })}</p>}
    {review && <ul>{fields.flatMap((field) => {
      const value = changes[field];
      return value === undefined ? [] : [
        <li key={field}>{t("change", { field: t(field), before: display(item[field], locale), after: display(value, locale) })}</li>,
      ];
    })}</ul>}
    <div className="actions">
      {review ? <>
        <Button type="button" disabled={!ready} onClick={() => { if (ready) save(changes); }}>{t("confirm")}</Button>
        <Button type="button" variant="outline" onClick={() => setReview(false)}>{t("cancelReview")}</Button>
      </> : <>
        <Button type="button" disabled={!ready} onClick={() => setReview(true)}>{t("review")}</Button>
        <Button type="button" variant="outline" onClick={close}>{t("closeEditor")}</Button>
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
  const t = useCopy(commerceCopy);
  const locale = useLocale();
  const [draft, setDraft] = useState<{ itemId: number; revision: string } | null>(null);
  const client = useQueryClient();
  const save = useProfileSave<EditRequest>(id, csrf, canWrite);
  const filter = new URLSearchParams({ offset: String(offset), limit: String(pageSize) });
  if (term) filter.set("q", term);
  if (enabled) filter.set("enabled", enabled);
  const search = filter.toString();
  const updates = useSavedItemRules("town_buy", id);
  const queryKey = ["town-buy", id, character.profile, search];
  const request = useQuery({
    queryKey,
    queryFn: ({ signal }) => api<Page>(`/api/characters/${encodeURIComponent(id)}/town-buy?${search}`, { signal }),
    meta: { characterAccess: true },
    refetchInterval: updates.live ? false : 30000,
    refetchOnWindowFocus: !updates.live,
  });
  useReportedRevision(queryKey, [character.town_buy_revision, character.town_buy_edit], !updates.live, request.refetch);
  const received = readableQueryData(request);
  const page = received && updates.readable(received) ? received : undefined;
  const revision = page?.status === "ready" && page.editable && character.online && canWrite && csrf
    && page.revision === character.town_buy_revision && !request.error && updates.matches(page) && updates.editable ? page.revision : null;
  const selected = draft && draft.revision === revision ? page?.items.find((item) => item.id === draft.itemId) : undefined;

  useEffect(() => {
    if (save.status === "done") void client.invalidateQueries({ queryKey: ["town-buy", id] });
  }, [client, id, save.status]);

  return <div className="stack" aria-label={t("buyRegion")}>
    <form className="filter-bar" onSubmit={(event) => {
      event.preventDefault();
      setTerm(input.trim()); setOffset(0); setDraft(null);
    }}>
      <div className="filter-search">
        <input type="search" aria-label={t("buyFilterQuery")} placeholder={t("buyQuery")}
          maxLength={120} value={input} onChange={(event) => setInput(event.target.value)} />
      </div>
      <Button type="submit">{t("search")}</Button>
      {term && <Button type="button" variant="outline" onClick={() => {
        setTerm(""); setInput(""); setOffset(0); setDraft(null);
      }}>{t("clearInput")}</Button>}
      <label>{t("buyRule")}{" "}<select value={enabled} onChange={(event) => {
        setEnabled(event.target.value); setOffset(0); setDraft(null);
      }}><option value="">{t("allItems")}</option><option value="true">{t("filterOn")}</option><option value="false">{t("filterOff")}</option></select></label>
    </form>
    {!page && request.error ? <p role="alert"><RequestErrorText error={request.error} /></p>
      : !page ? <p role="status">{t("loadingBuy")}</p>
      : page.status === "waiting" ? <p role="status">{t("waitingBuy")}</p>
      : page.status === "unavailable" ? <section className="panel empty"><p>{t("noBuyRules")}</p></section>
      : <>
        {page.at !== null && <small className="muted">{t(page.fresh ? "observed" : "stale")}{" "}
          <time dateTime={new Date(page.at * 1000).toISOString()}>{new Date(page.at * 1000).toLocaleString(locale)}</time></small>}
        {selected && revision !== null && <section className="panel">
          <ItemEditor key={`${revision}:${selected.id}`}
            item={selected} blocked={save.blocked} close={() => setDraft(null)} save={(changes) => {
              save.submit({ action: "edit_town_buy", request_id: crypto.randomUUID(),
                parameters: { expected_revision: revision, item_id: selected.id, changes } });
              setDraft(null);
            }} />
        </section>}
        {page.items.length > 0 ? <div className="table-scroll">
          <table aria-label={t("buyItems")}>
            <thead><tr><th>{t("item")}</th><th>{t("level")}</th>
              {fields.map((field) => <th key={field} scope="col">{t(field)}</th>)}
              <th>{t("itemId")}</th>{revision !== null && <th>{t("action")}</th>}
            </tr></thead>
            <tbody>{page.items.map((item) => <tr key={item.id}>
              <th scope="row" title={item.code ?? undefined}>{itemLabel(item, locale)}</th><td>{item.level?.toLocaleString(locale) ?? "—"}</td>
              {fields.map((field) => {
                const value = item[field];
                return <td key={field}>
                  {typeof value === "boolean"
                    ? <span className="badge" data-tone={value ? "ok" : undefined}>{t(value ? "on" : "off")}</span>
                    : display(value, locale)}
                </td>;
              })}
              <td>{item.id}</td>{revision !== null && <td><Button type="button" size="sm" variant="outline"
                disabled={save.blocked || fields.every((field) => item[field] === null)}
                aria-label={t("editItem", { name: itemLabel(item, locale), id: String(item.id) })}
                onClick={() => setDraft({ itemId: item.id, revision })}>{t("edit")}</Button></td>}
            </tr>)}</tbody>
          </table>
        </div> : <section className="panel empty"><p>{t("noItems")}</p></section>}
        {(offset > 0 || page.items.length > 0) && <div className="row">
          {page.items.length > 0 && <small className="muted">{t("range", { from: (offset + 1).toLocaleString(locale), to: (offset + page.items.length).toLocaleString(locale), total: page.total.toLocaleString(locale) })}</small>}
          <div className="actions">
            <Button type="button" size="sm" variant="outline" disabled={offset === 0} onClick={() => {
              setOffset(Math.max(0, offset - pageSize)); setDraft(null);
            }}>{t("previous")}</Button>
            <Button type="button" size="sm" variant="outline" disabled={page.next_offset === null} onClick={() => {
              if (page.next_offset !== null) { setOffset(page.next_offset); setDraft(null); }
            }}>{t("next")}</Button>
          </div>
        </div>}
      </>}
    {canWrite && <ProfileSaveFeedback save={save} label={t("buySave")} />}
  </div>;
}
