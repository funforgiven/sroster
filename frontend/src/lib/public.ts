import { useEffect, useState } from "react";
import { queryOptions, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { api, ApiError } from "./api.ts";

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

type PublicQueryKey = readonly [string, string];
type RefreshInterval<T> = number | ((data: T | undefined) => number);

export function publicFallbackOptions<T>(queryKey: PublicQueryKey, path: string, valid: (data: T) => boolean,
  refresh: RefreshInterval<T>, live: boolean) {
  const token = queryKey[1];
  return queryOptions<T | null>({
    queryKey,
    enabled: ({ state }) => !!token && !live && state.data !== null,
    retry: false,
    gcTime: 0,
    refetchIntervalInBackground: true,
    refetchInterval: ({ state }) => {
      if (live || state.data === null) return false;
      return typeof refresh === "number" ? refresh : refresh(state.data);
    },
    queryFn: async ({ signal }): Promise<T | null> => {
      try {
        const data = await api<T>(path, { ...publicOptions(token), signal });
        if (!valid(data)) throw new Error("Invalid public view response.");
        return data;
      } catch (error) {
        if (error instanceof ApiError && error.status === 404) return null;
        throw error;
      }
    },
  });
}

// An explicit denial from either transport retires this token's cached view.
export function storePublicSnapshot<T>(client: QueryClient, queryKey: PublicQueryKey, data: T | null) {
  if (client.getQueryData(queryKey) === null) return false;
  void client.cancelQueries({ queryKey, exact: true });
  client.setQueryData(queryKey, data);
  return true;
}

export function usePublicView<T>(token: string, namespace: string, path: string, valid: (data: T) => boolean,
  refresh: RefreshInterval<T>) {
  const client = useQueryClient();
  const [liveToken, setLiveToken] = useState<string | null>(null);
  const result = useQuery(publicFallbackOptions([namespace, token], path, valid, refresh, liveToken === token));
  useEffect(() => {
    if (!token) return;
    const query = { queryKey: [namespace, token] as const, exact: true };
    const endpoint = new URL(path + "/live", location.href);
    endpoint.protocol = location.protocol === "https:" ? "wss:" : "ws:";
    let active: WebSocket | undefined;
    let retry: ReturnType<typeof setTimeout>;
    let delay = 1000;
    let lastSignal = 0;

    function connect() {
      if (client.getQueryData(query.queryKey) === null) return;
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
        if (storePublicSnapshot(client, query.queryKey, message.data)) setLiveToken(token);
        else socket.close();
      };
      socket.onclose = ({ code }) => {
        if (active !== socket) return;
        active = undefined;
        setLiveToken(null);
        if (code === 1008) {
          storePublicSnapshot(client, query.queryKey, null);
          return;
        }
        if (client.getQueryData(query.queryKey) === null) return;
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
      setLiveToken(null);
    };
  }, [client, namespace, path, token, valid]);
  return result;
}
