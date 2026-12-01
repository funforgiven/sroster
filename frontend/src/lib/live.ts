import { useEffect, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import type { Party } from "./api";
import { partyKey } from "./party";

export function useLiveRoster(scope: string | null) {
  const client = useQueryClient();
  const [connected, setConnected] = useState<string | null>(null);
  useEffect(() => {
    if (!scope) {
      setConnected(null);
      return;
    }
    let stopped = false;
    let timer: ReturnType<typeof setTimeout>;
    let socket: WebSocket | undefined;
    let delay = 1000;
    let visibilitySupported = false;
    function reportVisibility() {
      if (visibilitySupported && socket?.readyState === WebSocket.OPEN) {
        socket.send(JSON.stringify({ type: "visibility", visible: document.visibilityState !== "hidden" }));
      }
    }
    function connect() {
      const url = new URL("/api/live", location.href);
      url.protocol = location.protocol === "https:" ? "wss:" : "ws:";
      visibilitySupported = false;
      socket = new WebSocket(url);
      socket.onopen = () => {
        if (!stopped) {
          delay = 1000;
          void client.invalidateQueries({ queryKey: ["session"] });
          void client.invalidateQueries({ queryKey: ["chat-inbox"] });
          void client.invalidateQueries({ queryKey: ["chat-outgoing"] });
        }
      };
      socket.onmessage = ({ data }) => {
        if (stopped) return;
        const event: { type: "roster"; data: Party; access_changed?: boolean; visibility_updates?: boolean }
          | { type: "chat_changed" } = JSON.parse(data);
        if (event.type === "roster") {
          if (!visibilitySupported && event.visibility_updates) {
            visibilitySupported = true;
            reportVisibility();
          }
          const key = partyKey(scope);
          void client.cancelQueries({ queryKey: key, exact: true });
          client.setQueryData(key, event.data);
          setConnected(scope);
          if (event.access_changed) {
            void client.resetQueries({
              predicate: (query) => query.meta?.characterAccess === true,
            });
          } else {
            void client.invalidateQueries({ queryKey: ["character"] });
          }
        }
        if (event.type === "chat_changed") {
          void client.invalidateQueries({ queryKey: ["chat-inbox"] });
          void client.invalidateQueries({ queryKey: ["chat-outgoing"] });
        }
      };
      socket.onclose = () => {
        if (stopped) return;
        setConnected(null);
        void client.invalidateQueries({ queryKey: ["session"] });
        timer = setTimeout(connect, delay);
        delay = Math.min(delay * 2, 15000);
      };
    }
    document.addEventListener("visibilitychange", reportVisibility);
    connect();
    return () => {
      stopped = true;
      document.removeEventListener("visibilitychange", reportVisibility);
      clearTimeout(timer);
      socket?.close();
    };
  }, [client, scope]);
  return !!scope && connected === scope;
}
