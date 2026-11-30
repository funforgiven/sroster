import { useEffect, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import type { Party } from "./api";

export function useLiveRoster(enabled: boolean) {
  const client = useQueryClient();
  const [connected, setConnected] = useState(false);
  useEffect(() => {
    if (!enabled) return;
    let stopped = false;
    let timer: ReturnType<typeof setTimeout>;
    let socket: WebSocket | undefined;
    let delay = 1000;
    function connect() {
      const url = new URL("/api/live", location.href);
      url.protocol = location.protocol === "https:" ? "wss:" : "ws:";
      socket = new WebSocket(url);
      socket.onopen = () => {
        if (!stopped) {
          delay = 1000;
          setConnected(true);
          void client.invalidateQueries({ queryKey: ["session"] });
          void client.invalidateQueries({ queryKey: ["chat-inbox"] });
          void client.invalidateQueries({ queryKey: ["chat-outgoing"] });
        }
      };
      socket.onmessage = ({ data }) => {
        if (stopped) return;
        const event: { type: "roster"; data: Party; access_changed?: boolean }
          | { type: "chat_changed" } = JSON.parse(data);
        if (event.type === "roster") {
          client.setQueryData(["party"], event.data);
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
        setConnected(false);
        void client.invalidateQueries({ queryKey: ["session"] });
        timer = setTimeout(connect, delay);
        delay = Math.min(delay * 2, 15000);
      };
    }
    connect();
    return () => {
      stopped = true;
      clearTimeout(timer);
      socket?.close();
    };
  }, [client, enabled]);
  return enabled && connected;
}
