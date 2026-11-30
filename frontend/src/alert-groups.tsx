import { useEffect, useRef } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useRouterState } from "@tanstack/react-router";
import { api } from "./lib/api";
import { useSession } from "./lib/session";

type Group = { id: string; name: string; muted: string[] };
type Edit = { group: string; kind: string; muted: boolean };
const path = "/api/alerts/groups";

export function GroupAlertSettings({ csrf, disabled, labels, kinds, enabled }: {
  csrf: string;
  disabled: boolean;
  labels: Record<string, string>;
  kinds: string[];
  enabled: string[];
}) {
  const id = useRouterState({ select: (s) => s.location.hash.replace(/^#/, "") });
  const client = useQueryClient();
  const scope = useSession().data?.cache_scope;
  const key = ["alert-groups", scope];
  const groups = useQuery({
    queryKey: key,
    enabled: !!scope,
    queryFn: ({ signal }) => api<{ groups: Group[] }>(path, { signal }),
  });
  const save = useMutation({
    mutationFn: ({ group, kind, muted }: Edit) => api<void>(`${path}/${group}/${kind}`, {
      method: "PUT",
      headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf },
      body: JSON.stringify({ muted }),
    }),
    onError: () => client.invalidateQueries({ queryKey: ["alert-settings"] }),
    onSettled: () => client.invalidateQueries({ queryKey: key }),
  });
  const rows = groups.data?.groups ?? [];
  const missing = id.startsWith("group-") && groups.isSuccess && !groups.isFetching &&
    !rows.some((group) => `group-${group.id}` === id);
  return <section className="panel alert-settings" aria-labelledby="alert-group-heading">
    <h2 id="alert-group-heading">By group</h2>
    <p>Mute alerts for a group’s characters. Enabled switches follow your general alert rules.</p>
    {groups.isPending && <p role="status">Loading group rules…</p>}
    {missing && <p role="status">This roster group is unavailable.</p>}
    {groups.error && <p role="alert">{groups.error.message}</p>}
    {save.error && <p role="alert">{save.error.message}</p>}
    {groups.isSuccess && !rows.length && !missing && <p>Create a group on the roster to set its alerts.</p>}
    {rows.map((group) => <GroupRules group={group} key={group.id} focused={`group-${group.id}` === id}
      disabled={disabled || save.isPending} labels={labels} kinds={kinds} enabled={enabled} save={save.mutate} />)}
  </section>;
}

function GroupRules({ group, focused, disabled, labels, kinds, enabled, save }: {
  group: Group;
  focused: boolean;
  disabled: boolean;
  labels: Record<string, string>;
  kinds: string[];
  enabled: string[];
  save: (edit: Edit) => void;
}) {
  const panel = useRef<HTMLDetailsElement>(null);
  const summary = useRef<HTMLElement>(null);
  useEffect(() => {
    if (!focused || !panel.current) return;
    panel.current.open = true;
    panel.current.scrollIntoView({ block: "start" });
    summary.current?.focus({ preventScroll: true });
  }, [focused]);

  const muted = group.muted.filter((kind) => enabled.includes(kind)).length;
  return <details className="alert-group" id={`group-${group.id}`} ref={panel}>
    <summary ref={summary}>{group.name} <small>· {muted ? `${muted} muted` : "Follows general rules"}</small></summary>
    <fieldset disabled={disabled}>
      <legend className="sr-only">Alerts for {group.name}</legend>
      {kinds.map((kind) => {
        const allowed = enabled.includes(kind);
        return <label key={kind}>
          <input type="checkbox" role="switch" disabled={!allowed} checked={allowed && !group.muted.includes(kind)}
            onChange={(event) => save({ group: group.id, kind, muted: !event.currentTarget.checked })} />
          <span>{labels[kind] ?? kind}{!allowed && <small>Off in general rules</small>}</span>
        </label>;
      })}
    </fieldset>
  </details>;
}
