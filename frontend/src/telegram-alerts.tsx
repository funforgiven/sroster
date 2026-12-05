import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button, buttonVariants } from "./components/ui/button";
import { api, post, readableQueryData } from "./lib/api";
import { alertKindLabel } from "./lib/alert-copy";
import { deliveryCopy, deliveryStateLabel, telegramCopy } from "./lib/alert-delivery-copy";
import { useCopy, useLocale } from "./lib/locale";
import { useSession } from "./lib/session";
import { RequestErrorText } from "./request-error-text";

const path = "/api/alerts/telegram";
type Receipt = { state: string };
type Settings = {
  available: boolean;
  revision: number;
  connected: boolean;
  current: boolean;
  pending_until: number | null;
  kinds: string[];
  available_kinds: string[];
  last_test: Receipt | null;
  last_delivery: Receipt | null;
};
type Link = { url: string; expires_at: number };

export function TelegramAlerts({ csrf, activeKinds }: { csrf: string; activeKinds: Set<string> }) {
  const viewer = useSession().data;
  return viewer?.user && viewer.cache_scope
    ? <TelegramPanel key={viewer.cache_scope} scope={viewer.cache_scope} csrf={csrf} locked={viewer.user.locked} activeKinds={activeKinds} />
    : null;
}

function TelegramPanel({ scope, csrf, locked, activeKinds }: {
  scope: string; csrf: string; locked: boolean; activeKinds: Set<string>;
}) {
  const t = useCopy(telegramCopy);
  const delivery = useCopy(deliveryCopy);
  const locale = useLocale();
  const cache = useQueryClient();
  const key = ["telegram-alerts", scope];
  const [link, setLink] = useState<Link | null>(null);
  const settings = useQuery({
    queryKey: key,
    queryFn: ({ signal }) => api<Settings>(path, { signal }),
    refetchInterval: ({ state }) => {
      const data = state.data;
      return data && (data.pending_until || [data.last_test, data.last_delivery]
        .some((receipt) => receipt?.state === "queued" || receipt?.state === "sending")) ? 2500 : false;
    },
  });
  const refresh = () => cache.invalidateQueries({ queryKey: key });
  const connect = useMutation({
    mutationFn: async (tab: Window | null) => {
      try {
        const next = await post<Link>(`${path}/link`, csrf);
        if (tab && !tab.closed) tab.location.replace(next.url);
        setLink(next);
        return next.expires_at;
      } catch (error) {
        tab?.close();
        throw error;
      }
    },
    onSuccess: (expiresAt) => {
      cache.setQueryData<Settings>(key, (current) => current && { ...current, pending_until: expiresAt });
      void refresh();
    },
    onError: refresh,
  });
  const save = useMutation({
    mutationFn: (data: { revision: number; kinds: string[] }) => api<Settings>(path, {
      method: "PUT", headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf }, body: JSON.stringify(data),
    }),
    onSuccess: (data) => cache.setQueryData(key, data),
    onError: refresh,
  });
  const disconnect = useMutation({
    mutationFn: (revision: number) => api(`${path}?revision=${revision}`, { method: "DELETE", headers: { "X-CSRF-Token": csrf } }),
    onSuccess: () => { setLink(null); void refresh(); },
    onError: refresh,
  });
  const test = useMutation({
    mutationFn: () => post<Settings>(`${path}/test`, csrf),
    onSuccess: (data) => cache.setQueryData(key, data),
  });
  const prefs = readableQueryData(settings);
  const pending = prefs?.pending_until != null;
  const visibleLink = link && prefs?.pending_until === link.expires_at ? link : null;
  const busy = locked || !csrf || [connect, disconnect, save, test].some((operation) => operation.isPending);
  const rules = prefs?.available_kinds.filter((kind) => activeKinds.has(kind) || prefs.kinds.includes(kind)) ?? [];
  const error = connect.error ?? save.error ?? disconnect.error ?? test.error ?? (!prefs ? settings.error : null);

  function start() {
    const tab = window.open("about:blank", "_blank");
    if (tab) tab.opener = null;
    connect.mutate(tab);
  }

  return <section className="panel stack" aria-label="Telegram">
    <h3>Telegram</h3>
    {settings.isPending && <p role="status">{t("loading")}</p>}
    {error && <p role="alert"><RequestErrorText error={error} /></p>}
    {prefs && <>
      {!prefs.available && <p>{t("unavailable")}</p>}
      {prefs.current && <p role="status">{t("connected")}</p>}
      {prefs.connected && !prefs.current && prefs.available && <p>{t("reconnect")}</p>}
      {pending && <p role="status">{t("waiting")}</p>}
      <div className="actions">
        {prefs.available && !prefs.current && <Button size="sm" variant="outline" disabled={busy} onClick={start}>
          {t(pending ? "newLink" : "connect")}
        </Button>}
        {visibleLink && !locked && <a className={buttonVariants({ variant: "outline", size: "sm" })}
          href={visibleLink.url} target="_blank" rel="noreferrer">{t("open")}</a>}
        {prefs.current && <Button size="sm" variant="outline" disabled={busy} onClick={() => test.mutate()}>{t("sendTest")}</Button>}
        {(prefs.connected || pending) && <Button size="sm" variant="outline" disabled={busy}
          onClick={() => disconnect.mutate(prefs.revision)}>{t(prefs.connected ? "disconnect" : "cancelLink")}</Button>}
      </div>
      {prefs.current && <fieldset className="stack" disabled={busy}>
        <legend>{t("rules")}</legend>
        <p>{t("rulesHelp")}</p>
        <div className="alert-category-grid">
          {rules.map((kind) => <label className="checkbox-option" key={kind}>
            <input type="checkbox" checked={prefs.kinds.includes(kind)} onChange={(event) => {
              const kinds = event.target.checked ? [...prefs.kinds, kind] : prefs.kinds.filter((selected) => selected !== kind);
              save.mutate({ revision: prefs.revision, kinds });
            }} />
            {alertKindLabel(kind, locale)}{!activeKinds.has(kind) && ` (${t("ruleOff")})`}
          </label>)}
        </div>
      </fieldset>}
      {prefs.last_test && <p role="status">{delivery("test")} · {deliveryStateLabel(prefs.last_test.state, "telegram", locale)}</p>}
      {prefs.last_delivery && <p>{delivery("latest")} · {deliveryStateLabel(prefs.last_delivery.state, "telegram", locale)}</p>}
    </>}
  </section>;
}
