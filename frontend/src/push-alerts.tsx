import { useEffect, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { deliveryCopy, deliveryStateLabel, pushCopy } from "./lib/alert-delivery-copy";
import { ApiError, api, post, readableQueryData } from "./lib/api";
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
const key = ["push-alerts"];

function bytes(base64url: string) {
  const normalized = base64url.replace(/-/g, "+").replace(/_/g, "/");
  return Uint8Array.from(atob(normalized), (ch) => ch.charCodeAt(0));
}

export function PushAlerts() {
  const t = useCopy(pushCopy);
  const delivery = useCopy(deliveryCopy);
  const locale = useLocale();
  const cache = useQueryClient();
  const session = useSession();
  const csrf = session.data?.csrf_token ?? "";
  const [nameDraft, setName] = useState<string | null>(null);
  const name = nameDraft ?? t("thisBrowser");
  const [registration, setRegistration] = useState<ServiceWorkerRegistration | null>(null);
  const [busy, setBusy] = useState(false);
  const [issue, setIssue] = useState<PushIssue | null>(null);
  const ready =
    window.isSecureContext && "serviceWorker" in navigator && "PushManager" in window && "Notification" in window;
  const query = useQuery({
    queryKey: key,
    queryFn: () => api<Settings>(path),
    refetchInterval: (query) => {
      const devices = query.state.data?.devices ?? [];
      if (devices.some((d) => d.last_test?.state === "queued" || d.last_test?.state === "sending")) return 1500;
      return devices.length ? 10000 : false;
    },
  });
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
    mutationFn: (id: string) => post(`${path}/${encodeURIComponent(id)}/test`, csrf),
    onSuccess: () => cache.invalidateQueries({ queryKey: key }),
  });
  const disabled = !csrf || !!session.data?.user?.locked || busy || send.isPending;

  async function add() {
    if (!registration || !publicKey || disabled) return;
    if (Notification.permission === "denied") {
      setIssue("permissionDenied");
      return;
    }
    setIssue(null);
    setBusy(true);
    try {
      // Safari requires the subscription call directly from the button gesture.
      const subscription = await registration.pushManager.subscribe({
        userVisibleOnly: true,
        applicationServerKey: bytes(publicKey),
      });
      const data = subscription.toJSON();
      const settings = await post<Settings>(path, csrf, {
        name,
        public_key: publicKey,
        subscription: { endpoint: data.endpoint, expirationTime: data.expirationTime ?? null, keys: data.keys },
      });
      cache.setQueryData(key, settings);
    } catch (error) {
      setIssue(error instanceof ApiError ? error : "enrollFailed");
    } finally {
      setBusy(false);
    }
  }

  async function remove(device: Device) {
    setIssue(null);
    setBusy(true);
    try {
      await api(`${path}/${encodeURIComponent(device.id)}`, {
        method: "DELETE",
        headers: { "X-CSRF-Token": csrf },
      });
      await cache.invalidateQueries({ queryKey: key });
      if (device.current && registration) {
        const local = await registration.pushManager.getSubscription();
        await local?.unsubscribe();
      }
    } catch (error) {
      setIssue(error instanceof ApiError ? error : "removeFailed");
    } finally {
      setBusy(false);
    }
  }

  async function resetBrowserSubscription() {
    if (!registration) return;
    setIssue(null);
    setBusy(true);
    try {
      if (current) {
        await api(`${path}/${encodeURIComponent(current.id)}`, {
          method: "DELETE",
          headers: { "X-CSRF-Token": csrf },
        });
        await cache.invalidateQueries({ queryKey: key });
      }
      const subscription = await registration.pushManager.getSubscription();
      await subscription?.unsubscribe();
    } catch (error) {
      setIssue(error instanceof ApiError ? error : "resetFailed");
    } finally {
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
      {settings && !publicKey && <p>{t("unavailable")}</p>}
      {publicKey && !ready && <p>{t("unsupported")}</p>}
      {publicKey && ready && !current && (
        <div className="actions">
          <label>
            {t("name")}
            <input value={name} maxLength={80} onChange={(event) => setName(event.target.value)} />
          </label>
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
      {settings?.devices.map((device) => (
        <div className="row" key={device.id}>
          <div>
            <strong>{device.name}</strong>
            {device.current && ` · ${t("thisBrowser")}`}
            {device.needs_enrollment && <p>{t("reenroll")}</p>}
            {device.last_test && <p role="status">{delivery("test")} · {deliveryStateLabel(device.last_test.state, "push", locale)}</p>}
          </div>
          <div className="actions">
            <Button
              variant="outline"
              size="sm"
              disabled={disabled || !publicKey || device.needs_enrollment}
              onClick={() => send.mutate(device.id)}
            >{t("sendTest")}</Button>
            <Button variant="outline" size="sm" disabled={disabled} onClick={() => void remove(device)}>
              {t("remove")}
            </Button>
          </div>
        </div>
      ))}
    </section>
  );
}
