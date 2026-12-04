import { useEffect, useMemo, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { sessionSocketUrl, type Party } from "./api";
import { partyKey } from "./party";
import { batchViewRequests, LiveViews } from "./live-views";
import { watchRosterAccess, watchRosterSocket, type DashboardConnection } from "./roster-connection";

type LiveEvent =
  | { type: "roster"; data: Party; access_changed?: boolean; visibility_updates?: boolean;
      view_subscriptions?: boolean; view_topics?: string[] }
  | { type: "chat_changed"; locked?: boolean }
  | { type: "heartbeat" }
  | { type: "view"; view: Parameters<LiveViews["receive"]>[0]; data: unknown };

export function useLiveRoster(scope: string | null) {
  const client = useQueryClient();
  const [status, setStatus] = useState<{ scope: string; state: DashboardConnection } | null>(null);
  const connection = status && status.scope === scope ? status.state : "connecting";
  const views = useMemo(() => scope ? new LiveViews() : null, [scope]);
  useEffect(() => {
    if (!scope) {
      setStatus(null);
      return;
    }
    const sessionScope = scope;
    let stopped = false;
    let timer: ReturnType<typeof setTimeout>;
    let socket: WebSocket | undefined;
    let stopWatching: (() => void) | undefined;
    let delay = 1000;
    let visibilitySupported = false;
    let requests: ReturnType<typeof batchViewRequests> | undefined;
    const key = partyKey(sessionScope);
    const access = watchRosterAccess(client, key, () => {
      resetCharacterAccess();
      // An HTTP revision can arrive ahead of an older frame on this socket.
      if (socket) refreshWhileReconnecting(false);
    });
    function resetCharacterAccess() {
      views?.resetAccess();
      void client.resetQueries({ predicate: (query) => query.meta?.characterAccess === true });
    }
    function reportVisibility() {
      const visible = document.visibilityState !== "hidden";
      requests?.setVisible(visible);
      if (visibilitySupported && socket?.readyState === WebSocket.OPEN) {
        socket.send(JSON.stringify({ type: "visibility", visible }));
      }
    }
    function disconnect() {
      stopWatching?.();
      stopWatching = undefined;
      const previous = socket;
      socket = undefined;
      previous?.close();
    }
    function refreshWhileReconnecting(recheckRoster = true) {
      disconnect();
      setStatus({ scope: sessionScope, state: "refreshing" });
      views?.disconnect();
      if (recheckRoster) void client.invalidateQueries({ queryKey: key, exact: true });
      void client.invalidateQueries({ queryKey: ["session"] });
      timer = setTimeout(connect, delay);
      delay = Math.min(delay * 2, 15000);
    }
    function connect() {
      if (stopped) return;
      const url = sessionSocketUrl("/api/live", location.href, sessionScope);
      visibilitySupported = false;
      requests = undefined;
      let current: WebSocket;
      try {
        current = new WebSocket(url);
      } catch {
        refreshWhileReconnecting();
        return;
      }
      socket = current;
      const watchdog = watchRosterSocket(() => {
        if (socket === current) refreshWhileReconnecting();
      }, () => {
        if (socket === current && current.readyState === WebSocket.OPEN) current.send('{"type":"heartbeat"}');
      });
      stopWatching = watchdog.stop;
      current.onopen = () => {
        if (socket !== current) return;
        void client.invalidateQueries({ queryKey: ["session"] });
        void client.invalidateQueries({ queryKey: ["chat-inbox"] });
        void client.invalidateQueries({ queryKey: ["chat-outgoing"] });
      };
      current.onmessage = ({ data }) => {
        if (socket !== current) return;
        let event: LiveEvent;
        try { event = JSON.parse(data); } catch { return; }
        if (!event || typeof event !== "object") return;
        if (event.type === "roster") {
          if (!Array.isArray(event.data?.members) || typeof event.data.online !== "number") return;
          watchdog.confirmRoster(event.view_subscriptions === true);
          delay = 1000;
          if (!visibilitySupported && event.visibility_updates) {
            visibilitySupported = true;
            reportVisibility();
          }
          if (!requests && event.view_subscriptions) {
            requests = batchViewRequests((message) => {
              if (socket === current && current.readyState === WebSocket.OPEN) current.send(message);
            }, !document.hidden);
            views?.connect(requests.update, event.view_topics);
          }
          const fetching = client.getQueryState(key)?.fetchStatus;
          if (fetching === "fetching" || fetching === "paused") {
            void client.cancelQueries({ queryKey: key, exact: true });
          }
          const accessChanged = access.changed(event.data.access_revision, event.access_changed);
          client.setQueryData(key, event.data);
          setStatus((previous) => previous?.scope === sessionScope && previous.state === "live"
            ? previous : { scope: sessionScope, state: "live" });
          if (accessChanged) {
            resetCharacterAccess();
          } else {
            void client.invalidateQueries({
              queryKey: ["character"],
              predicate: (query) => query.meta?.liveCharacter !== true,
            });
          }
        }
        if (event.type === "chat_changed") {
          watchdog.received();
          const inbox = { queryKey: ["chat-inbox", scope] };
          if (event.locked) void client.resetQueries(inbox);
          else void client.invalidateQueries(inbox);
          if (event.locked !== undefined) void client.invalidateQueries({ queryKey: ["session"] });
          void client.invalidateQueries({ queryKey: ["chat-outgoing", scope] });
        }
        if (event.type === "view" && event.view) {
          watchdog.received();
          views?.receive(event.view, event.data);
        }
        if (event.type === "heartbeat") watchdog.received();
      };
      current.onclose = () => {
        if (socket === current) refreshWhileReconnecting();
      };
    }
    document.addEventListener("visibilitychange", reportVisibility);
    connect();
    return () => {
      stopped = true;
      access.stop();
      document.removeEventListener("visibilitychange", reportVisibility);
      clearTimeout(timer);
      disconnect();
    };
  }, [client, scope, views]);
  return { online: connection === "live", connection, views };
}
