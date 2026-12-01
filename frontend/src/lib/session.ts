import { useQuery } from "@tanstack/react-query";
import { api, type Session } from "./api";
export function useSession(observe = true) {
  return useQuery({
    queryKey: ["session"],
    queryFn: () => api<Session>("/api/session"),
    enabled: observe,
    refetchInterval: (q) => (observe && q.state.data?.user ? 5000 : false),
  });
}
