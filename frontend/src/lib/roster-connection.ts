export type DashboardConnection = "connecting" | "live" | "refreshing";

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
