import { useEffect, useState } from "react";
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
