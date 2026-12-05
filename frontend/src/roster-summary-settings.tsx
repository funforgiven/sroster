import { Fragment, useEffect, useId, useState } from "react";
import { Dialog } from "@base-ui/react/dialog";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { SlidersHorizontal } from "lucide-react";
import { Button, buttonVariants } from "./components/ui/button";
import { api, ApiError, readableQueryData, type Character } from "./lib/api";
import { useLiveView } from "./lib/live-views";
import { useCopy, useLocale } from "./lib/locale";
import { latestPreferenceRevision } from "./lib/preference-revision";
import {
  defaultMetrics, dropChoices, dropKey, dropSources, rosterSummaryCopy, summaryMetrics,
  type DropChoice, type SummaryPreferences, type TownReturns,
} from "./lib/roster-summary";
import { RequestErrorText } from "./request-error-text";
import { GroupedCharacterSelect } from "./roster-character-choices";

const path = "/api/roster/summary-preferences";
const preferenceKey = (scope: string | null) => ["roster-summary-preferences", scope] as const;

export function useSummaryPreferences(scope: string | null, csrf: string) {
  const client = useQueryClient();
  const key = preferenceKey(scope);
  const live = useLiveView({ topic: "roster_summary_preferences" }, key, !!scope);
  const query = useQuery({
    queryKey: key, queryFn: ({ signal }) => api<SummaryPreferences>(path, { cacheScope: scope, signal }),
    enabled: (query) => !!scope && (!live || query.state.data === undefined),
    staleTime: 30000,
    structuralSharing: (old, next) => latestPreferenceRevision(old as SummaryPreferences | undefined, next as SummaryPreferences),
  });
  const save = useMutation({
    mutationFn: (settings: SummaryPreferences) => api<SummaryPreferences>(path, {
      method: "PUT", cacheScope: scope, headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf },
      body: JSON.stringify(settings),
    }),
    onSuccess: (updated) => {
      client.setQueryData<SummaryPreferences>(key, (old) => latestPreferenceRevision(old, updated));
      void client.invalidateQueries({ queryKey: ["roster-town-returns", scope], exact: true });
    },
    onError: (error) => {
      if (error instanceof ApiError && error.status === 409) void query.refetch();
    },
  });
  return { data: readableQueryData(query), save, editable: !!csrf && !!scope, scope, error: query.error };
}

type Catalog = { status: "ready" | "waiting" | "unavailable"; rows: { id: number; name: string | null; code: string | null }[]; next_offset: number | null };

function DropPicker({ members, drops, selected, setSelected, scope }: {
  members: Character[]; drops: TownReturns["drops"]; selected: DropChoice[];
  setSelected: (items: DropChoice[]) => void; scope: string | null;
}) {
  const t = useCopy(rosterSummaryCopy);
  const locale = useLocale();
  const [character, setCharacter] = useState<number>();
  const [text, setText] = useState("");
  const [term, setTerm] = useState("");
  const [offset, setOffset] = useState(0);
  const source = members.find((m) => m.id === character) ?? members[0];
  useEffect(() => {
    const timer = window.setTimeout(() => { setTerm(text.trim()); setOffset(0); }, 300);
    return () => window.clearTimeout(timer);
  }, [text]);
  const canSearch = !!source && term === text.trim() && term.length > 0;
  const catalog = useQuery({
    queryKey: ["summary-item-catalog", scope, source?.id, source?.game_locale, source?.pick_rules_revision, term, offset],
    meta: { characterAccess: true },
    enabled: canSearch, staleTime: 30000,
    queryFn: ({ signal }) => api<Catalog>(`/api/characters/${source.id}/pick-rules?${new URLSearchParams({
      q: term, limit: "40", offset: String(offset),
    })}`, { signal, cacheScope: scope }),
  });
  const page = canSearch ? readableQueryData(catalog) : undefined;
  const termKey = text.trim().toLocaleLowerCase(locale);
  const local = termKey ? dropChoices(source ? [source] : [], drops, selected, []).filter((item) =>
    item.label?.toLocaleLowerCase(locale).includes(termKey) || String(item.model) === termKey) : selected;
  const matches = page && source ? page.rows.map((row) => ({
    server: source.server, locale: typeof source.game_locale === "number" ? source.game_locale : null,
    model: row.id, label: row.name ?? row.code,
  })) : [];
  const options = dropChoices([], undefined, local, matches)
    .sort((a,b) => (a.label ?? "").localeCompare(b.label ?? "", locale) || a.server.localeCompare(b.server) || a.model - b.model);
  const keys = new Set(selected.map(dropKey));
  return <>
    <label className="stack">{t("catalog")}
      <GroupedCharacterSelect characters={members} value={source?.id ?? ""}
        onChange={(event) => { setCharacter(Number(event.target.value)); setOffset(0); }} />
    </label>
    <input type="search" aria-label={t("search")} placeholder={t("search")} maxLength={120}
      value={text} onChange={(event) => setText(event.target.value)} />
    <div className="preference-options summary-drop-options">
      {options.map((item) => {
        const key = dropKey(item);
        const checked = keys.has(key);
        const model = t("item", { id: String(item.model) });
        return <label key={key} className="checkbox-option">
          <input type="checkbox" checked={checked} disabled={!checked && selected.length >= 256}
            onChange={() => setSelected(checked ? selected.filter((value) => dropKey(value) !== key) : [...selected, item])} />
          <span>{item.label ?? model}<small>{[item.server, item.label ? model : null,
            item.locale == null ? t("unknownLocale") : t("locale", { id: String(item.locale) })].filter(Boolean).join(" · ")}</small></span>
        </label>;
      })}
    </div>
    {page && page.status !== "ready" && <p role="status">{t(page.status === "waiting" ? "catalogWaiting" : "catalogUnavailable")}</p>}
    {!options.length && !termKey && <p className="muted">{t("searchToAdd")}</p>}
    {!options.length && termKey && term === text.trim() && !catalog.isFetching && !catalog.error &&
      (!page || page.status === "ready") && <p className="muted">{t("noItems")}</p>}
    {selected.length >= 256 && <p role="status">{t("maxItems", { count: (256).toLocaleString(locale) })}</p>}
    {catalog.error && canSearch && <p role="alert"><RequestErrorText error={catalog.error} /></p>}
    {offset > 0 && <Button variant="outline" size="sm" onClick={() => setOffset(Math.max(0, offset - 40))}>{t("previous")}</Button>}
    {page?.next_offset != null && <Button variant="outline" size="sm" onClick={() => setOffset(page.next_offset!)}>{t("more")}</Button>}
  </>;
}

export function SummarySettings({ controls, members, observations }: {
  controls: ReturnType<typeof useSummaryPreferences>; members: Character[]; observations?: TownReturns;
}) {
  const t = useCopy(rosterSummaryCopy);
  const groupId = useId();
  const [draft, setDraft] = useState<SummaryPreferences>();
  const { data, save } = controls;
  const stale = !!draft && data?.revision !== draft.revision;
  const followsFilter = draft?.drop_mode === "pick_filter" || draft?.drop_mode === "pick_filter_rare";
  return <Dialog.Root open={!!draft} onOpenChange={(open) => {
    if (save.isPending) return;
    save.reset();
    setDraft(open && data ? { ...data, drop_mode: data.drop_mode ?? (data.drop_items ? "selected" : "all"),
      drop_period: data.drop_period ?? "24h" } : undefined);
  }}>
    <Dialog.Trigger disabled={!data || !controls.editable} className={buttonVariants({ variant: "outline", size: "sm" })}>
      <SlidersHorizontal aria-hidden="true" />{t("configure")}
    </Dialog.Trigger>
    {draft && <Dialog.Portal>
      <Dialog.Backdrop className="pin-backdrop" />
      <Dialog.Popup className="panel pin-dialog stack roster-summary-dialog">
        <Dialog.Title>{t("configure")}</Dialog.Title>
        <fieldset disabled={stale || save.isPending}>
          <legend>{t("metrics")}</legend>
          <div className="preference-options summary-metric-options">{summaryMetrics.map((metric) => <label className="checkbox-option" key={metric}>
            <input type="checkbox" checked={draft.visible.includes(metric)} onChange={(event) => {
              const visible = event.target.checked ? [...draft.visible, metric] : draft.visible.filter((key) => key !== metric);
              setDraft({ ...draft, visible: summaryMetrics.filter((key) => visible.includes(key)) });
            }} />{t(metric)}
          </label>)}</div>
        </fieldset>
        <fieldset className="stack" disabled={stale || save.isPending}>
          <legend>{t("counted")}</legend>
          <div className="preference-options">
            {dropSources.map(([mode, label]) => <Fragment key={mode}>
              <label className="checkbox-option">
                <input type="radio" name={groupId} value={mode}
                  checked={mode === "pick_filter" ? followsFilter : draft.drop_mode === mode}
                  onChange={() => setDraft({ ...draft, drop_mode: mode === "pick_filter" ? "pick_filter_rare" : mode })} />{t(label)}
              </label>
              {mode === "pick_filter" && followsFilter && <div className="preference-options pickup-filter-details">
                <label className="checkbox-option"><input type="checkbox" checked={draft.drop_mode === "pick_filter_rare"}
                  aria-describedby={groupId + "-filter-help"}
                  onChange={(event) => setDraft({ ...draft, drop_mode: event.target.checked ? "pick_filter_rare" : "pick_filter" })} />
                  {t("filterRareOnly")}</label>
                <p className="muted" id={groupId + "-filter-help"}>{t("filterHelp")}</p>
              </div>}
            </Fragment>)}
          </div>
          {draft.drop_mode === "selected" && <DropPicker members={members} drops={observations?.drops} selected={draft.drop_items ?? []}
            setSelected={(items) => setDraft({ ...draft, drop_items: items })} scope={controls.scope} />}
        </fieldset>
        <fieldset className="stack" disabled={stale || save.isPending}>
          <legend>{t("period")}</legend>
          <div className="preference-options">
            {(["run", "24h"] as const).map((period) => <label className="checkbox-option" key={period}>
              <input type="radio" name={groupId + "-period"} value={period} checked={draft.drop_period === period}
                onChange={() => setDraft({ ...draft, drop_period: period })} />{t(period === "run" ? "run" : "last24h")}
            </label>)}
          </div>
          {draft.drop_period === "run" && <p className="muted">{t("runHelp")}</p>}
        </fieldset>
        {stale && <p role="alert">{t("changed")}</p>}
        {save.error && <p role="alert"><RequestErrorText error={save.error} /></p>}
        <div className="actions">
          <Button disabled={stale || save.isPending} onClick={() => save.mutate(draft, {
            onSuccess: () => setDraft(undefined),
          })}>{t("save")}</Button>
          <Button variant="outline" disabled={stale || save.isPending}
            onClick={() => setDraft({ ...draft, visible: [...defaultMetrics], drop_mode: "rare", drop_period: "run", drop_items: null })}>{t("reset")}</Button>
          <Dialog.Close render={<Button variant="ghost" disabled={save.isPending} />}>{t("cancel")}</Dialog.Close>
        </div>
      </Dialog.Popup>
    </Dialog.Portal>}
  </Dialog.Root>;
}
