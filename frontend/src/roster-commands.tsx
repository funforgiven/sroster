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
import { commandReceiptStatus } from "./lib/console-events";
import { useLocale } from "./lib/locale";
import { canPerform, type GrantPermission } from "./lib/grant-permissions";
import {
  NativeSelectionCommand,
  nativeSelectionLabels,
  type NativeChoiceParameters,
  type NativeChoiceTarget,
  type NativeSelection,
} from "./native-selection";
import { ReverseCommand, type ReverseParameters, type ReverseTarget } from "./reverse-command";
import {
  NativeTransitionControls, nativeTransitionLabels,
  type NativeTransitionAction, type TransitionParameters, type TransitionTarget,
} from "./native-transition";
import { RequestErrorText } from "./request-error-text";

type Action = BotAction | NativeSelection | NativeTransitionAction | "stop_trace" | "reverse_return";
type Request = {
  action: Action;
  targets: { character: number; request_id: string;
    parameters?: NativeChoiceParameters | ReverseParameters | TransitionParameters }[];
};
type Accepted = { character: number; id: string };
type Receipt = Accepted & { action: Action; status: string; arrival_observed?: boolean };
const receiptLabels: Record<Action, string> = {
  ...botActions,
  ...nativeSelectionLabels,
  ...nativeTransitionLabels,
  start_bot: "Start",
  stop_bot: "Stop",
  stop_trace: "Stop trace",
  reverse_return: "Reverse return",
};

export function RosterCommands({
  members,
  csrf,
}: {
  members: Character[];
  csrf: string;
}) {
  const locale = useLocale();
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
  const can = (permission: GrantPermission) => members.every((member) => canPerform(member, permission));
  const operate = can("run_bot");
  const training = can("training_area");
  const transitions: NativeTransitionAction[] = [];
  if (can("use_items")) transitions.push("job_suit_on", "job_suit_off");
  if (can("social")) transitions.push("leave_party");
  const enabled =
    withinLimit && members.every((m) => m.online && m.bot_controls === true);
  function queue(action: BotAction | "stop_trace") {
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
  function queueSelection(action: NativeSelection | NativeTransitionAction | "reverse_return",
    changes: (NativeChoiceTarget | ReverseTarget | TransitionTarget)[]) {
    const same =
      attempt?.action === action &&
      attempt.targets.length === changes.length &&
      changes.every((change, i) => {
        const prior = attempt.targets[i];
        return prior.character === change.character &&
          JSON.stringify(prior.parameters) === JSON.stringify(change.parameters);
      });
    const request: Request = same && attempt
      ? attempt
      : { action, targets: changes.map((change) => ({ ...change, request_id: crypto.randomUUID() })) };
    setAttempt(request);
    send.mutate(request);
  }
  return (
    <div className="roster-batch">
      {operate && <div className="actions">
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
        {members.every((member) => member.stop_trace_controls === true) && (
          <Button
            variant="outline"
            disabled={!csrf || !enabled || send.isPending}
            onClick={() => queue("stop_trace")}
          >
            Stop trace on selected
          </Button>
        )}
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
      </div>}
      {!enabled && <p>Each selected character needs to be online with bot controls enabled.</p>}
      {(Object.keys(nativeSelectionLabels) as NativeSelection[])
        .filter((action) => action === "set_training_area" ? training : operate).map((action) => (
        <NativeSelectionCommand
          key={action}
          action={action}
          members={members}
          disabled={!csrf || !enabled || send.isPending}
          send={(changes) => queueSelection(action, changes)}
        />
      ))}
      {operate && <ReverseCommand members={members} disabled={!csrf || !enabled || send.isPending}
        send={(changes) => queueSelection("reverse_return", changes)} />}
      {transitions.length > 0 && <NativeTransitionControls members={members} actions={transitions}
        disabled={!csrf || !enabled || send.isPending} send={queueSelection} />}
      {send.error && <p role="alert"><RequestErrorText error={send.error} /></p>}
      {receipts.error && <p role="alert"><RequestErrorText error={receipts.error} /></p>}
      {accepted.length > 0 && !receipts.data && !receipts.error && (
        <p role="status">Loading command receipts…</p>
      )}
      {!!receipts.data?.commands.length && (
        <ul aria-label="Selected character command receipts">
          {receipts.data.commands.map((receipt) => (
            <li key={receipt.id}>
              {members.find((m) => m.id === receipt.character)?.name} ·{" "}
              {receiptLabels[receipt.action]}{" "}
              · {receipt.action === "reverse_return"
                ? commandReceiptStatus(receipt.action, receipt.status, locale, receipt.arrival_observed) : receipt.status}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
