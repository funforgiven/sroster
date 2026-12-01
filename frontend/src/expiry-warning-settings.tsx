import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { api, ApiError } from "./lib/api";
import { expiryWarningCopy } from "./lib/expiry-warning-copy";
import { useCopy, useLocale } from "./lib/locale";
import { useSession } from "./lib/session";

type Style = "color" | "pulsing";
type Settings = { revision: number; days: number; style: Style };
type Options = { settings: Settings; days: number[]; styles: Style[] };

const path = "/api/preferences/expiry-warnings";

export function ExpiryWarningSettings() {
  const t = useCopy(expiryWarningCopy);
  const locale = useLocale();
  const { data: session } = useSession();
  const csrf = session?.csrf_token;
  const key = ["expiry-warning-preferences", session?.cache_scope];
  const cache = useQueryClient();
  const query = useQuery({
    queryKey: key,
    queryFn: ({ signal }) => api<Options>(path, { signal }),
    enabled: !!session?.user,
  });
  const save = useMutation({
    mutationFn: (settings: Settings) => api<Options>(path, {
      method: "PUT",
      headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf ?? "" },
      body: JSON.stringify(settings),
    }),
    onSuccess: async (options) => {
      await cache.cancelQueries({ queryKey: key });
      cache.setQueryData<Options>(key, (current) =>
        current && current.settings.revision > options.settings.revision ? current : options);
    },
    onError: (error) => {
      if (error instanceof ApiError && error.status === 409) return cache.invalidateQueries({ queryKey: key });
    },
  });
  const options = query.data;
  const values = save.isPending ? save.variables : options?.settings;
  const disabled = !csrf || !!session?.user?.locked || save.isPending;
  function change(patch: Partial<Pick<Settings, "days" | "style">>) {
    if (values && !disabled) save.mutate({ ...values, ...patch });
  }

  return <section className="panel" aria-labelledby="expiry-warning-title" lang={locale}>
    <h2 id="expiry-warning-title">{t("title")}</h2>
    <p>{t("help")}</p>
    {query.isPending && <p role="status">{t("loading")}</p>}
    {query.error && <p role="alert" lang="en">{query.error.message}</p>}
    {options && values && <div className="actions">
      <label>{t("warn")}{" "}
        <select value={values.days} disabled={disabled} onChange={(event) => change({ days: Number(event.target.value) })}>
          {options.days.map((days) => <option key={days} value={days}>
            {days === 1 ? t("oneDay") : t("days", { count: days.toLocaleString(locale) })}
          </option>)}
        </select>
      </label>
      <label>{t("show")}{" "}
        <select value={values.style} disabled={disabled} onChange={(event) => change({ style: event.target.value as Style })}>
          {options.styles.map((style) => <option key={style} value={style}>{t(style)}</option>)}
        </select>
      </label>
    </div>}
    {save.error && <p role="alert" lang="en">{save.error.message}</p>}
    {save.isSuccess && <p role="status">{t("saved")}</p>}
  </section>;
}
