import { useQuery } from "@tanstack/react-query";
import { api } from "./api";

export function useCommandReceipt(character: string, id: string | null) {
  const url = `/api/characters/${encodeURIComponent(character)}/commands?id=${encodeURIComponent(id ?? "")}`;
  const query = useQuery({
    queryKey: ["commands", character, id],
    queryFn: async () => {
      const data = await api<{ commands: { id: string; status: string }[] }>(url);
      return data.commands.find((command) => command.id === id)?.status ?? "unavailable";
    },
    meta: { characterAccess: true },
    enabled: id !== null,
    refetchInterval: (query) => {
      const status = query.state.data;
      return id && (!status || status === "queued" || status === "dispatched") ? 2000 : false;
    },
  });
  const status = query.data;
  return { status, error: query.error, waiting: id !== null && (!status || status === "queued" || status === "dispatched") };
}
