import { useEffect, useRef } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useRouterState } from "@tanstack/react-router";
import { alertGroupCopy } from "./lib/alert-copy";
import { api, readableQueryData } from "./lib/api";
import { useLiveView } from "./lib/live-views";
import { useCopy, useLocale } from "./lib/locale";
import { useSession } from "./lib/session";
import { RequestErrorText } from "./request-error-text";

type Group = { id: string; name: string; muted: string[] };
type Edit = { group: string; kind: string; muted: boolean };
const path = "/api/alerts/groups";

export function GroupAlertSettings({ csrf, disabled, label, kinds, enabled }: {
  csrf: string;
  disabled: boolean;
  label: (kind: string) => string;
  kinds: string[];
  enabled: string[];
}) {
  const t = useCopy(alertGroupCopy);
  const id = useRouterState({ select: (s) => s.location.hash.replace(/^#/, "") });
  const client = useQueryClient();
  const scope = useSession(false).data?.cache_scope ?? null;
  const key = ["alert-groups", scope];
  const live = useLiveView({ topic: "alert_groups" }, key, scope !== null);
  const groups = useQuery({
    queryKey: key,
    enabled: scope !== null && !live,
    refetchInterval: scope !== null && !live ? 10000 : false,
    queryFn: ({ signal }) => api<{ groups: Group[] }>(path, { signal }),
  });
  const save = useMutation({
    mutationFn: ({ group, kind, muted }: Edit) => api<void>(`${path}/${group}/${kind}`, {
      method: "PUT",
      headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf },
      body: JSON.stringify({ muted }),
    }),
    onError: () => client.invalidateQueries({ queryKey: ["alert-settings", scope] }),
    onSettled: () => client.invalidateQueries({ queryKey: key }),
  });
  const data = readableQueryData(groups);
  const rows = data?.groups ?? [];
  const missing = id.startsWith("group-") && !!data &&
    !rows.some((group) => `group-${group.id}` === id);
  return <section className="panel alert-settings" aria-labelledby="alert-group-heading">
    <h2 id="alert-group-heading">{t("title")}</h2>
    <p>{t("help")}</p>
    {groups.isPending && <p role="status">{t("loading")}</p>}
    {missing && <p role="status">{t("unavailable")}</p>}
    {!data && groups.error && <p role="alert"><RequestErrorText error={groups.error} /></p>}
    {save.error && <p role="alert"><RequestErrorText error={save.error} /></p>}
    {data && !rows.length && !missing && <p>{t("empty")}</p>}
    {rows.map((group) => <GroupRules group={group} key={group.id} focused={`group-${group.id}` === id}
      disabled={disabled || save.isPending} label={label} kinds={kinds} enabled={enabled} save={save.mutate} />)}
  </section>;
}

function GroupRules({ group, focused, disabled, label, kinds, enabled, save }: {
  group: Group;
  focused: boolean;
  disabled: boolean;
  label: (kind: string) => string;
  kinds: string[];
  enabled: string[];
  save: (edit: Edit) => void;
}) {
  const t = useCopy(alertGroupCopy);
  const locale = useLocale();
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
    <summary ref={summary}>{group.name} <small>· {muted ? t("muted", { count: muted.toLocaleString(locale) }) : t("general")}</small></summary>
    <fieldset disabled={disabled}>
      <legend className="sr-only">{t("forGroup", { group: group.name })}</legend>
      {kinds.map((kind) => {
        const allowed = enabled.includes(kind);
        return <label key={kind}>
          <input type="checkbox" role="switch" disabled={!allowed} checked={allowed && !group.muted.includes(kind)}
            onChange={(event) => save({ group: group.id, kind, muted: !event.currentTarget.checked })} />
          <span>{label(kind)}{!allowed && <small>{t("off")}</small>}</span>
        </label>;
      })}
    </fieldset>
  </details>;
}
