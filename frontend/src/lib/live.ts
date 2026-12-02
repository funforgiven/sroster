import { useEffect, useMemo, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import type { Party } from "./api";
import { partyKey } from "./party";
import { LiveViews } from "./live-views";

export function useLiveRoster(scope: string | null) {
  const client = useQueryClient();
  const [connected, setConnected] = useState<string | null>(null);
  const views = useMemo(() => scope ? new LiveViews() : null, [scope]);
  useEffect(() => {
    if (!scope) {
      setConnected(null);
      return;
    }
    let stopped = false;
    let timer: ReturnType<typeof setTimeout>;
    let heartbeat: ReturnType<typeof setInterval>;
    let socket: WebSocket | undefined;
    let delay = 1000;
    let visibilitySupported = false;
    let viewsSupported = false;
    let lastMessage = 0;
    function reportVisibility() {
      if (visibilitySupported && socket?.readyState === WebSocket.OPEN) {
        socket.send(JSON.stringify({ type: "visibility", visible: document.visibilityState !== "hidden" }));
      }
    }
    function connect() {
      const url = new URL("/api/live", location.href);
      url.protocol = location.protocol === "https:" ? "wss:" : "ws:";
      visibilitySupported = false;
      viewsSupported = false;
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
        lastMessage = Date.now();
        const event: { type: "roster"; data: Party; access_changed?: boolean; visibility_updates?: boolean;
          view_subscriptions?: boolean; view_topics?: string[] }
          | { type: "chat_changed"; locked?: boolean }
          | { type: "heartbeat" }
          | { type: "view"; view: Parameters<LiveViews["receive"]>[0]; data: unknown } = JSON.parse(data);
        if (event.type === "roster") {
          if (!visibilitySupported && event.visibility_updates) {
            visibilitySupported = true;
            reportVisibility();
          }
          if (!viewsSupported && event.view_subscriptions) {
            viewsSupported = true;
            views?.connect((requested) => {
              if (socket?.readyState === WebSocket.OPEN) {
                socket.send(JSON.stringify({ type: "subscribe", views: requested }));
              }
            }, event.view_topics);
            heartbeat = setInterval(() => {
              if (socket?.readyState !== WebSocket.OPEN) return;
              if (Date.now() - lastMessage > 40000) socket.close();
              else socket.send('{"type":"heartbeat"}');
            }, 15000);
          }
          const key = partyKey(scope);
          void client.cancelQueries({ queryKey: key, exact: true });
          client.setQueryData(key, event.data);
          setConnected(scope);
          if (event.access_changed) {
            views?.resetAccess();
            void client.resetQueries({
              predicate: (query) => query.meta?.characterAccess === true,
            });
          } else {
            void client.invalidateQueries({
              queryKey: ["character"],
              predicate: (query) => query.meta?.liveCharacter !== true,
            });
          }
        }
        if (event.type === "chat_changed") {
          const inbox = { queryKey: ["chat-inbox", scope] };
          if (event.locked) void client.resetQueries(inbox);
          else void client.invalidateQueries(inbox);
          if (event.locked !== undefined) void client.invalidateQueries({ queryKey: ["session"] });
          void client.invalidateQueries({ queryKey: ["chat-outgoing", scope] });
        }
        if (event.type === "view") views?.receive(event.view, event.data);
      };
      socket.onclose = () => {
        if (stopped) return;
        clearInterval(heartbeat);
        setConnected(null);
        views?.disconnect();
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
      clearInterval(heartbeat);
      socket?.close();
    };
  }, [client, scope, views]);
  return { online: !!scope && connected === scope, views };
}
