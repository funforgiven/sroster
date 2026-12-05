import { useEffect, useId, useRef, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { deliveryCopy, deliveryStateLabel, pushCopy } from "./lib/alert-delivery-copy";
import { ApiError, api, post, type Session, readableQueryData } from "./lib/api";
import { resetBrowserPush, withBrowserPushLock } from "./lib/browser-push";
import { useCopy, useLocale } from "./lib/locale";
import { useSession } from "./lib/session";
import { RequestErrorText } from "./request-error-text";

type Device = {
  id: string;
  name: string;
  created: number;
  expires: number | null;
  current: boolean;
  needs_enrollment: boolean;
  last_test: { state: string; created: number } | null;
};
type Settings = { public_key: string | null; devices: Device[] };
type PushIssue = ApiError | "startFailed" | "permissionDenied" | "enrollFailed" | "removeFailed" | "resetFailed";
const path = "/api/alerts/push";

function bytes(base64url: string) {
  const normalized = base64url.replace(/-/g, "+").replace(/_/g, "/");
  return Uint8Array.from(atob(normalized), (ch) => ch.charCodeAt(0));
}

export function PushAlerts() {
  const { data } = useSession();
  if (!data?.user || !data.cache_scope) return null;
  return <PushDeviceSettings key={data.cache_scope} cacheScope={data.cache_scope} session={data} />;
}

function PushDeviceSettings({ cacheScope, session }: { cacheScope: string; session: Session }) {
  const t = useCopy(pushCopy);
  const delivery = useCopy(deliveryCopy);
  const locale = useLocale();
  const cache = useQueryClient();
  const csrf = session.csrf_token ?? "";
  const key = ["push-alerts", cacheScope] as const;
  const nameId = useId();
  const [nameDraft, setName] = useState<string | null>(null);
  const name = nameDraft ?? t("thisBrowser");
  const [registration, setRegistration] = useState<ServiceWorkerRegistration | null>(null);
  const [busy, setBusy] = useState(false);
  const [issue, setIssue] = useState<PushIssue | null>(null);
  const [resetDone, setResetDone] = useState(false);
  const active = useRef(false);
  useEffect(() => {
    active.current = true;
    return () => { active.current = false; };
  }, []);
  function isCurrent() {
    const current = cache.getQueryData<Session>(["session"]);
    return active.current && current?.cache_scope === cacheScope && current.user?.locked === false;
  }
  const ready =
    window.isSecureContext && "serviceWorker" in navigator && "PushManager" in window && "Notification" in window;
  const query = useQuery({
    queryKey: key,
    queryFn: ({ signal }) => api<Settings>(path, { signal, cacheScope }),
    refetchInterval: (query) => {
      const devices = query.state.data?.devices ?? [];
      if (devices.some((d) => d.last_test?.state === "queued" || d.last_test?.state === "sending")) return 1500;
      return devices.length ? 10000 : false;
    },
  });
  const lostSession = query.error instanceof ApiError && [401, 409].includes(query.error.status);
  const settings = readableQueryData(query);
  const publicKey = settings?.public_key;
  const current = settings?.devices.find((device) => device.current);
  useEffect(() => {
    if (!ready || !publicKey) return;
    let active = true;
    navigator.serviceWorker.register("/push-worker.js").then(
      () => navigator.serviceWorker.ready,
    ).then((worker) => {
      if (active) setRegistration(worker);
    }).catch(() => {
      if (active) setIssue("startFailed");
    });
    return () => { active = false; };
  }, [ready, publicKey]);

  const send = useMutation({
    mutationFn: (id: string) => post(`${path}/${encodeURIComponent(id)}/test`, csrf, {}, { cacheScope }),
    onSuccess: () => cache.invalidateQueries({ queryKey: key }),
  });
  const disabled = !csrf || !!session.user?.locked || lostSession || busy || send.isPending;

  async function add() {
    if (!registration || !publicKey || disabled || !isCurrent()) return;
    if (Notification.permission === "denied") {
      setIssue("permissionDenied");
      return;
    }
    setIssue(null);
    setResetDone(false);
    setBusy(true);
    try {
      // Safari requires the subscription call directly from the button gesture.
      const subscription = await registration.pushManager.subscribe({
        userVisibleOnly: true,
        applicationServerKey: bytes(publicKey),
      });
      await withBrowserPushLock(async () => {
        const local = await registration.pushManager.getSubscription();
        if (!isCurrent()) return;
        if (local?.endpoint !== subscription.endpoint) {
          setIssue("enrollFailed");
          return;
        }
        const data = subscription.toJSON();
        const enrolled = await post<Settings>(path, csrf, {
          name,
          public_key: publicKey,
          subscription: { endpoint: data.endpoint, expirationTime: data.expirationTime ?? null, keys: data.keys },
        }, { cacheScope });
        if (isCurrent()) cache.setQueryData(key, enrolled);
      });
    } catch (error) {
      setIssue(error instanceof ApiError ? error : "enrollFailed");
    } finally {
      setBusy(false);
    }
  }

  async function remove(device: Device) {
    if (disabled || !isCurrent()) return;
    setIssue(null);
    setResetDone(false);
    setBusy(true);
    try {
      await withBrowserPushLock(async () => {
        if (!isCurrent()) return;
        await api(`${path}/${encodeURIComponent(device.id)}`, {
          method: "DELETE",
          headers: { "X-CSRF-Token": csrf },
          cacheScope,
        });
      });
      await cache.invalidateQueries({ queryKey: key });
    } catch (error) {
      setIssue(error instanceof ApiError ? error : "removeFailed");
    } finally {
      setBusy(false);
    }
  }

  async function resetBrowserSubscription() {
    if (!registration || disabled || !isCurrent()) return;
    setIssue(null);
    setResetDone(false);
    setBusy(true);
    try {
      const reset = await withBrowserPushLock(() => resetBrowserPush(
        registration.pushManager,
        (digest) => post(`${path}/reset`, csrf, { endpoint_digest: digest }, { cacheScope }),
        isCurrent,
      ));
      if (reset) setResetDone(true);
    } catch (error) {
      setIssue(error instanceof ApiError ? error : "resetFailed");
    } finally {
      void cache.invalidateQueries({ queryKey: key });
      setBusy(false);
    }
  }

  return (
    <section className="panel alert-settings">
      <h3>{t("title")}</h3>
      {query.isPending && <p role="status">{t("loading")}</p>}
      {!settings && query.error && (query.error instanceof ApiError ? <p role="alert"><RequestErrorText error={query.error} /></p>
        : <p role="alert">{t("requestFailed")}</p>)}
      {typeof issue === "string" ? <p role="alert">{t(issue)}</p>
        : issue && <p role="alert"><RequestErrorText error={issue} /></p>}
      {send.error && (send.error instanceof ApiError ? <p role="alert"><RequestErrorText error={send.error} /></p>
        : <p role="alert">{t("requestFailed")}</p>)}
      {resetDone && !lostSession && <p role="status">{t("resetDone")}</p>}
      {settings && !publicKey && <p>{t("unavailable")}</p>}
      {publicKey && !ready && <p>{t("unsupported")}</p>}
      {publicKey && settings?.devices.length === 0 && <p>{t("empty")}</p>}
      {publicKey && ready && !current && (
        <div className="actions">
          <label htmlFor={nameId}>{t("name")}</label>
          <input id={nameId} value={name} maxLength={80} onChange={(event) => setName(event.target.value)} />
          <Button size="sm" disabled={disabled || !registration || !name.trim()} onClick={() => void add()}>
            {t("enable")}
          </Button>
        </div>
      )}
      {registration && (!current || current.needs_enrollment) && (
        <Button variant="outline" size="sm" disabled={disabled} onClick={() => void resetBrowserSubscription()}>
          {t("reset")}
        </Button>
      )}
      {!!settings?.devices.length && (
        <ul className="divided-list">
          {settings.devices.map((device) => (
            <li className="row" key={device.id}>
              <div className="push-device-info">
                <div className="actions">
                  <strong>{device.name}</strong>
                  {device.current && <span className="badge">{t("thisBrowser")}</span>}
                </div>
                {device.needs_enrollment && <p>{t("reenroll")}</p>}
                {device.last_test && <p role="status">{delivery("test")} · {deliveryStateLabel(device.last_test.state, "push", locale)}</p>}
              </div>
              <div className="actions">
                <Button variant="outline" size="sm" disabled={disabled || !publicKey || device.needs_enrollment}
                  onClick={() => send.mutate(device.id)}>{t("sendTest")}</Button>
                <Button variant="outline" size="sm" disabled={disabled} onClick={() => void remove(device)}>
                  {t("remove")}
                </Button>
              </div>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
