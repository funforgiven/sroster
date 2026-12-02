import { useEffect, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { api } from "./api";

export function usePublicToken() {
  const [token, setToken] = useState(() => location.hash.slice(1));
  useEffect(() => {
    const update = () => setToken(location.hash.slice(1));
    window.addEventListener("hashchange", update);
    return () => window.removeEventListener("hashchange", update);
  }, []);
  return /^[A-Za-z0-9_-]{43}$/.test(token) ? token : "";
}

export function publicOptions(token: string): RequestInit {
  return {
    credentials: "omit",
    redirect: "error",
    referrerPolicy: "no-referrer",
    headers: { Authorization: "Bearer " + token },
  };
}

export function publicRead<T>(path: string, token: string, signal?: AbortSignal) {
  return api<T>(path, { ...publicOptions(token), signal });
}

export function usePublicStream<T>(token: string, namespace: string, path: string, valid: (data: T) => boolean) {
  const client = useQueryClient();
  const [status, setStatus] = useState<{ token: string; state: "live" | "rejected" } | null>(null);
  useEffect(() => {
    if (!token) return;
    const query = { queryKey: [namespace, token], exact: true };
    const endpoint = new URL(path, location.href);
    endpoint.protocol = location.protocol === "https:" ? "wss:" : "ws:";
    let active: WebSocket | undefined;
    let retry: ReturnType<typeof setTimeout>;
    let delay = 1000;
    let lastSignal = 0;

    function connect() {
      let socket: WebSocket;
      try { socket = new WebSocket(endpoint); } catch { return; }
      active = socket;
      lastSignal = Date.now();
      socket.onopen = () => {
        if (active === socket) socket.send(JSON.stringify({ token }));
      };
      socket.onmessage = ({ data }) => {
        if (active !== socket) return;
        let message: { type: "frame"; data: T } | { type: "heartbeat" };
        try { message = JSON.parse(data); } catch { return; }
        if (message?.type === "heartbeat") {
          lastSignal = Date.now();
          return;
        }
        if (message?.type !== "frame" || !valid(message.data)) return;
        lastSignal = Date.now();
        delay = 1000;
        void client.cancelQueries(query);
        client.setQueryData(query.queryKey, message.data);
        setStatus({ token, state: "live" });
      };
      socket.onclose = ({ code }) => {
        if (active !== socket) return;
        active = undefined;
        if (code === 1008) {
          setStatus({ token, state: "rejected" });
          void client.cancelQueries(query);
          client.removeQueries(query);
          return;
        }
        setStatus(null);
        void client.invalidateQueries(query);
        retry = setTimeout(connect, delay);
        delay = Math.min(delay * 2, 15_000);
      };
    }

    connect();
    const watchdog = setInterval(() => {
      if (active && Date.now() - lastSignal > 35_000) active.close();
    }, 5000);
    return () => {
      clearTimeout(retry);
      clearInterval(watchdog);
      const socket = active;
      active = undefined;
      socket?.close();
      setStatus(null);
    };
  }, [client, namespace, path, token, valid]);
  const current = status?.token === token ? status.state : undefined;
  return { live: current === "live", rejected: current === "rejected" };
}
