import { useEffect, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api, post } from "./lib/api";
import { useSession } from "./lib/session";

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
const path = "/api/alerts/push";
const key = ["push-alerts"];
const status: Record<string, string> = {
  queued: "Queued",
  sending: "Sending",
  sent: "Accepted by the push service",
  muted: "Muted",
  expired: "Expired",
  cancelled: "Cancelled",
  failed: "Delivery failed",
  unconfirmed: "Delivery unconfirmed",
};

function bytes(base64url: string) {
  const normalized = base64url.replace(/-/g, "+").replace(/_/g, "/");
  return Uint8Array.from(atob(normalized), (ch) => ch.charCodeAt(0));
}

export function PushAlerts() {
  const cache = useQueryClient();
  const session = useSession();
  const csrf = session.data?.csrf_token ?? "";
  const [name, setName] = useState("This browser");
  const [registration, setRegistration] = useState<ServiceWorkerRegistration | null>(null);
  const [busy, setBusy] = useState(false);
  const [issue, setIssue] = useState("");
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
  const publicKey = query.data?.public_key;
  const current = query.data?.devices.find((device) => device.current);
  useEffect(() => {
    if (!ready || !publicKey) return;
    let active = true;
    navigator.serviceWorker.register("/push-worker.js").then(
      () => navigator.serviceWorker.ready,
    ).then((worker) => {
      if (active) setRegistration(worker);
    }).catch(() => {
      if (active) setIssue("This browser could not start push notifications.");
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
      setIssue("Allow notifications for Sroster in the browser settings.");
      return;
    }
    setIssue("");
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
      setIssue((error as Error).message || "This device could not be enrolled.");
    } finally {
      setBusy(false);
    }
  }

  async function remove(device: Device) {
    setIssue("");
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
      setIssue((error as Error).message);
    } finally {
      setBusy(false);
    }
  }

  async function resetBrowserSubscription() {
    if (!registration) return;
    setIssue("");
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
    } catch {
      setIssue("This browser could not reset its push subscription.");
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="panel alert-settings">
      <h2>Device push</h2>
      {query.isPending && <p role="status">Loading push devices…</p>}
      {query.error && <p role="alert">{query.error.message}</p>}
      {issue && <p role="alert">{issue}</p>}
      {send.error && <p role="alert">{send.error.message}</p>}
      {query.data && !publicKey && <p>Device push is unavailable on this deployment.</p>}
      {publicKey && !ready && <p>Use a supported browser or open Sroster from your phone’s Home Screen.</p>}
      {publicKey && ready && !current && (
        <div className="actions">
          <label>
            Device name
            <input value={name} maxLength={80} onChange={(event) => setName(event.target.value)} />
          </label>
          <Button disabled={disabled || !registration || !name.trim()} onClick={() => void add()}>
            Enable push on this device
          </Button>
        </div>
      )}
      {registration && (!current || current.needs_enrollment) && (
        <Button variant="outline" disabled={disabled} onClick={() => void resetBrowserSubscription()}>
          Reset this browser’s push subscription
        </Button>
      )}
      {query.data?.devices.map((device) => (
        <div className="row" key={device.id}>
          <div>
            <strong>{device.name}</strong>
            {device.current && " · This browser"}
            {device.needs_enrollment && <p>Enroll this device again.</p>}
            {device.last_test && <p role="status">Test alert · {status[device.last_test.state]}</p>}
          </div>
          <div className="actions">
            <Button
              variant="outline"
              disabled={disabled || !publicKey || device.needs_enrollment}
              onClick={() => send.mutate(device.id)}
            >Send device test alert</Button>
            <Button variant="outline" disabled={disabled} onClick={() => void remove(device)}>
              Remove device
            </Button>
          </div>
        </div>
      ))}
    </section>
  );
}
