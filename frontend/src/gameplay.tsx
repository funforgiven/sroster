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
import {
  NativeSelectionCommand,
  nativeSelectionLabels,
  profileLabel,
  type NativeChoiceParameters,
  type NativeSelection,
} from "./native-selection";
import { ReverseCommand, reverseDestination, type ReverseParameters } from "./reverse-command";

interface Command {
  id: string;
  action: string;
  status: string;
  created: number;
  parameters?: { radius?: number; profile?: string; area?: string; player?: string; mode?: string; target?: string };
}
const labels: Record<string, string> = {
  ...botActions,
  sort_inventory: "Sort carried inventory",
  stop_trace: "Stop trace",
  reverse_return: "Reverse return",
  ...nativeSelectionLabels,
};
function commandLabel({ action, parameters }: Command) {
  switch (action) {
    case "set_training_radius":
      return `Set training radius to ${parameters?.radius ?? "—"}`;
    case "set_profile":
      if (typeof parameters?.profile === "string") {
        return `Change profile to ${profileLabel(parameters.profile)}`;
      }
      break;
    case "set_training_area":
      if (parameters?.area) return `Change training area to ${parameters.area}`;
      break;
    case "start_trace":
      if (parameters?.player) return `Trace ${parameters.player}`;
      break;
    case "reverse_return":
      if (parameters?.mode) return `Reverse return · ${reverseDestination(parameters.mode, parameters.target)}`;
      break;
  }
  return labels[action] ?? action;
}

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
  variant,
}: {
  id: string;
  csrf: string;
  canWrite: boolean;
  character: Character;
  variant: "compact" | "overview" | "training" | "players";
}) {
  const compact = variant === "compact";
  const overview = variant === "overview";
  const training = variant === "training";
  const players = variant === "players";
  const recentOnly = compact || overview;
  const queries = useQueryClient();
  const area = trainingArea(character);
  const [confirm, setConfirm] = useState<BotAction | null>(null);
  const [lastSent, setLastSent] = useState<string | null>(null);
  const [reverseAttempt, setReverseAttempt] = useState<{ parameters: ReverseParameters; request_id: string } | null>(null);
  const path = `/api/characters/${encodeURIComponent(id)}/commands`;
  const key = ["commands", id];
  const history = useQuery({
    meta: { characterAccess: true },
    queryKey: key,
    enabled: !recentOnly || lastSent !== null,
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
      parameters?: { expected: NonNullable<typeof area>; radius: number } | NativeChoiceParameters | ReverseParameters;
    }) => post<{ id: string }>(path, csrf, { action, request_id, parameters }),
    onSuccess: (result, request) => {
      if (request.action === "reverse_return") setReverseAttempt(null);
      setLastSent(result.id);
      return queries.invalidateQueries({ queryKey: key });
    },
  });
  const actions = (Object.keys(botActions) as BotAction[]).filter((action) => {
    if (!available(action, character)) return false;
    if (!compact || action === "return_to_town") return true;
    return (
      (action === "start_bot" && character.botting === false) ||
      (action === "stop_bot" && character.botting === true)
    );
  });
  const receipts = history.data?.commands.filter(
    (cmd) => !recentOnly || cmd.id === lastSent,
  );
  function select(action: NativeSelection, parameters: NativeChoiceParameters) {
    submit.mutate({ action, request_id: crypto.randomUUID(), parameters });
  }
  return (
    <section
      className={compact ? "map-bot-controls" : overview ? "stack" : "panel"}
      aria-label={players ? "Player tracking" : "Bot controls"}
    >
      {!recentOnly && <h2>{players ? "Nearby players" : "Bot controls"}</h2>}
      {!players && canWrite && (
        <div className="actions">
          {actions.map((action) => (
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
      {training && canWrite && character.radius_controls === true && area && (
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
      {training && canWrite &&
        (["set_profile", "set_training_area"] as const).map((action) => (
          <NativeSelectionCommand
            key={action}
            action={action}
            members={[character]}
            disabled={!csrf || submit.isPending}
            send={([change]) => {
              if (change) select(action, change.parameters);
            }}
          />
        ))}
      {overview && canWrite && (
        <>
          <NativeSelectionCommand action="set_profile" members={[character]}
            disabled={!csrf || submit.isPending}
            send={([change]) => { if (change) select("set_profile", change.parameters); }} />
          <NativeSelectionCommand action="start_trace" members={[character]}
            disabled={!csrf || submit.isPending}
            send={([change]) => { if (change) select("start_trace", change.parameters); }} />
          <ReverseCommand members={[character]} disabled={!csrf || submit.isPending}
            send={([change]) => {
              if (!change) return;
              const request = reverseAttempt && JSON.stringify(reverseAttempt.parameters) === JSON.stringify(change.parameters)
                ? reverseAttempt : { parameters: change.parameters, request_id: crypto.randomUUID() };
              setReverseAttempt(request);
              submit.mutate({ action: "reverse_return", ...request });
            }} />
        </>
      )}
      {players && (typeof character.tracing === "boolean" ||
        Array.isArray(character.trace_targets) || character.stop_trace_controls === true) && (
        <section aria-label="Nearby players">
          {character.online && typeof character.tracing === "boolean" && (
            <p>{character.tracing ? "Tracing a player" : "Trace inactive"}</p>
          )}
          {Array.isArray(character.trace_targets) && (
            <p>
              {character.trace_targets_source === "party" ? "Party members in range" : "Players in range"}{" "}
              {character.online && character.trace_targets.length
                ? character.trace_targets.join(", ")
                : "—"}
            </p>
          )}
          {canWrite && (
            <div className="actions">
              <NativeSelectionCommand
                action="start_trace"
                members={[character]}
                disabled={!csrf || submit.isPending}
                send={([change]) => {
                  if (change) select("start_trace", change.parameters);
                }}
              />
              {character.stop_trace_controls === true && (
                <Button
                  variant="outline"
                  disabled={!csrf || !character.online || submit.isPending}
                  onClick={() => submit.mutate({
                    action: "stop_trace", request_id: crypto.randomUUID(),
                  })}
                >
                  Stop trace
                </Button>
              )}
            </div>
          )}
        </section>
      )}
      {players && !Array.isArray(character.trace_targets) && (
        <p>Nearby player observations are unavailable for this report.</p>
      )}
      {submit.error && <p role="alert">{submit.error.message}</p>}
      {history.error && <p role="alert">{history.error.message}</p>}
      {receipts?.length ? (
        <ul aria-label="Recent commands">
          {receipts.map((cmd) => (
            <li key={cmd.id}>
              {commandLabel(cmd)}{" "}
              · {cmd.action === "reverse_return" && cmd.status === "done" ? "Requested in phBot" : cmd.status} ·{" "}
              {new Date(cmd.created * 1000).toLocaleTimeString()}
            </li>
          ))}
        </ul>
      ) : (
        !recentOnly && history.isSuccess && <p>No recent commands.</p>
      )}
    </section>
  );
}
