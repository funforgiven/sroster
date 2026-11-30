import { useQuery } from "@tanstack/react-query";
import { api, type Session } from "./api";
export function useSession() {
  return useQuery({
    queryKey: ["session"],
    queryFn: () => api<Session>("/api/session"),
    refetchInterval: (q) => (q.state.data?.user ? 5000 : false),
  });
}
