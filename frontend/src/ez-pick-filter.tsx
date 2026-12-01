import { useEffect, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api, post, type Character, type PickRuleSource } from "./lib/api";
import { ProfileSaveFeedback, useProfileSave } from "./profile-settings";
import { profileLabel } from "./native-selection";
import { RequestErrorText } from "./request-error-text";

const columns = {
  pick: "Pick", pet_pick: "Pet pick", sell: "Sell", store: "Store", store_guild: "Store guild",
} as const;
type Flag = keyof typeof columns;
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
  const [draft, setDraft] = useState<Draft | null>(null);
  const [review, setReview] = useState<Preview | null>(null);
  const client = useQueryClient();
  const save = useProfileSave<Command>(id, csrf, canWrite);
  const path = `/api/characters/${encodeURIComponent(id)}/pick-rules/ez`;
  const query = useQuery({
    queryKey: ["pick-rules-ez", id, character.pick_rules_revision, character.pick_rules_source,
      character.profile, character.pick_rules_ez, character.pick_rules_edit],
    meta: { characterAccess: true },
    queryFn: () => api<Catalog>(path),
    refetchInterval: 15000,
  });
  const preview = useMutation({
    mutationFn: (value: Draft) => post<Preview>(path, csrf, value),
    onSuccess: setReview,
  });
  const data = query.data;
  const profile = data?.edit_profile;
  const revision = data?.revision;
  const source = data?.source ?? null;
  const scope = source === "locale_shared" ? source : undefined;
  const live = data?.status === "ready" && data.fresh && character.online
    && revision === character.pick_rules_revision && profile === character.profile && source === (character.pick_rules_source ?? null);
  const stale = draft !== null && (draft.expected_revision !== revision || draft.profile !== profile || draft.scope !== scope);
  const busy = save.blocked || preview.isPending;
  const ready = canWrite && Boolean(csrf) && character.pick_rules_edit === true && live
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

  return <section className="panel stack" aria-label="EZ Pick Filter">
    <h2>EZ Filter</h2>
    {query.error ? <p role="alert"><RequestErrorText error={query.error} /></p> : !data ? <p role="status">Loading item groups…</p>
      : data.status === "unavailable" ? <p>{source === "locale_shared" ? "The shared locale EZ Filter is unavailable."
        : "This publisher has no qualified EZ Filter catalog."}</p>
      : data.status === "waiting" ? <p role="status">Waiting for the current item catalog from phBot.</p> : <>
        {scope && <p>Shared locale filter. Saves affect every bot on this installation using this shared locale filter.</p>}
        {source === "unconfirmed" && <p>Personal item rules. phBot’s active filter source is unconfirmed.</p>}
        <p>For each group you select, the checked rules turn on and its other applicable rules turn off.</p>
        <div className="table-scroll ez-filter-scroll">
          <table className="ez-filter-table">
            <thead><tr><th scope="col">Item group</th><th scope="col">Items</th>
              {Object.values(columns).map((label) => <th key={label} scope="col">{label}</th>)}
            </tr></thead>
            <tbody>
              <tr><th scope="row">Every eligible group</th><td aria-hidden="true">—</td>
                {(Object.keys(columns) as Flag[]).map((flag) => {
                  const keys = editableGroups.filter((group) => group.flags.includes(flag)).map((group) => group.key);
                  const count = keys.filter((key) => draft?.groups[key]?.includes(flag)).length;
                  return <td key={flag}><input type="checkbox" aria-label={`${columns[flag]} for every group`}
                    disabled={!ready || keys.length === 0} checked={keys.length > 0 && count === keys.length}
                    ref={(input) => { if (input) input.indeterminate = count > 0 && count < keys.length; }}
                    onChange={(event) => toggle(keys, flag, event.target.checked)} /></td>;
                })}
              </tr>
              {data.groups.map((group) => <tr key={group.key}>
                <th scope="row">{group.label}</th>
                <td>{group.matched.toLocaleString()}{!group.complete && " · incomplete"}</td>
                {(Object.keys(columns) as Flag[]).map((flag) => <td key={flag}>{group.flags.includes(flag)
                  ? <input type="checkbox" aria-label={`${group.label} ${columns[flag]}`}
                    checked={draft?.groups[group.key]?.includes(flag) ?? false}
                    disabled={!ready || group.matched === 0 || !group.complete}
                    onChange={(event) => toggle([group.key], flag, event.target.checked)} />
                  : <span aria-label="Unavailable for this group">—</span>}</td>)}
              </tr>)}
            </tbody>
          </table>
        </div>
        {stale && <p role="status">The saved item rules changed. Clear this draft and review the current catalog.</p>}
        {preview.error && <p role="alert"><RequestErrorText error={preview.error} /></p>}
        {review && !stale && draft && <section className="stack" aria-label="Review EZ Filter changes">
          <h3>Review {review.changed.toLocaleString()} changed item rules</h3>
          <p>{character.name} · {profileLabel(draft.profile)}</p>
          <ul>{review.groups.map((row) => <li key={row.group}>
            <strong>{data.groups.find((group) => group.key === row.group)?.label ?? row.group}</strong>
            {" "}{row.changed.toLocaleString()} of {row.matched.toLocaleString()} items change.
            {" "}On · {row.on.map((flag) => columns[flag]).join(", ")}
            {row.off.length > 0 && ` · Off · ${row.off.map((flag) => columns[flag]).join(", ")}`}
          </li>)}</ul>
        </section>}
        {canWrite && <div className="actions">
          {review && !stale ? <Button disabled={!ready || !draft || review.changed === 0} onClick={() => {
            if (!draft || !ready || review.changed === 0) return;
            save.submit({ action: "edit_pick_rules", request_id: crypto.randomUUID(), parameters: draft });
            setDraft(null);
            setReview(null);
          }}>{scope ? "Save shared filter" : "Apply reviewed changes"}</Button> : <Button disabled={!ready || !draft} onClick={() => {
            if (draft) preview.mutate(draft);
          }}>Review changes</Button>}
          <Button variant="outline" disabled={!draft || preview.isPending} onClick={() => {
            setDraft(null);
            setReview(null);
            preview.reset();
          }}>Clear draft</Button>
        </div>}
      </>}
    {canWrite && <ProfileSaveFeedback save={save} label="EZ Filter save" />}
  </section>;
}
