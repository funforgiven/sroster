import { useEffect, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { readableQueryData, api, post, type Character, type PickRuleSource } from "./lib/api";
import { useCopy, useLocale } from "./lib/locale";
import { pickFacetLabel, pickFilterCopy } from "./lib/pick-filter-copy";
import { useReportedRevision } from "./lib/reported-revision";
import { useSavedItemRules } from "./lib/saved-item-rules";
import { ProfileSaveFeedback, useProfileSave } from "./profile-settings";
import { profileLabel } from "./native-selection";
import { RequestErrorText } from "./request-error-text";

const columns = ["pick", "pet_pick", "sell", "store", "store_guild"] as const;
type Flag = (typeof columns)[number];
type Group = { key: string; label: string; matched: number; complete: boolean; flags: Flag[] };
type Catalog = {
  status: "waiting" | "unavailable" | "ready"; fresh: boolean; revision: string | null;
  source: PickRuleSource | null;
  edit_profile: string | null; groups: Group[];
};
type Draft = { profile: string; expected_revision: string; scope?: "locale_shared"; groups: Record<string, Flag[]> };
type Preview = { changed: number; groups: { group: string; matched: number; changed: number; on: Flag[]; off: Flag[] }[] };
type Command = { action: "edit_pick_rules"; request_id: string; parameters: Draft };

export function EzPickFilter({ id, character, csrf, canWrite }: {
  id: string; character: Character; csrf: string; canWrite: boolean;
}) {
  const t = useCopy(pickFilterCopy);
  const locale = useLocale();
  const [draft, setDraft] = useState<Draft | null>(null);
  const [review, setReview] = useState<Preview | null>(null);
  const client = useQueryClient();
  const updates = useSavedItemRules("pick_rules", id);
  const save = useProfileSave<Command>(id, csrf, canWrite);
  const path = `/api/characters/${encodeURIComponent(id)}/pick-rules/ez`;
  const queryKey = ["pick-rules-ez", id, character.profile, character.pick_rules_source];
  const query = useQuery({
    queryKey,
    meta: { characterAccess: true },
    queryFn: ({ signal }) => api<Catalog>(path, { signal }),
    refetchInterval: updates.live ? false : 15000,
    refetchOnWindowFocus: !updates.live,
  });
  const preview = useMutation({
    mutationFn: (value: Draft) => post<Preview>(path, csrf, value),
    onSuccess: setReview,
  });
  useReportedRevision(queryKey, [character.pick_rules_revision, character.pick_rules_ez, character.pick_rules_edit], !updates.live, query.refetch);
  const received = readableQueryData(query);
  const data = received && updates.readable(received, true) ? received : undefined;
  const profile = data?.edit_profile;
  const revision = data?.revision;
  const source = data?.source ?? null;
  const scope = source === "locale_shared" ? source : undefined;
  const live = data?.status === "ready" && data.fresh && character.online
    && revision === character.pick_rules_revision && profile === character.profile && source === (character.pick_rules_source ?? null);
  const stale = draft !== null && (draft.expected_revision !== revision || draft.profile !== profile || draft.scope !== scope);
  const busy = save.blocked || preview.isPending;
  const ready = canWrite && Boolean(csrf) && character.pick_rules_edit === true && live && !query.error && !!data && updates.matches(data, true) && updates.editable
    && !stale && !busy && profile != null && revision != null;
  const editableGroups = data?.groups.filter((group) => group.matched > 0 && group.complete) ?? [];

  useEffect(() => {
    if (save.status === "done") {
      void client.invalidateQueries({ queryKey: ["pick-rules", id] });
      void client.invalidateQueries({ queryKey: ["pick-rules-ez", id] });
      void client.invalidateQueries({ queryKey: ["character", id] });
    }
  }, [client, id, save.status]);

  function toggle(keys: string[], flag: Flag, checked: boolean) {
    if (!ready || profile == null || revision == null) return;
    const groups = { ...draft?.groups };
    for (const key of keys) {
      const flags = new Set(groups[key] ?? []);
      if (checked) flags.add(flag);
      else flags.delete(flag);
      if (flags.size) groups[key] = [...flags];
      else delete groups[key];
    }
    setDraft(Object.keys(groups).length ? { profile, expected_revision: revision, scope, groups } : null);
    setReview(null);
    preview.reset();
  }

  return <section className="panel stack" aria-label={t("ezHeading")}>
    <h2>{t("EZ Filter")}</h2>
    {!data && query.error ? <p role="alert"><RequestErrorText error={query.error} /></p> : !data ? <p role="status">{t("loadingGroups")}</p>
      : data.status === "unavailable" ? <p>{t(source === "locale_shared" ? "noSharedEz" : "noEzCatalog")}</p>
      : data.status === "waiting" ? <p role="status">{t("waitingEz")}</p> : <>
        {scope && <p>{t("shared")}</p>}
        {source === "unconfirmed" && <p>{t("unconfirmed")}</p>}
        <p>{t("groupHelp")}</p>
        <div className="table-scroll ez-filter-scroll">
          <table className="ez-filter-table">
            <thead><tr><th scope="col">{t("group")}</th><th scope="col">{t("Items")}</th>
              {columns.map((flag) => <th key={flag} scope="col">{t(flag)}</th>)}
            </tr></thead>
            <tbody>
              <tr><th scope="row">{t("eligible")}</th><td aria-hidden="true">—</td>
                {columns.map((flag) => {
                  const keys = editableGroups.filter((group) => group.flags.includes(flag)).map((group) => group.key);
                  const count = keys.filter((key) => draft?.groups[key]?.includes(flag)).length;
                  return <td key={flag}><input type="checkbox" aria-label={t("everyGroup", { rule: t(flag) })}
                    disabled={!ready || keys.length === 0} checked={keys.length > 0 && count === keys.length}
                    ref={(input) => { if (input) input.indeterminate = count > 0 && count < keys.length; }}
                    onChange={(event) => toggle(keys, flag, event.target.checked)} /></td>;
                })}
              </tr>
              {data.groups.map((group) => <tr key={group.key}>
                <th scope="row">{pickFacetLabel(group.label, locale)}</th>
                <td>{group.matched.toLocaleString(locale)}{!group.complete && ` · ${t("incomplete")}`}</td>
                {columns.map((flag) => <td key={flag}>{group.flags.includes(flag)
                  ? <input type="checkbox" aria-label={t("groupRule", { group: pickFacetLabel(group.label, locale), rule: t(flag) })}
                    checked={draft?.groups[group.key]?.includes(flag) ?? false}
                    disabled={!ready || group.matched === 0 || !group.complete}
                    onChange={(event) => toggle([group.key], flag, event.target.checked)} />
                  : <span aria-label={t("groupUnavailable")}>—</span>}</td>)}
              </tr>)}
            </tbody>
          </table>
        </div>
        {stale && <p role="status">{t("ezStale")}</p>}
        {preview.error && <p role="alert"><RequestErrorText error={preview.error} /></p>}
        {review && !stale && draft && <section className="stack" aria-label={t("ezReview")}>
          <h3>{t("ezReviewCount", { count: review.changed.toLocaleString(locale) })}</h3>
          <p>{character.name} · {profileLabel(draft.profile, locale)}</p>
          <ul>{review.groups.map((row) => <li key={row.group}>
            <strong>{pickFacetLabel(data.groups.find((group) => group.key === row.group)?.label ?? row.group, locale)}</strong>
            {" · "}{t("ezChanges", { changed: row.changed.toLocaleString(locale), total: row.matched.toLocaleString(locale) })}
            {" · "}{t("ezOn", { rules: row.on.map((flag) => t(flag)).join(", ") || t("none") })}
            {row.off.length > 0 && <> · {t("ezOff", { rules: row.off.map((flag) => t(flag)).join(", ") })}</>}
          </li>)}</ul>
        </section>}
        {canWrite && <div className="actions">
          {review && !stale ? <Button disabled={!ready || !draft || review.changed === 0} onClick={() => {
            if (!draft || !ready || review.changed === 0) return;
            save.submit({ action: "edit_pick_rules", request_id: crypto.randomUUID(), parameters: draft });
            setDraft(null);
            setReview(null);
          }}>{t(scope ? "saveShared" : "apply")}</Button> : <Button disabled={!ready || !draft} onClick={() => {
            if (draft) preview.mutate(draft);
          }}>{t("review")}</Button>}
          <Button variant="outline" disabled={!draft || preview.isPending} onClick={() => {
            setDraft(null);
            setReview(null);
            preview.reset();
          }}>{t("clearDraft")}</Button>
        </div>}
      </>}
    {canWrite && <ProfileSaveFeedback save={save} label={t("ezSave")} />}
  </section>;
}
