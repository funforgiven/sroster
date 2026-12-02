export function withBrowserPushLock<T>(task: () => Promise<T>) {
  return navigator.locks?.request("sroster-browser-push", task) ?? task();
}

type Subscription = Pick<PushSubscription, "endpoint" | "unsubscribe">;
type BrowserPush = { getSubscription(): Promise<Subscription | null> };

async function endpointDigest(endpoint: string): Promise<string> {
  const bytes = new TextEncoder().encode(new URL(endpoint).href);
  const digest = await crypto.subtle.digest("SHA-256", bytes);
  return Array.from(new Uint8Array(digest), (byte) => byte.toString(16).padStart(2, "0")).join("");
}

export async function resetBrowserPush(
  manager: BrowserPush,
  authorize: (endpointDigest: string | null) => Promise<unknown>,
  isCurrent: () => boolean,
): Promise<boolean> {
  const subscription = await manager.getSubscription();
  const digest = subscription ? await endpointDigest(subscription.endpoint) : null;
  if (!isCurrent()) return false;
  await authorize(digest);
  if (!subscription) return isCurrent();
  const current = await manager.getSubscription();
  if (!isCurrent() || current?.endpoint !== subscription.endpoint) return false;
  const unsubscribed = await current.unsubscribe();
  const cleared = unsubscribed || (await manager.getSubscription()) === null;
  return cleared && isCurrent();
}
