import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api, post } from "./lib/api";
import { useSession } from "./lib/session";

const messages: Record<string, string> = {
  queued: "Waiting for phBot to pick up the sort.",
  dispatched: "Waiting for phBot to acknowledge the sort.",
  done: "phBot accepted the sort. Watch the reported slots for changes.",
  failed: "phBot declined the sort.",
  cancelled: "The sort was cancelled before dispatch.",
  expired: "The sort expired before phBot picked it up.",
  unconfirmed:
    "phBot did not acknowledge the sort. Check the bag before retrying.",
};

export function InventorySort({ character }: { character: string }) {
  const session = useSession();
  const cache = useQueryClient();
  const [attempt, setAttempt] = useState<string | null>(null);
  const send = useMutation({
    mutationFn: (requestId: string) =>
      post<{ id: string }>(
        `/api/characters/${encodeURIComponent(character)}/commands`,
        session.data?.csrf_token ?? "",
        { action: "sort_inventory", request_id: requestId },
      ),
    onSuccess: () => {
      setAttempt(null);
      void cache.invalidateQueries({ queryKey: ["commands", character] });
      void cache.invalidateQueries({ queryKey: ["dashboard-console"] });
    },
  });
  const id = send.data?.id;
  const receipt = useQuery({
    queryKey: ["command-receipts", id],
    meta: { characterAccess: true },
    enabled: !!id,
    queryFn: () =>
      api<{ commands: { status: string }[] }>(
        `/api/commands/receipts?ids=${encodeURIComponent(id!)}`,
      ),
    refetchInterval: (q) => {
      const state = q.state.data?.commands[0]?.status;
      return state === "queued" || state === "dispatched" ? 1500 : false;
    },
  });
  const status = receipt.data?.commands[0]?.status;
  const waiting =
    !!id &&
    (receipt.isPending ||
      status === "queued" ||
      status === "dispatched" ||
      receipt.isError);
  return (
    <div>
      <Button
        variant="outline"
        disabled={
          !session.data?.csrf_token ||
          session.data.user?.locked ||
          send.isPending ||
          waiting
        }
        onClick={() => {
          const request = attempt ?? crypto.randomUUID();
          setAttempt(request);
          send.mutate(request);
        }}
      >
        Sort carried inventory
      </Button>
      {send.error && <p role="alert">{send.error.message}</p>}
      {receipt.isError && (
        <p role="alert">
          {receipt.error.message}{" "}
          <button type="button" onClick={() => void receipt.refetch()}>
            Retry receipt
          </button>
        </p>
      )}
      {id && !receipt.isError && (
        <p role="status">
          {status
            ? (messages[status] ?? status)
            : receipt.isPending
              ? "Checking sort receipt…"
              : "Sort receipt unavailable."}
        </p>
      )}
    </div>
  );
}
