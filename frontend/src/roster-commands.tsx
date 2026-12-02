import {
  available,
  travelDescription,
  type BotAction,
} from "./lib/commands";
import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api, post, type Character } from "./lib/api";
import { commandReceiptStatus } from "./lib/console-events";
import { useCopy, useLocale } from "./lib/locale";
import { commandActionCopy } from "./lib/console-copy";
import { rosterTableCopy } from "./lib/roster-table-copy";
import type { GroupCommand } from "./lib/roster-group-actions";
import { useLiveView } from "./lib/live-views";
import { canPerform, type GrantPermission } from "./lib/grant-permissions";
import {
  NativeSelectionCommand,
  nativeSelections,
  type NativeChoiceParameters,
  type NativeChoiceTarget,
  type NativeSelection,
} from "./native-selection";
import { ReverseCommand, type ReverseParameters, type ReverseTarget } from "./reverse-command";
import {
  NativeTransitionControls,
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
type Receipt = Accepted & { action: Action; status: string; name?: string; server?: string; arrival_observed?: boolean };

export function RosterCommands({
  members,
  csrf,
  groupCommand,
  closeReview,
}: {
  members: Character[];
  csrf: string;
  groupCommand?: GroupCommand;
  closeReview?: () => void;
}) {
  const t = useCopy(rosterTableCopy);
  const actionText = useCopy(commandActionCopy);
  const locale = useLocale();
  const cache = useQueryClient();
  const [confirm, setConfirm] = useState<"return_to_town" | "disconnect" | null>(null);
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
  const ids = accepted.map((command) => command.id);
  const receiptKey = ["command-receipts", ids];
  const liveReceipts = useLiveView({ topic: "command_receipts", ids }, receiptKey, ids.length > 0);
  const receipts = useQuery({
    queryKey: receiptKey,
    enabled: ids.length > 0,
    meta: { characterAccess: true },
    queryFn: ({ signal }) =>
      api<{ commands: Receipt[] }>(
        "/api/commands/receipts?ids=" + encodeURIComponent(ids.join(",")), { signal },
      ),
    refetchInterval: (q) =>
      !liveReceipts && (!q.state.data || q.state.data.commands.some((c) => c.status === "queued" || c.status === "dispatched"))
        ? 1500 : false,
    refetchOnWindowFocus: !liveReceipts,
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
  const canQueue = !!csrf && enabled && !send.isPending;
  const groupTravel = groupCommand === "return_to_town" || groupCommand === "disconnect" ? groupCommand : null;
  const review = groupTravel ?? confirm;
  const travelAvailable = review !== null && members.every((member) => available(review, member));
  function queue(action: BotAction | "stop_trace") {
    if (!canQueue) return;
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
    if (!canQueue) return;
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
      {operate && !groupCommand && <div className="actions">
        <Button
          variant="outline"
          disabled={!canQueue}
          onClick={() => queue("start_bot")}
        >
          {t("startSelected")}
        </Button>
        <Button
          variant="outline"
          disabled={!canQueue}
          onClick={() => queue("stop_bot")}
        >
          {t("stopSelected")}
        </Button>
        {members.every((member) => member.stop_trace_controls === true) && (
          <Button
            variant="outline"
            disabled={!canQueue}
            onClick={() => queue("stop_trace")}
          >
            {t("stopTrace")}
          </Button>
        )}
        {(["return_to_town", "disconnect"] as const)
          .filter((action) => members.every((m) => available(action, m)))
          .map((action) => (
            <Button
              key={action}
              variant="outline"
              disabled={!canQueue}
              onClick={() => setConfirm(action)}
            >
              {t(action === "return_to_town" ? "returnSelected" : "disconnectSelected")}
            </Button>
          ))}
      </div>}
      {operate && review && (groupTravel ? !accepted.length : travelAvailable) && (
        <div className="actions">
          <span>{travelDescription(review, members.length, locale)}</span>
          <Button disabled={!canQueue || !travelAvailable} onClick={() => {
            queue(review);
            setConfirm(null);
          }}>
            {t(review === "return_to_town" ? "confirmReturn" : "confirmDisconnect")}
          </Button>
          <Button variant="outline" disabled={!!groupTravel && send.isPending} onClick={closeReview ?? (() => setConfirm(null))}>
            {t("cancel")}
          </Button>
        </div>
      )}
      {!enabled && (!groupCommand || !accepted.length) && <p>{t("commandNeedsOnline")}</p>}
      {nativeSelections
        .filter((action) => (!groupCommand || (action === groupCommand && !accepted.length))
          && (action === "set_training_area" ? training : operate)).map((action) => (
        <NativeSelectionCommand
          key={action}
          action={action}
          members={members}
          disabled={!canQueue}
          showUnavailable={!!groupCommand}
          send={(changes) => queueSelection(action, changes)}
        />
      ))}
      {operate && !groupCommand && <ReverseCommand members={members} disabled={!canQueue}
        send={(changes) => queueSelection("reverse_return", changes)} />}
      {!groupCommand && transitions.length > 0 && <NativeTransitionControls members={members} actions={transitions}
        disabled={!canQueue} send={queueSelection} />}
      {send.error && <p role="alert"><RequestErrorText error={send.error} /></p>}
      {receipts.error && <p role="alert"><RequestErrorText error={receipts.error} /></p>}
      {accepted.length > 0 && !receipts.data && !receipts.error && (
        <p role="status">{t("loadingReceipts")}</p>
      )}
      {!!receipts.data?.commands.length && (
        <ul aria-label={t("receipts")}>
          {receipts.data.commands.map((receipt) => {
            const member = members.find((candidate) => candidate.id === receipt.character);
            return <li key={receipt.id}>
              {receipt.name ?? member?.name} · {receipt.server ?? member?.server} · {actionText(receipt.action)}{" "}
              · {commandReceiptStatus(receipt.action, receipt.status, locale, receipt.arrival_observed)}
            </li>;
          })}
        </ul>
      )}
    </div>
  );
}
