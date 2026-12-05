import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { quietHoursCopy } from "./lib/alert-copy";
import { ApiError, api, readableQueryData, rejectsCachedData } from "./lib/api";
import { useLiveView } from "./lib/live-views";
import { useCopy } from "./lib/locale";
import { useSession } from "./lib/session";
import { RequestErrorText } from "./request-error-text";

const path = "/api/alerts/quiet-hours";

type Settings = {
  revision: number;
  enabled: boolean;
  timezone: string;
  starts: number;
  ends: number;
  exceptions: string[];
};
type Options = {
  settings: Settings;
  available_exceptions: string[];
  quiet_now: boolean;
};
type Draft = Omit<Settings, "starts" | "ends"> & { starts: string; ends: string };

function clock(minutes: number) {
  const part = (n: number) => String(n).padStart(2, "0");
  return `${part(Math.floor(minutes / 60))}:${part(minutes % 60)}`;
}

function minutes(clock: string) {
  const [hour, minute] = clock.split(":").map(Number);
  return hour * 60 + minute;
}

export function QuietHours({ label }: { label: (kind: string) => string }) {
  const t = useCopy(quietHoursCopy);
  const session = useSession();
  const csrf = session.data?.csrf_token ?? "";
  const scope = session.data?.cache_scope ?? null;
  const queryKey = ["quiet-hours", scope];
  const live = useLiveView({ topic: "alert_quiet_hours" }, queryKey, scope !== null);
  const client = useQueryClient();
  const [draft, setDraft] = useState<Draft | null>(null);
  const query = useQuery({
    queryKey,
    queryFn: ({ signal }) => api<Options>(path, { signal }),
    enabled: scope !== null && !live,
    refetchInterval: scope !== null && !live ? 30000 : false,
  });
  const save = useMutation({
    mutationFn: async (edit: Draft) =>
      api<Options>(path, {
        method: "PUT",
        headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf },
        body: JSON.stringify({
          ...edit,
          starts: minutes(edit.starts),
          ends: minutes(edit.ends),
        }),
      }),
    onSuccess: (data) => {
      if (!live) client.setQueryData<Options>(queryKey, (current) =>
        current && current.settings.revision > data.settings.revision ? current : data);
      setDraft(null);
    },
    onError: (error) => {
      if (!live && error instanceof ApiError && error.status === 409) void query.refetch();
    },
  });
  const saved = readableQueryData(query);
  const options = !rejectsCachedData(query.error) && save.data && save.data.settings.revision > (saved?.settings.revision ?? -1)
    ? save.data : saved;
  const settings = options?.settings;
  const current =
    draft ??
    (settings && {
      ...settings,
      starts: clock(settings.starts),
      ends: clock(settings.ends),
      timezone:
        settings.revision === 0
          ? Intl.DateTimeFormat().resolvedOptions().timeZone
          : settings.timezone,
    });
  const disabled = !csrf || !!session.data?.user?.locked || save.isPending;
  const conflict = save.error instanceof ApiError && save.error.status === 409;
  const stale = conflict || (draft !== null && settings !== undefined && draft.revision !== settings.revision);
  function edit(changes: Partial<Draft>) {
    if (!current) return;
    if (save.error && !conflict) save.reset();
    setDraft({ ...current, ...changes });
  }
  return (
    <section className="panel alert-settings">
      <h2>{t("title")}</h2>
      <p>{t("help")}</p>
      {options?.quiet_now && <p role="status">{t("active")}</p>}
      {query.isPending && !options && <p role="status">{t("loading")}</p>}
      {!options && query.error && <p role="alert"><RequestErrorText error={query.error} /></p>}
      {current && (
        <form
          className="stack"
          onSubmit={(event) => {
            event.preventDefault();
            if (draft && !disabled && !stale && draft.starts && draft.ends) save.mutate(draft);
          }}
        >
          <label className="checkbox-option">
            <input
              type="checkbox"
              checked={current.enabled}
              disabled={disabled}
              onChange={(event) => edit({ enabled: event.target.checked })}
            />
            {t("enable")}
          </label>
          <fieldset className="quiet-window-fields" disabled={disabled || !current.enabled}>
            <legend>{t("window")}</legend>
            <label>
              {t("start")}
              <input type="time" value={current.starts} required
                onChange={(event) => edit({ starts: event.target.value })} />
            </label>
            <label>
              {t("end")}
              <input type="time" value={current.ends} required
                onChange={(event) => edit({ ends: event.target.value })} />
            </label>
            <label>
              {t("timezone")}
              <input value={current.timezone} placeholder="Europe/Istanbul" required
                onChange={(event) => edit({ timezone: event.target.value })} />
            </label>
          </fieldset>
          <fieldset disabled={disabled || !current.enabled}>
            <legend>{t("exceptions")}</legend>
            {options?.available_exceptions.map((kind) => (
              <label className="checkbox-option" key={kind}>
                <input
                  type="checkbox"
                  checked={current.exceptions.includes(kind)}
                  onChange={(event) => edit({
                    exceptions: event.target.checked
                      ? [...current.exceptions, kind]
                      : current.exceptions.filter((exception) => exception !== kind),
                  })}
                />
                {label(kind)}
              </label>
            ))}
          </fieldset>
          {stale && <p role="status">{t("staleDraft")}</p>}
          <div className="actions">
            <Button type="submit" disabled={disabled || !draft || stale}>{t("save")}</Button>
            {draft && (
              <Button type="button" variant="outline" disabled={disabled} onClick={() => {
                setDraft(null);
                save.reset();
                void query.refetch();
              }}>{t("discard")}</Button>
            )}
          </div>
        </form>
      )}
      {save.error && !conflict && <p role="alert"><RequestErrorText error={save.error} /></p>}
      {save.isSuccess && !draft && <p role="status">{t("saved")}</p>}
    </section>
  );
}
