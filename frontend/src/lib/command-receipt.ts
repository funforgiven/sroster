import { skipToken, useQuery } from "@tanstack/react-query";
import { api } from "./api";
import { useLiveView } from "./live-views";
import { useSession } from "./session";

export function useCommandReceipt(character: string, id: string | null) {
  const cacheScope = useSession(false).data?.cache_scope;
  const url = `/api/characters/${encodeURIComponent(character)}/commands?id=${encodeURIComponent(id ?? "")}`;
  const queryKey = ["commands", character, id, cacheScope];
  const enabled = id !== null && !!cacheScope;
  const streaming = useLiveView({ topic: "commands", character: Number(character), receipt: id }, queryKey, enabled);
  const query = useQuery({
    queryKey,
    queryFn: enabled ? ({ signal }) => api<{ commands: { id: string; status: string }[] }>(url, { signal, cacheScope }) : skipToken,
    meta: { characterAccess: true },
    enabled,
    refetchInterval: (query) => {
      const status = query.state.data?.commands.find((command) => command.id === id)?.status;
      return !streaming && id && (!status || status === "queued" || status === "dispatched") ? 2000 : false;
    },
    refetchOnWindowFocus: !streaming,
  });
  const status = query.data ? query.data.commands.find((command) => command.id === id)?.status ?? "unavailable" : undefined;
  return {
    status,
    error: query.error,
    refetch: query.refetch,
    waiting: enabled && (!status || status === "queued" || status === "dispatched"),
  };
}
