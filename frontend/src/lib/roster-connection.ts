import type { QueryClient } from "@tanstack/react-query";
import type { Party } from "./api";

export type DashboardConnection = "connecting" | "live" | "refreshing";

export function watchRosterAccess(
  client: QueryClient, key: readonly ["party", string | null], reset: () => void,
) {
  let revision = client.getQueryData<Party>(key)?.access_revision;

  function changed(next: string | undefined, hinted = false) {
    if (typeof next !== "string" || !next) return hinted;
    const differs = revision === undefined ? hinted : revision !== next;
    revision = next;
    return differs;
  }

  const stop = client.getQueryCache().subscribe((event) => {
    if (event.type !== "updated" || event.action.type !== "success") return;
    const queryKey = event.query.queryKey;
    if (queryKey.length !== key.length || queryKey[0] !== key[0] || queryKey[1] !== key[1]) return;
    if (changed((event.query.state.data as Party | undefined)?.access_revision)) reset();
  });

  return { changed, stop };
}

export function watchRosterSocket(timeout: () => void, sendHeartbeat: () => void) {
  let stopped = false;
  let heartbeat: ReturnType<typeof setInterval> | undefined;
  let silence: ReturnType<typeof setTimeout> | undefined;
  const firstRoster = setTimeout(expire, 15_000);

  function stop() {
    stopped = true;
    clearTimeout(firstRoster);
    clearTimeout(silence);
    clearInterval(heartbeat);
  }

  function expire() {
    stop();
    timeout();
  }

  function received() {
    if (stopped || heartbeat === undefined) return;
    clearTimeout(silence);
    silence = setTimeout(expire, 40_000);
  }

  function confirmRoster(supportsHeartbeat: boolean) {
    if (stopped) return;
    clearTimeout(firstRoster);
    if (supportsHeartbeat && heartbeat === undefined) {
      heartbeat = setInterval(sendHeartbeat, 15_000);
    }
    received();
  }

  return { confirmRoster, received, stop };
}
