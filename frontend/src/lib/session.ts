import { useQuery } from "@tanstack/react-query";
import { api, type Session } from "./api";
export function useSession(observe = true, pollInterval: number | false = false) {
  return useQuery({
    queryKey: ["session"],
    queryFn: () => api<Session>("/api/session"),
    enabled: observe,
    staleTime: 30_000,
    refetchOnWindowFocus: pollInterval ? "always" : false,
    refetchInterval: (q) => (observe && q.state.data?.user ? pollInterval : false),
  });
}
