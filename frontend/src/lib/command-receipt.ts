import { useQuery } from "@tanstack/react-query";
import { api } from "./api";
import { useLiveView } from "./live-views";

export function useCommandReceipt(character: string, id: string | null) {
  const url = `/api/characters/${encodeURIComponent(character)}/commands?id=${encodeURIComponent(id ?? "")}`;
  const queryKey = ["commands", character, id];
  const streaming = useLiveView({ topic: "commands", character: Number(character), receipt: id }, queryKey, id !== null);
  const query = useQuery({
    queryKey,
    queryFn: ({ signal }) => api<{ commands: { id: string; status: string }[] }>(url, { signal }),
    meta: { characterAccess: true },
    enabled: id !== null,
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
    waiting: id !== null && (!status || status === "queued" || status === "dispatched"),
  };
}
