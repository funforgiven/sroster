import {
  botActions,
  available,
  travelDescription,
  type BotAction,
} from "./lib/commands";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { Button } from "./components/ui/button";
import { api, post, type Character } from "./lib/api";

interface Command {
  id: string;
  action: string;
  status: string;
  created: number;
  parameters?: { radius?: number };
}
const labels: Record<string, string> = botActions;
function trainingArea(m: Character) {
  if (
    typeof m.profile !== "string" ||
    typeof m.camp_region !== "number" ||
    typeof m.camp_x !== "number" ||
    typeof m.camp_y !== "number" ||
    typeof m.radius !== "number"
  )
    return null;
  return {
    profile: m.profile,
    camp: typeof m.camp === "string" ? m.camp : null,
    camp_region: m.camp_region,
    camp_x: m.camp_x,
    camp_y: m.camp_y,
    radius: m.radius,
  };
}

function RadiusEditor({
  area,
  disabled,
  send,
}: {
  area: NonNullable<ReturnType<typeof trainingArea>>;
  disabled: boolean;
  send: (radius: number) => void;
}) {
  const [draft, setDraft] = useState(String(area.radius));
  const value = Number(draft);
  return (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        if (
          !disabled &&
          Number.isFinite(value) &&
          value > 0 &&
          value !== area.radius
        )
          send(value);
      }}
    >
      <label>
        Training radius{" "}
        <input
          type="number"
          step="any"
          required
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
        />
      </label>
      <Button
        type="submit"
        variant="outline"
        disabled={
          disabled ||
          !Number.isFinite(value) ||
          value <= 0 ||
          value === area.radius
        }
      >
        Apply radius
      </Button>
      <p>
        {area.camp || area.profile || "Default profile"} · Reported radius{" "}
        {area.radius}
      </p>
    </form>
  );
}
export function Gameplay({
  id,
  csrf,
  canWrite,
  character,
}: {
  id: string;
  csrf: string;
  canWrite: boolean;
  character: Character;
}) {
  const queries = useQueryClient();
  const area = trainingArea(character);
  const [confirm, setConfirm] = useState<BotAction | null>(null);
  const path = `/api/characters/${encodeURIComponent(id)}/commands`;
  const key = ["commands", id];
  const history = useQuery({
    meta: { characterAccess: true },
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
      parameters,
    }: {
      action: string;
      request_id: string;
      parameters?: { expected: NonNullable<typeof area>; radius: number };
    }) => post<{ id: string }>(path, csrf, { action, request_id, parameters }),
    onSuccess: () => queries.invalidateQueries({ queryKey: key }),
  });
  return (
    <section className="panel">
      <h2>Bot controls</h2>
      {canWrite && (
        <div className="actions">
          {(Object.keys(botActions) as BotAction[])
            .filter((action) => available(action, character))
            .map((action) => (
              <Button
                key={action}
                variant={action === "start_bot" ? "default" : "outline"}
                disabled={!character.online || submit.isPending}
                onClick={() =>
                  travelDescription(action, 1)
                    ? setConfirm(action)
                    : submit.mutate({ action, request_id: crypto.randomUUID() })
                }
              >
                {botActions[action]}
              </Button>
            ))}
        </div>
      )}
      {canWrite && confirm && available(confirm, character) && (
        <div className="actions">
          <span>{travelDescription(confirm, 1)}</span>
          <Button
            disabled={!character.online || submit.isPending}
            onClick={() => {
              submit.mutate({
                action: confirm,
                request_id: crypto.randomUUID(),
              });
              setConfirm(null);
            }}
          >
            Confirm {botActions[confirm].toLowerCase()}
          </Button>
          <Button variant="outline" onClick={() => setConfirm(null)}>
            Cancel
          </Button>
        </div>
      )}
      {canWrite && character.radius_controls === true && area && (
        <RadiusEditor
          key={JSON.stringify(area)}
          area={area}
          disabled={!character.online || submit.isPending}
          send={(radius) =>
            submit.mutate({
              action: "set_training_radius",
              request_id: crypto.randomUUID(),
              parameters: { expected: area, radius },
            })
          }
        />
      )}
      {submit.error && <p role="alert">{submit.error.message}</p>}
      {history.error && <p role="alert">{history.error.message}</p>}
      {history.data?.commands.length ? (
        <ul aria-label="Recent commands">
          {history.data.commands.map((cmd) => (
            <li key={cmd.id}>
              {cmd.action === "set_training_radius"
                ? `Set training radius to ${cmd.parameters?.radius ?? "—"}`
                : labels[cmd.action]}{" "}
              · {cmd.status} ·{" "}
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
