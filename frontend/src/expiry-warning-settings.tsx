import { useMutation, useQueryClient } from "@tanstack/react-query";
import { api, ApiError, readableQueryData } from "./lib/api";
import { expiryWarningCopy } from "./lib/expiry-warning-copy";
import { latestExpiryWarningOptions, type ExpiryOptions, type ExpirySettings, type ExpiryStyle } from "./lib/expiry-warning-options";
import { expiryWarningsPath, useExpiryWarnings } from "./lib/expiry-warnings";
import { useCopy, useLocale } from "./lib/locale";
import { useSession } from "./lib/session";
import { RequestErrorText } from "./request-error-text";

export function ExpiryWarningSettings() {
  const t = useCopy(expiryWarningCopy);
  const locale = useLocale();
  const { data: session } = useSession();
  const csrf = session?.csrf_token;
  const cache = useQueryClient();
  const { key, query } = useExpiryWarnings(session?.cache_scope, !!session?.user);
  const save = useMutation({
    mutationFn: (settings: ExpirySettings) => api<ExpiryOptions>(expiryWarningsPath, {
      method: "PUT",
      headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf ?? "" },
      body: JSON.stringify(settings),
    }),
    onSuccess: async (options) => {
      await cache.cancelQueries({ queryKey: key });
      cache.setQueryData<ExpiryOptions>(key, (current) => latestExpiryWarningOptions(current, options));
    },
    onError: (error) => {
      if (error instanceof ApiError && error.status === 409) return cache.invalidateQueries({ queryKey: key });
    },
  });
  const options = readableQueryData(query);
  const pending = save.isPending && save.variables?.revision === options?.settings.revision ? save.variables : undefined;
  const values = pending ?? options?.settings;
  const disabled = !csrf || !!session?.user?.locked || save.isPending;
  function change(patch: Partial<Pick<ExpirySettings, "days" | "style">>) {
    if (values && !disabled) save.mutate({ ...values, ...patch });
  }

  return <section className="panel" aria-labelledby="expiry-warning-title" lang={locale}>
    <h2 id="expiry-warning-title">{t("title")}</h2>
    <p>{t("help")}</p>
    {query.isPending && <p role="status">{t("loading")}</p>}
    {!options && query.error && <p role="alert"><RequestErrorText error={query.error} /></p>}
    {options && values && <div className="actions">
      <label>{t("warn")}{" "}
        <select value={values.days} disabled={disabled} onChange={(event) => change({ days: Number(event.target.value) })}>
          {options.days.map((days) => <option key={days} value={days}>
            {days === 1 ? t("oneDay") : t("days", { count: days.toLocaleString(locale) })}
          </option>)}
        </select>
      </label>
      <label>{t("show")}{" "}
        <select value={values.style} disabled={disabled} onChange={(event) => change({ style: event.target.value as ExpiryStyle })}>
          {options.styles.map((style) => <option key={style} value={style}>{t(style)}</option>)}
        </select>
      </label>
    </div>}
    {save.error && <p role="alert"><RequestErrorText error={save.error} /></p>}
    {save.isSuccess && <p role="status">{t("saved")}</p>}
  </section>;
}
