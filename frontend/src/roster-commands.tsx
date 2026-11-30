import {
  botActions,
  available,
  travelDescription,
  type BotAction,
} from "./lib/commands";
import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api, post, type Character } from "./lib/api";
import { ProfileCommand, type ProfileChange } from "./profile-command";

type Action = BotAction | "set_profile";
type Request = {
  action: Action;
  targets: { character: number; request_id: string; parameters?: ProfileChange }[];
};
type Accepted = { character: number; id: string };
type Receipt = Accepted & { action: Action; status: string };

export function RosterCommands({
  members,
  csrf,
}: {
  members: Character[];
  csrf: string;
}) {
  const cache = useQueryClient();
  const [confirm, setConfirm] = useState<BotAction | null>(null);
  const [attempt, setAttempt] = useState<Request | null>(null);
  const [accepted, setAccepted] = useState<Accepted[]>([]);
  const send = useMutation({
    mutationFn: (request: Request) =>
      post<{ commands: Accepted[] }>("/api/commands/batch", csrf, request),
    onSuccess: (data) => {
      setAccepted(data.commands);
      setAttempt(null);
      void cache.invalidateQueries({ queryKey: ["commands"] });
      void cache.invalidateQueries({ queryKey: ["dashboard-console"] });
    },
  });
  const ids = accepted.map((command) => command.id).join(",");
  const receipts = useQuery({
    queryKey: ["command-receipts", ids],
    enabled: !!ids,
    meta: { characterAccess: true },
    queryFn: () =>
      api<{ commands: Receipt[] }>(
        "/api/commands/receipts?ids=" + encodeURIComponent(ids),
      ),
    refetchInterval: (q) =>
      q.state.data?.commands.some((c) =>
        ["queued", "dispatched"].includes(c.status),
      )
        ? 1500
        : false,
  });
  const withinLimit = members.length <= 100;
  const enabled =
    withinLimit && members.every((m) => m.online && m.bot_controls === true);
  function queue(action: BotAction) {
    const request =
      attempt?.action === action
        ? attempt
        : {
            action,
            targets: members.map((m) => ({
              character: m.id,
              request_id: crypto.randomUUID(),
            })),
          };
    setAttempt(request);
    send.mutate(request);
  }
  function queueProfiles(changes: { character: number; parameters: ProfileChange }[]) {
    const same =
      attempt?.action === "set_profile" &&
      attempt.targets.length === changes.length &&
      changes.every((change, i) => {
        const prior = attempt.targets[i];
        return prior.character === change.character &&
          prior.parameters?.expected_profile === change.parameters.expected_profile &&
          prior.parameters?.profile === change.parameters.profile;
      });
    const request: Request = same && attempt
      ? attempt
      : { action: "set_profile", targets: changes.map((change) => ({ ...change, request_id: crypto.randomUUID() })) };
    setAttempt(request);
    send.mutate(request);
  }
  return (
    <div className="roster-batch">
      <div className="actions">
        <Button
          variant="outline"
          disabled={send.isPending || !enabled}
          onClick={() => queue("start_bot")}
        >
          Start selected
        </Button>
        <Button
          variant="outline"
          disabled={send.isPending || !enabled}
          onClick={() => queue("stop_bot")}
        >
          Stop selected
        </Button>
        {(["return_to_town", "disconnect"] as const)
          .filter((action) => members.every((m) => available(action, m)))
          .map((action) => (
            <Button
              key={action}
              variant="outline"
              disabled={send.isPending || !enabled}
              onClick={() => setConfirm(action)}
            >
              {action === "return_to_town"
                ? "Return selected to town"
                : "Disconnect selected"}
            </Button>
          ))}
        {confirm && members.every((m) => available(confirm, m)) && (
          <>
            <span>{travelDescription(confirm, members.length)}</span>
            <Button
              disabled={send.isPending || !enabled}
              onClick={() => {
                queue(confirm);
                setConfirm(null);
              }}
            >
              Confirm {botActions[confirm].toLowerCase()}
            </Button>
            <Button variant="outline" onClick={() => setConfirm(null)}>
              Cancel
            </Button>
          </>
        )}
        {!enabled && (
          <span>
            Each selected character needs to be online with bot controls
            enabled.
          </span>
        )}
      </div>
      <ProfileCommand members={members} disabled={!csrf || !enabled || send.isPending} send={queueProfiles} />
      {send.error && <p role="alert">{send.error.message}</p>}
      {receipts.error && <p role="alert">{receipts.error.message}</p>}
      {accepted.length > 0 && !receipts.data && !receipts.error && (
        <p role="status">Loading command receipts…</p>
      )}
      {!!receipts.data?.commands.length && (
        <ul aria-label="Selected character command receipts">
          {receipts.data.commands.map((receipt) => (
            <li key={receipt.id}>
              {members.find((m) => m.id === receipt.character)?.name} ·{" "}
              {receipt.action === "start_bot"
                ? "Start"
                : receipt.action === "stop_bot"
                  ? "Stop"
                  : receipt.action === "set_profile"
                    ? "Change profile"
                    : botActions[receipt.action]}{" "}
              · {receipt.status}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
