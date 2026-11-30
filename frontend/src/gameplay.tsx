import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api, post } from "./lib/api";

interface Command {
  id: string;
  action: string;
  status: string;
  created: number;
}
const labels: Record<string, string> = {
  start_bot: "Start bot",
  stop_bot: "Stop bot",
};
export function Gameplay({
  id,
  csrf,
  canWrite,
  online,
}: {
  id: string;
  csrf: string;
  canWrite: boolean;
  online: boolean;
}) {
  const queries = useQueryClient();
  const path = `/api/characters/${encodeURIComponent(id)}/commands`;
  const key = ["commands", id];
  const history = useQuery({
    queryKey: key,
    queryFn: () => api<{ commands: Command[] }>(path),
    refetchInterval: (query) =>
      query.state.data?.commands.some((c) =>
        ["queued", "dispatched"].includes(c.status),
      )
        ? 1500
        : 15000,
  });
  const submit = useMutation({
    mutationFn: ({
      action,
      request_id,
    }: {
      action: string;
      request_id: string;
    }) => post<{ id: string }>(path, csrf, { action, request_id }),
    onSuccess: () => queries.invalidateQueries({ queryKey: key }),
  });
  return (
    <section className="panel">
      <h2>Bot controls</h2>
      {canWrite && (
        <div className="actions">
          {Object.entries(labels).map(([action, name]) => (
            <Button
              key={action}
              variant={action === "start_bot" ? "default" : "outline"}
              disabled={!online || submit.isPending}
              onClick={() =>
                submit.mutate({ action, request_id: crypto.randomUUID() })
              }
            >
              {name}
            </Button>
          ))}
        </div>
      )}
      {submit.error && <p role="alert">{submit.error.message}</p>}
      {history.error && <p role="alert">{history.error.message}</p>}
      {history.data?.commands.length ? (
        <ul aria-label="Recent commands">
          {history.data.commands.map((cmd) => (
            <li key={cmd.id}>
              {labels[cmd.action]} · {cmd.status} ·{" "}
              {new Date(cmd.created * 1000).toLocaleTimeString()}
            </li>
          ))}
        </ul>
      ) : (
        history.isSuccess && <p>No recent commands.</p>
      )}
    </section>
  );
}
