import { useContext, useEffect, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { sessionSocketUrl } from "./api";
import { LiveViewsContext } from "./live-views";

export function useFilteredLiveRead<T>({
  path, namespace, scope, query, enabled, valid, heartbeat = false, characterAccess = false, sessionBound = false,
}: {
  path: string;
  namespace: string;
  scope: string | null;
  query: string;
  enabled: boolean;
  valid: (data: T) => boolean;
  heartbeat?: boolean;
  characterAccess?: boolean;
  sessionBound?: boolean;
}) {
  const client = useQueryClient();
  const views = useContext(LiveViewsContext);
  const access = characterAccess ? views : null;
  const connection = enabled && scope ? JSON.stringify([path, scope, query]) : null;
  const [live, setLive] = useState<string | null>(null);

  useEffect(() => {
    if (!connection || !scope) return;
    const key = { queryKey: [namespace, scope, query], exact: true };
    const url = sessionSocketUrl(path + "?" + query, location.href, sessionBound ? scope : null);
    let socket: WebSocket | undefined;
    let retry: ReturnType<typeof setTimeout>;
    let delay = 750;
    let lastSignal = 0;

    function disconnect() {
      clearTimeout(retry);
      const previous = socket;
      socket = undefined;
      previous?.close();
    }

    function scheduleReconnect() {
      retry = setTimeout(connect, delay);
      delay = Math.min(15_000, delay * 2);
    }

    function connect() {
      if (socket || document.hidden) return;
      let current: WebSocket;
      try { current = new WebSocket(url); } catch { return; }
      socket = current;
      lastSignal = Date.now();
      current.onmessage = ({ data }) => {
        if (socket !== current) return;
        if (heartbeat && data === '{"type":"heartbeat"}') {
          lastSignal = Date.now();
          return;
        }
        let value: T;
        try { value = JSON.parse(data); } catch { return; }
        if (!valid(value)) return;
        lastSignal = Date.now();
        delay = 750;
        void client.cancelQueries(key);
        client.setQueryData(key.queryKey, value);
        setLive(connection);
      };
      current.onclose = ({ code }) => {
        if (socket !== current) return;
        socket = undefined;
        setLive(null);
        if (code === 1008) {
          void client.resetQueries(key);
          return;
        }
        scheduleReconnect();
      };
    }

    function visibility() {
      if (document.hidden) {
        disconnect();
        setLive(null);
      } else {
        connect();
      }
    }
    const stopWatchingAccess = access?.onAccessChange(() => {
      disconnect();
      setLive(null);
      connect();
    });
    document.addEventListener("visibilitychange", visibility);
    connect();
    const timer = heartbeat ? setInterval(() => {
      if (!socket) return;
      if (Date.now() - lastSignal > 40_000) {
        disconnect();
        setLive(null);
        void client.invalidateQueries(key);
        scheduleReconnect();
      } else if (socket.readyState === WebSocket.OPEN) {
        socket.send('{"type":"heartbeat"}');
      }
    }, 15_000) : undefined;
    return () => {
      stopWatchingAccess?.();
      document.removeEventListener("visibilitychange", visibility);
      clearInterval(timer);
      disconnect();
      setLive(null);
    };
  }, [access, client, connection, heartbeat, namespace, path, query, scope, sessionBound, valid]);
  return connection !== null && live === connection;
}
